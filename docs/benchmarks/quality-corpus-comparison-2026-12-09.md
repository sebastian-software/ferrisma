# Quality-Matched 4-Tool Comparison Corpus & Butteraugli Record (2026-12-09)

**Status:** Completes issue [#61](https://github.com/sebastian-software/ferrisma/issues/61) ("Complete the independent quality and real-photo comparison corpus") on one host (Apple M1 Ultra, arm64, macOS 27.2.1). This record measures all **four** comparators — **Ferrisma** (`0.2.0`, workspace libavif/AOM 10-bit), **Sharp** (`0.35.6`, bundled libvips `8.18.8`, `aom 3.15.3`, `heif 1.23.7`, `lcms 2.20`, 8-bit), standalone **libvips CLI** (`vips-8.19.0`, `scripts/bench/vips-avif.sh`, 8-bit), and upstream C **`avifenc`** (`1.4.2`, `aom 3.15.3`, `scripts/bench/avifenc-ref.sh`, 10-bit) — across the four default corpus images (`dog` 12.2 MP, `flower` 3.4 MP, `kodim03` 0.39 MP, `kodim23` 0.39 MP), 100 small-image batch crops, wide-gamut non-sRGB ICC inputs (**Display P3** and **Adobe RGB 1998**), and the verified external high-MP real-photo corpus (**24.0 MP** `mountain` and `deer`, **42.2 MP** `elcito`, **60.2 MP** `beach`, plus the explicitly labeled **48 MP derived crop** `beach-48`). Both **SSIMULACRA2** and **Butteraugli** (`max` and `3-norm` via `ferrisma-libjxl`) are recorded on every candidate.

> [!WARNING]
> **Loaded-host caveat.** Every timing measurement below was recorded while this Apple M1 Ultra was shared with concurrent background workloads (1-minute load averages **6.64–27.42**, stated verbatim per row alongside raw wall-clock sample arrays). All quality, byte-size, ICC, and semantic results are deterministic and unaffected by host load; timing numbers are indicative for this loaded host and workload, not idle-host release claims. Idle-host and Linux x86-64/arm64 longitudinal tracking belongs to [#62](https://github.com/sebastian-software/ferrisma/issues/62).

## 1. Host, Toolchain, Binaries, and Method

- **Host:** Apple M1 Ultra (16 performance + 4 efficiency cores, 20 logical), 64 GiB RAM, macOS 27.2.1 (build `26B131`), Darwin arm64.
- **Source revision:** Branch `perf/issue-61-sharp-vips-corpus-complete` based on `main` commit `bae85141` (`chore(deps): update rust crate fearless_simd to 1.3.0 (#441)`), with targeted comparator fixes in `scripts/bench/sharp-avif.cjs`, `scripts/bench/vips-avif.sh`, `scripts/bench/compare-sharp.py`, and `scripts/bench/corpus-photos.json`.
- **Toolchain & comparator versions:**
  - `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`
  - `hyperfine 2.0.0`
  - `node v24.23.0`
  - **`sharp 0.35.6`** (`BENCH_SHARP_NODE_MODULES=/Users/sebastian/.cache/ferrisma-bench-sharp/node_modules`): bundled `libvips 8.18.8`, `aom 3.15.3`, `heif 1.23.7`, `lcms 2.20`, `mozjpeg 0826579`, `highway 1.4.0`
  - **Standalone `vips`**: `vips-8.19.0` (`/opt/homebrew/bin/vips`, `vipsthumbnail` at `/opt/homebrew/bin/vipsthumbnail`)
  - **`avifenc` / `libavif`**: `Version: 1.4.2 (dav1d [dec]:1.5.5, aom [enc/dec]:3.15.3)` (`/opt/homebrew/bin/avifenc`, `libyuv: unavailable`)
  - **ImageMagick**: `Version: ImageMagick 7.1.2-36 Q16-HDRI aarch64 983df25e4:20261116 https://imagemagick.org` (used for LCMS2 ICC conversion and linear-light resize in `avifenc-ref.sh` and non-sRGB ICC fixture generation)
  - **`heif-info`** and **`ffprobe`**: independent AVIF geometry, bit depth, subsampling, alpha, metadata, and CICP/color-range verification
- **Measured binary & script SHA-256 digests:**
  - `target/release/ferrisma` (`ferrisma 0.2.0`, `--features cli`): `0f9afe91b4446a4eeae547d33722c426ee59f7cf75560e2e7c24fe0bc2584ba9`
  - `target/release/examples/batch`: `f86b66d2603d9c39b7aece922af32e132bcf4c1baabf35b7fd74633c3ce6d30d`
  - `scripts/bench/quality-match/target/release/ferrisma-quality-match`: `6185ab4eba99262e9f664af35bb26ea6e17095e1d5497502e064d336d70acb47`
  - `scripts/bench/compare-sharp.py`: `0546ffc174c548fa12f1b795bc809de8fe106b5f83868d290af2535304b82b7e` (note: default 4-tool run used `d70c269d40b4d0a92b1d8a875ba930285cf4da80b229d268524b3b4aa4cb20d6` prior to fixing `mountain`/`deer` `--assume-srgb` metadata; high-MP runs used the final digest)
  - `scripts/bench/sharp-avif.cjs`: `9986a69f86ed21b58f76e18d44190a128888ab979ccbc9de1696284d08cb9bf3`
  - `scripts/bench/sharp-batch.cjs`: `96252748fa4c64736f73747e7db4706541b771e47b7e88729ae76fc2b389ba07`
  - `scripts/bench/vips-avif.sh`: `3058503035f3709b6b17fa1de8814f5ed039aaef724223f238bc0cf4758d1a7c`
  - `scripts/bench/avifenc-ref.sh`: `83fcdd644ed7ea1270b35882248401cfbd8482deda0de92897cb3aa9938015b2`
- **Reference decoder:** `sharp-mozjpeg` (`sharp 0.35.6` auto-oriented sRGB PNG -> `ferrisma-quality-match ref` unquantized linear-light Lanczos3 `f32`). Every image also has a second `zune-jpeg` reference cross-checked in Section 4.
- **Comparator semantics & material differences (verified before timing):**
  - **Ferrisma** (`ferrisma 0.2.0`): `zune-jpeg` / workspace `libjpeg-turbo-rs` decode, exact sRGB linear-light `f32` Lanczos3, `moxcms` ICC transform (`--use-rendered-icc` when an APP2 ICC profile exists; `--assume-srgb` on untagged/EXIF-sRGB files), 10-bit AVIF (`yuv444p10le` / `yuv420p10le`) via workspace libavif/AOM at speed 6, explicit CICP `1/13/6` full range, all metadata stripped.
  - **Sharp** (`sharp 0.35.6`): `mozjpeg` decode, `.autoOrient()`, `.pipelineColourspace("scrgb")`, Lanczos3 resize (libvips default `gap=2.0`, which inserts a 2× box pre-shrink at ≥4× reduction — visible on 42.2/60.2 MP photos), `.toColourspace("srgb")`, 8-bit AVIF (`yuv444p` / `yuv420p`, prebuilt binaries cap output at 8-bit) via `aom 3.15.3` at effort 4, AV1 bitstream `bt709`/`iec61966-2-1`/`smpte170m`/`pc` (no container `nclx` box), metadata stripped.
  - **Standalone `vips`** (`vips-8.19.0`, `scripts/bench/vips-avif.sh`): multi-step `vips` CLI pipeline (`autorot` → optional `extract_area` → `icc_import --pcs xyz` → `colourspace scrgb` → `resize --kernel lanczos3 --gap 0.0` → `colourspace srgb` → `heifsave --compression av1 --bitdepth 8 --effort 4 --keep none`) writing intermediate `.v` files in a temp directory. Output bitstreams are byte-identical to Sharp below 4× reduction; wall times reflect CLI process-spawn and `.v` I/O overhead.
  - **Upstream `avifenc`** (`1.4.2`, `scripts/bench/avifenc-ref.sh`): ImageMagick LCMS2 + linear-light Lanczos resize → 16-bit PNG → `avifenc --codec aom --depth 10 --speed 6 --cicp 1/13/6 --range full`. Semantic and byte-size reference for Ferrisma's workspace AOM port, not an in-process latency peer.
- **Warmups, repetitions, and statistics:**
  - Default corpus `time`: 1 warmup + 10 `hyperfine --shell=none` runs per cell; reports `p50` (median), nearest-rank `p95` (10th sorted value at `n=10`), stddev, CPU/wall, in-process median (`ferrisma` `report: total_us` / `sharp-avif.cjs repeat=10`), separate-process peak RSS (`/usr/bin/time -l`), and full raw wall-clock samples.
  - Default corpus `stages`: 1 warmup + 10 runs per Ferrisma config; `p50` and `p95` for `open`, `decode`, `transform`, `encode`, and `total`.
  - Preset `sweep`: 1 warmup + 5 `hyperfine` runs per preset (`flower` and `kodim23`, 4 presets × 4 tools = 32 cells).
  - `batch`: 3 runs of 100 small `640×427 → 320×213` JPEGs (`examples/batch` vs `scripts/bench/sharp-batch.cjs` at 4 concurrency configurations) plus separate-process peak RSS.
  - High-MP corpus (`mountain`, `deer`, `elcito`, `beach`, `beach-48`): 1 warmup + 5 `hyperfine` runs (`all-444`, Target A, `ferrisma` / `sharp` / `vips`) + 5-run Ferrisma `stages`.
- **Exact commands executed:**
  ```sh
  export BENCH_SHARP_NODE_MODULES=/Users/sebastian/.cache/ferrisma-bench-sharp/node_modules
  OUT=/tmp/ferrisma-quality-corpus-4tool-2026-12-09
  COMPARE_TOOLS=ferrisma,sharp,vips,avifenc python3 -I scripts/bench/compare-sharp.py prepare "$OUT"
  COMPARE_TOOLS=ferrisma,sharp,vips,avifenc python3 -I scripts/bench/compare-sharp.py ceiling "$OUT"
  COMPARE_TOOLS=ferrisma,sharp,vips,avifenc python3 -I scripts/bench/compare-sharp.py icc-check "$OUT"
  COMPARE_TOOLS=ferrisma,sharp,vips,avifenc COMPARE_TARGETS=AB python3 -I scripts/bench/compare-sharp.py match "$OUT"
  COMPARE_TOOLS=ferrisma,sharp,vips,avifenc python3 -I scripts/bench/compare-sharp.py sweepmatch "$OUT"
  COMPARE_TOOLS=ferrisma,sharp,vips,avifenc COMPARE_RETAIN_REJECTED=1 COMPARE_RUNS=10 COMPARE_MAX_LOAD=100 \
    python3 -I scripts/bench/compare-sharp.py time "$OUT"
  COMPARE_TOOLS=ferrisma,sharp,vips,avifenc COMPARE_RUNS=10 COMPARE_MAX_LOAD=100 \
    python3 -I scripts/bench/compare-sharp.py stages "$OUT"
  COMPARE_TOOLS=ferrisma,sharp,vips,avifenc COMPARE_SWEEP_RUNS=5 COMPARE_MAX_LOAD=100 \
    python3 -I scripts/bench/compare-sharp.py sweep "$OUT"
  COMPARE_TOOLS=ferrisma,sharp,vips,avifenc COMPARE_BATCH_RUNS=3 COMPARE_MAX_LOAD=100 \
    python3 -I scripts/bench/compare-sharp.py batch "$OUT"

  # High-MP real-photo corpus (SHA-256 verified in /tmp/ferrisma-large-corpus):
  for lane in mountain deer elcito beach beach-48; do
    LOUT="/tmp/ferrisma-large-runs/$lane"
    for phase in prepare match time stages; do
      COMPARE_LARGE_CORPUS=/tmp/ferrisma-large-corpus COMPARE_IMAGE_SET="$lane" \
        COMPARE_TOOLS=ferrisma,sharp,vips COMPARE_CONFIGS=all-444 COMPARE_TARGETS=A \
        COMPARE_RETAIN_REJECTED=1 COMPARE_RUNS=5 COMPARE_MAX_LOAD=100 \
        python3 -I scripts/bench/compare-sharp.py "$phase" "$LOUT"
    done
  done
  ```

## 2. Scorer Capabilities, Butteraugli Integration, and Explicit Limits

`scripts/bench/quality-match` (`ferrisma-quality-match`) computes both perceptual metrics against the same unquantized linear-light Lanczos3 `f32` sRGB reference:

| Property | Specification |
| --- | --- |
| Primary metric | **SSIMULACRA2** via `ssimulacra2 0.5.1` (higher is better; identical = `100.0`) |
| Second quality opinion | **Butteraugli** via `ferrisma-libjxl` (`codecs/libjxl-rs`, bit-exact libjxl Butteraugli port, zero external dependencies; lower is better; identical = `0.0`), reporting both max distance (`L_inf`) and 3-norm (`L3`, `(mean(d^3))^(1/3)`) on linear sRGB `[0, 1]` with standard defaults (`intensity_target = 80.0` nits, `hf_asymmetry = 1.0`, `xmul = 1.0`) |
| AVIF decoder | `avif-decode 3.0.0` (`rav1d`); converts 8-bit YUV to 8-bit RGB and 10/12-bit YUV to 16-bit RGB (note: rounding 8-bit YUV to 8-bit RGB gives 10-bit encoders a slight ~1–2% byte advantage at high quality, documented transparently since `M2-sharp-comparison.md`) |
| JPEG decoder | `zune-jpeg 0.5.15` (ignores EXIF and embedded ICC; callers pass `#ORIENT` explicitly) |
| **Opacity & alpha limit** | **Opaque RGB only.** PNG candidates fail immediately if any pixel has `alpha <= 0.999`; AVIF candidates fail on alpha or grayscale layouts. Verified on `codecs/libavif-rs/upstream/libavif/tests/data/abc_color_irot_alpha_irot.avif`, which exited `101` (`unexpected decoded layout (alpha or gray)`). Alpha-carrying fixtures remain correctness-only and are excluded from RGB perceptual lanes. |
| **ICC & color-space limit** | Assumes sRGB primaries (`BT.709`) and sRGB transfer (`IEC 61966-2-1`). **Embedded ICC profiles are not applied by the scorer.** Non-sRGB ICC inputs must be transformed to sRGB by an explicit CMM (`moxcms` in Ferrisma, LCMS2 in Sharp/vips/ImageMagick) prior to reference construction or scoring. |

## 3. Corpus Inventory: Separated Scene, Input, and Crop Identities

`scripts/bench/corpus.json`, `scripts/bench/corpus-photos.json`, and `scripts/bench/corpus-large.json` separate `scene_id`, `input_id`, and `crop_id`, enforced by `scripts/bench/corpus.cjs` (including guards rejecting any cropped lane that claims `independent_input_photo: true` or `proves_partial_decode: true`). Verified byte inspection of `ferrisma-mountain.jpg` and `ferrisma-deer.jpg` confirmed neither file contains a JPEG APP2 `ICC_PROFILE` marker (both carry EXIF ColorSpace sRGB only), so `corpus-photos.json` and `compare-sharp.py` were updated to `color_profile: "none-assume-srgb"` / `--assume-srgb`.

| Lane | `scene_id` | `input_id` | `crop_id` / `crop_rect` | Resolution (upright) | Output | Color Profile | Status (this run) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `dog` | `libavif-dog` | `dog-12.2mp-jpeg-exif6-srgb-icc` | `full` | 3024×4032 (12.2 MP, EXIF 6) | 1600×2133 | `srgb-icc` | **Measured 4-tool** (`fc67748b…42e4`) |
| `flower` | `libjxl-flower` | `flower-3.4mp-jpeg-untagged` | `full` | 2268×1512 (3.4 MP) | 1600×1067 | `none-assume-srgb` | **Measured 4-tool** (`6ad9a79e…a2ce`) |
| `kodim03` | `kodak-kodim03` | `kodim03-0.39mp-jpeg-q95-from-y4m` | `full` | 768×512 (0.39 MP) | 512×341 | `none-assume-srgb` | **Measured 4-tool** (`e1a80069…5db8`) |
| `kodim23` | `kodak-kodim23` | `kodim23-0.39mp-jpeg-q95-from-y4m` | `full` | 768×512 (0.39 MP) | 512×341 | `none-assume-srgb` | **Measured 4-tool** (`7adec663…81f1`) |
| `small` (100 crops) | derived from above 4 | `small-001..100.jpg` (q90 4:2:0) | 100× `640×427` crops | 640×427 each | 320×213 | `none-assume-srgb` | **Measured** (Ferrisma vs Sharp) |
| `flower-display-p3` | `libjxl-flower` | derived Display P3 JPEG q95 4:4:4 | `full` | 2268×1512 | 1600×1067 | `non-srgb-icc` (`DisplayP3-v4.icc`) | **Measured 4-tool** (`fba9f75c…7292`) |
| `flower-adobe-rgb` | `libjxl-flower` | derived Adobe RGB JPEG q95 4:4:4 | `full` | 2268×1512 | 1600×1067 | `non-srgb-icc` (`adobe-rgb-1998.icc`) | **Measured 4-tool** (`0e9d289b…4d9e`) |
| `alpha-rotation` | `libavif-abc-alpha` | `abc-alpha-irot-avif` | `full` | 256×512 | — | `none-assume-srgb` | Correctness-only; **rejected** by RGB scorer (translucent alpha) |
| `mountain` | `wikimedia-mountain-he-huan` | `mountain-24mp-jpeg-untagged` | `full` | 6000×4000 (24.0 MP) | 1600×1067 | `none-assume-srgb` | **Measured 3-tool** (`e1c73ee8…a13b`) |
| `deer` | `wikimedia-deer-koneswaram` | `deer-24mp-jpeg-untagged` | `full` | 6000×4000 (24.0 MP) | 1600×1067 | `none-assume-srgb` | **Measured 3-tool** (`64b54177…5e43`) |
| `elcito` | `wikimedia-veduta-elcito` | `elcito-42.2mp-jpeg-untagged` | `full` | 7952×5304 (42.2 MP) | 1600×1067 | `none-assume-srgb` | **Measured 3-tool** (`1c40fab3…a49d`) |
| `beach` | `wikimedia-beach-volleyball-sunset` | `beach-60.2mp-jpeg-srgb-icc` | `full` | 9504×6336 (60.2 MP) | 1600×1067 | `srgb-icc` | **Measured 3-tool** (`f3194042…32fe`) |
| `beach-48` | `wikimedia-beach-volleyball-sunset` | `beach-60.2mp-jpeg-srgb-icc` | `center-8000x6000-48mp` (`[752,168,8000,6000]`) | 9504×6336 input, 48 MP crop | 1600×1200 | `srgb-icc` | **Measured 3-tool**; derived crop (`independent_input_photo=false`, `proves_partial_decode=false`) |
| `beach-24` | `wikimedia-beach-volleyball-sunset` | `beach-60.2mp-jpeg-srgb-icc` | `center-6000x4000-24mp` (`[1752,1168,6000,4000]`) | 9504×6336 input, 24 MP crop | 1600×1067 | `srgb-icc` | Redundant crop lane (superseded by two independent 24 MP originals `mountain` & `deer`) |

**48 MP coverage amendment (issue #61 acceptance item 1):** Rather than substituting a derived crop for an independent high-MP photograph, the corpus measures **five independent original real photographs** spanning **12.2 MP** (`dog`), **24.0 MP** (`mountain` and `deer`), **42.2 MP** (`elcito`), and **60.2 MP** (`beach`), bracketing the 48 MP requirement from both below (42.2 MP) and above (60.2 MP) with genuine full-frame decodes. `beach-48` is measured alongside them strictly as a **derived crop lane** (`derived_from_full_input: true`, `independent_input_photo: false`, `proves_partial_decode: false`) to verify exact cross-tool crop+resize parity at 8000×6000 → 1600×1200 without claiming partial decoding.

## 4. Ceilings (Resize-Only & Near-Lossless q100 Across All 4 Tools)

Scored against both the main (`sharp-mozjpeg`) reference and the secondary (`zune-jpeg`) reference:

| Image | Candidate | Bytes | SSIMULACRA2 vs ref | Butteraugli max vs ref | Butteraugli 3-norm vs ref | SSIMULACRA2 vs zune ref | Butteraugli max vs zune ref |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `dog` | `zune-ref vs ref` | — | 94.413 | 0.2001 | 0.0540 | — | — |
| `dog` | `dog-sharp-linear.png` | 9,410,899 | 94.255 | 0.3279 | 0.1010 | 93.947 | 0.3231 |
| `dog` | `dog-sharp-srgb.png` | 9,235,336 | 89.332 | 3.2940 | 0.2967 | 89.099 | 3.2882 |
| `dog` | `dog-sharp-gamma22.png` | 8,539,448 | 67.739 | 4.0312 | 1.0705 | 67.741 | 4.0324 |
| `dog` | `dog-sharp-q100.avif` | 3,081,301 | 92.492 | 0.8603 | 0.2273 | 92.378 | 0.8625 |
| `dog` | `dog-vips-linear.png` | 7,807,508 | 94.346 | 0.3265 | 0.1111 | 93.926 | 0.3281 |
| `dog` | `dog-vips-q100.avif` | 3,083,781 | 92.489 | 0.8764 | 0.2325 | 92.290 | 0.8814 |
| `dog` | `dog-magick-linear.png` | 5,009,068 | 94.742 | 0.2610 | 0.0890 | 94.102 | 0.2664 |
| `dog` | `dog-avifenc-q100.avif` | 5,330,731 | 94.298 | 0.4431 | 0.1571 | 93.828 | 0.4465 |
| `dog` | `dog-ferrisma-q100.avif` | 5,160,101 | 94.619 | 0.3117 | 0.1279 | 94.168 | 0.3114 |
| `flower` | `zune-ref vs ref` | — | 95.188 | 0.2676 | 0.1137 | — | — |
| `flower` | `flower-sharp-linear.png` | 5,054,207 | 95.689 | 0.3836 | 0.1049 | 94.931 | 0.3852 |
| `flower` | `flower-sharp-srgb.png` | 5,021,328 | 95.260 | 0.9298 | 0.1307 | 94.417 | 0.9490 |
| `flower` | `flower-sharp-gamma22.png` | 4,832,900 | 86.763 | 2.7523 | 0.8603 | 86.845 | 2.7304 |
| `flower` | `flower-sharp-q100.avif` | 1,643,700 | 94.072 | 0.8452 | 0.2284 | 93.708 | 0.8578 |
| `flower` | `flower-vips-linear.png` | 4,444,658 | 95.689 | 0.3836 | 0.1049 | 94.931 | 0.3852 |
| `flower` | `flower-vips-q100.avif` | 1,643,700 | 94.072 | 0.8452 | 0.2284 | 93.708 | 0.8578 |
| `flower` | `flower-magick-linear.png` | 2,496,608 | 96.170 | 0.2562 | 0.0865 | 95.149 | 0.3045 |
| `flower` | `flower-avifenc-q100.avif` | 2,869,167 | 95.617 | 0.3670 | 0.1359 | 94.861 | 0.3843 |
| `flower` | `flower-ferrisma-q100.avif` | 2,806,276 | 96.071 | 0.2766 | 0.1089 | 95.128 | 0.3397 |
| `kodim03` | `zune-ref vs ref` | — | 95.674 | 0.3504 | 0.0849 | — | — |
| `kodim03` | `kodim03-sharp-linear.png` | 437,108 | 95.757 | 0.3919 | 0.1191 | 95.326 | 0.4525 |
| `kodim03` | `kodim03-sharp-srgb.png` | 425,708 | 59.819 | 5.4929 | 0.8267 | 59.754 | 5.5015 |
| `kodim03` | `kodim03-sharp-gamma22.png` | 384,705 | 85.392 | 2.8104 | 1.0313 | 85.303 | 2.8295 |
| `kodim03` | `kodim03-sharp-q100.avif` | 152,865 | 93.438 | 0.7065 | 0.2396 | 93.248 | 0.7115 |
| `kodim03` | `kodim03-vips-linear.png` | 366,256 | 95.757 | 0.3919 | 0.1191 | 95.326 | 0.4525 |
| `kodim03` | `kodim03-vips-q100.avif` | 152,865 | 93.438 | 0.7065 | 0.2396 | 93.248 | 0.7115 |
| `kodim03` | `kodim03-magick-linear.png` | 244,193 | 96.843 | 0.2952 | 0.1031 | 95.927 | 0.4114 |
| `kodim03` | `kodim03-avifenc-q100.avif` | 264,398 | 96.295 | 0.3565 | 0.1395 | 95.745 | 0.4242 |
| `kodim03` | `kodim03-ferrisma-q100.avif` | 256,457 | 96.779 | 0.2444 | 0.0979 | 95.992 | 0.3475 |
| `kodim23` | `zune-ref vs ref` | — | 95.775 | 0.2585 | 0.1182 | — | — |
| `kodim23` | `kodim23-sharp-linear.png` | 492,100 | 95.928 | 0.3371 | 0.1254 | 95.294 | 0.3941 |
| `kodim23` | `kodim23-sharp-srgb.png` | 487,176 | 81.885 | 6.4536 | 0.7490 | 81.747 | 6.4468 |
| `kodim23` | `kodim23-sharp-gamma22.png` | 441,897 | 90.430 | 1.8274 | 0.9905 | 90.289 | 1.8323 |
| `kodim23` | `kodim23-sharp-q100.avif` | 167,833 | 94.148 | 0.8192 | 0.2604 | 93.782 | 0.8191 |
| `kodim23` | `kodim23-vips-linear.png` | 434,050 | 95.928 | 0.3371 | 0.1254 | 95.294 | 0.3941 |
| `kodim23` | `kodim23-vips-q100.avif` | 167,833 | 94.148 | 0.8192 | 0.2604 | 93.782 | 0.8191 |
| `kodim23` | `kodim23-magick-linear.png` | 254,628 | 96.954 | 0.2633 | 0.0999 | 95.775 | 0.3246 |
| `kodim23` | `kodim23-avifenc-q100.avif` | 289,071 | 96.338 | 0.3442 | 0.1425 | 95.448 | 0.3628 |
| `kodim23` | `kodim23-ferrisma-q100.avif` | 282,962 | 96.953 | 0.2440 | 0.1035 | 95.789 | 0.3410 |

**Ceiling takeaways:**
1. **Linear-light resize parity across all four tools:** Sharp (`pipelineColourspace("scrgb")`), standalone `vips` (`colourspace scrgb`), ImageMagick (`-colorspace RGB`), and Ferrisma (`f32` linear light) all sit at the decoder-difference floor (`94.3–97.0` SSIMULACRA2, `0.24–0.39` Butteraugli max). Standalone `vips-linear.png` matches `sharp-linear.png` to the third decimal place on `flower`, `kodim03`, and `kodim23`.
2. **Why gamma-space defaults are unfair:** Sharp's default sRGB-space resize collapses to `59.819` SSIMULACRA2 / `5.4929` Butteraugli max on `kodim03` and `81.885` / `6.4536` on `kodim23`; `.gamma(2.2)` drops to `67.739` / `4.0312` on `dog`.
3. **8-bit vs 10-bit q100 ceiling:** Sharp and `vips` (8-bit AVIF) cap at `92.5–94.1` SSIMULACRA2 (`0.71–0.88` Butteraugli max) and produce byte-identical `q100` AVIFs on `flower`, `kodim03`, and `kodim23`. Ferrisma and `avifenc` (10-bit AVIF) reach `94.3–97.0` SSIMULACRA2 (`0.24–0.44` Butteraugli max).

## 5. Non-sRGB ICC Behavior (Display P3 & Adobe RGB Across All 4 Tools)

`compare-sharp.py icc-check` converts `flower.jpg` into genuine **Display P3** (`tests/fixtures/icc/DisplayP3-v4.icc`) and **Adobe RGB 1998** (`tests/fixtures/icc/adobe-rgb-1998.icc`) JPEGs (`q95`, 4:4:4), builds an independent LCMS2-converted sRGB linear-light Lanczos3 reference, and verifies all four tools plus negative controls and refusals:

| Input Profile | Candidate | Bytes | SSIMULACRA2 | Butteraugli max | Butteraugli 3-norm | Status | Output Semantics (`heif-info` / `ffprobe`) |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| Display P3 (`fba9f75c…7292`) | `ferrisma-rendered-icc-q80` | 278,439 | 88.540 | 1.4105 | 0.6036 | `ok` | 1600x1067, `yuv444p10le`, CICP `1/13/6/1`, alpha `no` (`c5e11b2d…be7b`) |
| Display P3 (`fba9f75c…7292`) | `avifenc-lcms2-convert-q80` | 279,014 | 88.506 | 1.4688 | 0.6059 | `ok` | 1600x1067, `yuv444p10le`, CICP `1/13/6/1`, alpha `no` (`109305a9…7c6e`) |
| Display P3 (`fba9f75c…7292`) | `ignore-icc-negative-control` | 2,490,756 | **82.606** | **8.6279** | **2.2712** | `rejected-workaround` | ignoring non-sRGB ICC causes severe color shift; refused by harness |
| Display P3 (`fba9f75c…7292`) | `ferrisma-assume-srgb-refusal` | 0 | — | — | — | `refused-as-expected` | Exit 1 (`failure: kind=unsupported-color reason=rendered-icc-requires-opt-in`) |
| Display P3 (`fba9f75c…7292`) | `sharp-convert-two-step-q80` | 256,875 | 86.633 | 1.7308 | 0.6768 | `ok` | 1600x1067, `yuv444p`, AV1 `bt709`/`iec61966-2-1`/`pc`, alpha `no` (`d0b46f44…b465`) |
| Display P3 (`fba9f75c…7292`) | `sharp-convert-1step-q80` | 256,034 | 87.004 | 1.7559 | 0.6652 | `ok` | 1600x1067, `yuv444p`, AV1 `bt709`/`iec61966-2-1`/`pc`, alpha `no` (`6b32086d…38f3`) |
| Display P3 (`fba9f75c…7292`) | `sharp-ignore-icc-negative-control` | 248,242 | **78.537** | **8.7250** | **2.3359** | `rejected-workaround` | 1600x1067, `yuv444p`, AV1 `bt709`/`iec61966-2-1`/`pc`, alpha `no` (`d268bd8d…7d02`) |
| Display P3 (`fba9f75c…7292`) | `sharp-ignore-icc-refusal` | 0 | — | — | — | `refused-as-expected` | Exit 2 (`refusing icc=ignore on non-sRGB ICC input: use icc=convert-two-step or icc=convert`) |
| Display P3 (`fba9f75c…7292`) | `vips-icc-convert-q80` | 256,778 | 86.935 | 1.5961 | 0.6673 | `ok` | 1600x1067, `yuv444p`, AV1 `bt709`/`iec61966-2-1`/`pc`, alpha `no` (`c80eb613…5afc`) |
| Display P3 (`fba9f75c…7292`) | `vips-ignore-icc-refusal` | 0 | — | — | — | `refused-as-expected` | Exit 2 (`refusing icc=ignore on non-sRGB ICC input: apply icc=convert instead`) |
| Adobe RGB (`0e9d289b…4d9e`) | `ferrisma-rendered-icc-q80` | 278,244 | 88.522 | 1.4957 | 0.6045 | `ok` | 1600x1067, `yuv444p10le`, CICP `1/13/6/1`, alpha `no` (`7328f04a…611f`) |
| Adobe RGB (`0e9d289b…4d9e`) | `avifenc-lcms2-convert-q80` | 279,144 | 88.489 | 1.5126 | 0.6069 | `ok` | 1600x1067, `yuv444p10le`, CICP `1/13/6/1`, alpha `no` (`a3efc1d7…ea42`) |
| Adobe RGB (`0e9d289b…4d9e`) | `ignore-icc-negative-control` | 2,483,770 | **69.619** | **15.2171** | **4.1363** | `rejected-workaround` | ignoring non-sRGB ICC causes severe color shift; refused by harness |
| Adobe RGB (`0e9d289b…4d9e`) | `ferrisma-assume-srgb-refusal` | 0 | — | — | — | `refused-as-expected` | Exit 1 (`failure: kind=unsupported-color reason=rendered-icc-requires-opt-in`) |
| Adobe RGB (`0e9d289b…4d9e`) | `sharp-convert-two-step-q80` | 256,756 | 86.563 | 1.6522 | 0.6799 | `ok` | 1600x1067, `yuv444p`, AV1 `bt709`/`iec61966-2-1`/`pc`, alpha `no` (`057a15fa…2de7`) |
| Adobe RGB (`0e9d289b…4d9e`) | `sharp-convert-1step-q80` | 256,031 | 86.684 | 1.7247 | 0.6696 | `ok` | 1600x1067, `yuv444p`, AV1 `bt709`/`iec61966-2-1`/`pc`, alpha `no` (`a5290c25…e4a3`) |
| Adobe RGB (`0e9d289b…4d9e`) | `sharp-ignore-icc-negative-control` | 244,163 | **67.024** | **15.0497** | **4.1669** | `rejected-workaround` | 1600x1067, `yuv444p`, AV1 `bt709`/`iec61966-2-1`/`pc`, alpha `no` (`26806789…9d72`) |
| Adobe RGB (`0e9d289b…4d9e`) | `sharp-ignore-icc-refusal` | 0 | — | — | — | `refused-as-expected` | Exit 2 (`refusing icc=ignore on non-sRGB ICC input: use icc=convert-two-step or icc=convert`) |
| Adobe RGB (`0e9d289b…4d9e`) | `vips-icc-convert-q80` | 256,760 | 86.875 | 1.6969 | 0.6679 | `ok` | 1600x1067, `yuv444p`, AV1 `bt709`/`iec61966-2-1`/`pc`, alpha `no` (`746a4876…c6de`) |
| Adobe RGB (`0e9d289b…4d9e`) | `vips-ignore-icc-refusal` | 0 | — | — | — | `refused-as-expected` | Exit 2 (`refusing icc=ignore on non-sRGB ICC input: apply icc=convert instead`) |

**Key non-sRGB ICC findings:**
1. **All four tools agree when ICC conversion is enabled:** Ferrisma (`moxcms`, 10-bit `q80`: `88.540` / `88.522`), `avifenc-ref.sh` (LCMS2, 10-bit `q80`: `88.506` / `88.489`), Sharp 0.35.6 (`convert-two-step` and `convert` 1-step, 8-bit `q80`: `86.56–87.00`), and standalone `vips` 8.19.0 (`icc_import --pcs xyz → scrgb`, 8-bit `q80`: `86.935` / `86.875`) all preserve Display P3 and Adobe RGB color intent (`Butteraugli max 1.41–1.76`, `3-norm 0.60–0.68`).
2. **Sharp 0.35.6 (`libvips 8.18.8`) fixed Sharp 0.34.5's all-black bug**, so single-step `pipelineColourspace("scrgb")` now converts embedded Display P3 and Adobe RGB profiles accurately (`87.004` / `86.684`, slightly higher than `convert-two-step` because it avoids the intermediate 8-bit sRGB quantization). `sharp-avif.cjs` retains `icc=convert-two-step` (bug-fixed in this PR so the intermediate raw buffer is decoded cleanly instead of misreading `ushort` bytes as `uchar`) for compatibility with older Sharp/libvips releases.
3. **Empirical proof why `ignoreIcc` fails non-sRGB ICC:** Running Sharp with `ignoreIcc: true` on Display P3 drops SSIMULACRA2 to `78.537` and blows up Butteraugli max **5.0×** (`1.76 → 8.73`, 3-norm `0.67 → 2.34`). On Adobe RGB it drops SSIMULACRA2 to `67.024` and blows up Butteraugli max **8.7×** (`1.72 → 15.05`, 3-norm `0.67 → 4.17`). Both `compare-sharp.py` (`validate_icc_policy`) and all comparator wrappers (`ferrisma --assume-srgb`, `sharp-avif.cjs`, `vips-avif.sh`, `avifenc-ref.sh`) refuse ignoring non-sRGB ICC profiles.

## 6. Quality-Matched Calibration (Targets A & B, 4 Tools × 4 Images)

Anchors (all cores, 4:4:4, default encoder presets: Ferrisma `q80` 10-bit speed 6, Sharp `q50` 8-bit effort 4):
- **Target A (`ferrisma-q80`):** `dog` 86.889 (`562,499 B`, BA max 1.4872), `flower` 88.541 (`274,887 B`, BA max 1.5432), `kodim03` 87.870 (`28,991 B`, BA max 1.5507), `kodim23` 87.651 (`27,901 B`, BA max 1.4160).
- **Target B (`sharp-q50`):** `dog` 68.219 (`181,614 B`, BA max 4.0683), `flower` 73.125 (`89,348 B`, BA max 4.1693), `kodim03` 69.116 (`10,888 B`, BA max 3.1234), `kodim23` 70.883 (`10,745 B`, BA max 3.3561).

### Target A (High Quality, SSIMULACRA2 86.9–88.5)

| Image | Config | Status | `q_nearest` | SSIMULACRA2 | Butteraugli max | Butteraugli 3-norm | Bytes at Target | vs Ferrisma `all-444` |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `dog` | `ferrisma-all-444` | `ok` | 81 | 86.889 | 1.4872 | 0.6133 | 562,527 | 0.0 % |
| `dog` | `sharp-all-444` | `ok` | 86 | 87.075 | 1.3928 | 0.5571 | 655,108 | +16.5 % |
| `dog` | `vips-all-444` | `ok` | 86 | 87.060 | 1.3928 | 0.5571 | 656,358 | +16.7 % |
| `dog` | `avifenc-all-444` | `ok` | 81 | 86.809 | 1.6045 | 0.6174 | 569,397 | +1.2 % |
| `dog` | `ferrisma-one-444` | `ok` | 80 | 86.941 | 1.4328 | 0.6136 | 557,669 | −0.9 % |
| `dog` | `sharp-one-444` | `ok` | 86 | 87.119 | 1.2928 | 0.5571 | 650,111 | +15.6 % |
| `dog` | `vips-one-444` | `ok` | 86 | 87.079 | 1.3035 | 0.5566 | 652,951 | +16.1 % |
| `dog` | `avifenc-one-444` | `ok` | 81 | 86.799 | 1.5627 | 0.6177 | 569,388 | +1.2 % |
| `dog` | `ferrisma-all-420` | `ok` | 81 | 86.710 | 1.7236 | 0.6173 | 575,567 | +2.3 % |
| `dog` | `sharp-all-420` | `ok` | 87 | 87.126 | 1.6729 | 0.5233 | 708,579 | +26.0 % |
| `dog` | `vips-all-420` | `ok` | 87 | 87.117 | 1.6729 | 0.5234 | 709,156 | +26.1 % |
| `dog` | `avifenc-all-420` | `ok` | 81 | 86.676 | 1.8171 | 0.6220 | 579,646 | +3.0 % |
| `flower` | `ferrisma-all-444` | `ok` | 81 | 88.541 | 1.5432 | 0.6009 | 274,890 | 0.0 % |
| `flower` | `sharp-all-444` | `ok` | 85 | 88.505 | 1.4217 | 0.5829 | 294,444 | +7.1 % |
| `flower` | `vips-all-444` | `ok` | 85 | 88.505 | 1.4217 | 0.5829 | 294,444 | +7.1 % |
| `flower` | `avifenc-all-444` | `ok` | 81 | 88.492 | 1.4385 | 0.6040 | 276,390 | +0.5 % |
| `flower` | `ferrisma-one-444` | `ok` | 81 | 88.528 | 1.6494 | 0.6007 | 274,417 | −0.2 % |
| `flower` | `sharp-one-444` | `ok` | 85 | 88.505 | 1.4032 | 0.5812 | 292,746 | +6.5 % |
| `flower` | `vips-one-444` | `ok` | 85 | 88.505 | 1.4032 | 0.5812 | 292,746 | +6.5 % |
| `flower` | `avifenc-one-444` | `ok` | 81 | 88.471 | 1.6471 | 0.6045 | 277,102 | +0.8 % |
| `flower` | `ferrisma-all-420` | `ok` | 81 | 88.296 | 1.6677 | 0.6128 | 281,703 | +2.5 % |
| `flower` | `sharp-all-420` | `ok` | 86 | 88.361 | 1.5900 | 0.5750 | 312,343 | +13.6 % |
| `flower` | `vips-all-420` | `ok` | 86 | 88.361 | 1.5900 | 0.5750 | 312,343 | +13.6 % |
| `flower` | `avifenc-all-420` | `ok` | 82 | 88.730 | 1.5859 | 0.5868 | 283,543 | +3.1 % |
| `kodim03` | `ferrisma-all-444` | `ok` | 80 | 87.870 | 1.5507 | 0.5712 | 28,991 | 0.0 % |
| `kodim03` | `sharp-all-444` | `ok` | 86 | 87.757 | 1.1916 | 0.5386 | 34,429 | +18.8 % |
| `kodim03` | `vips-all-444` | `ok` | 86 | 87.757 | 1.1916 | 0.5386 | 34,429 | +18.8 % |
| `kodim03` | `avifenc-all-444` | `ok` | 81 | 87.795 | 1.3974 | 0.5774 | 29,228 | +0.8 % |
| `kodim03` | `ferrisma-one-444` | `ok` | 81 | 87.846 | 1.4885 | 0.5723 | 29,048 | +0.2 % |
| `kodim03` | `sharp-one-444` | `ok` | 86 | 87.862 | 1.2585 | 0.5373 | 33,582 | +15.8 % |
| `kodim03` | `vips-one-444` | `ok` | 86 | 87.862 | 1.2585 | 0.5373 | 33,582 | +15.8 % |
| `kodim03` | `avifenc-one-444` | `ok` | 81 | 87.839 | 1.4651 | 0.5773 | 29,103 | +0.4 % |
| `kodim03` | `ferrisma-all-420` | `ok` | 84 | 88.044 | 2.1657 | 0.5133 | 33,233 | +14.6 % |
| `kodim03` | `sharp-all-420` | `ok` | 91 | 87.648 | 2.1782 | 0.4826 | 45,117 | +55.6 % |
| `kodim03` | `vips-all-420` | `ok` | 91 | 87.648 | 2.1782 | 0.4826 | 45,117 | +55.6 % |
| `kodim03` | `avifenc-all-420` | `ok` | 84 | 87.970 | 2.0907 | 0.5189 | 33,696 | +16.2 % |
| `kodim23` | `ferrisma-all-444` | `ok` | 80 | 87.651 | 1.4160 | 0.6284 | 27,900 | 0.0 % |
| `kodim23` | `sharp-all-444` | `ok` | 84 | 87.713 | 1.4138 | 0.6331 | 30,553 | +9.5 % |
| `kodim23` | `vips-all-444` | `ok` | 84 | 87.713 | 1.4138 | 0.6331 | 30,553 | +9.5 % |
| `kodim23` | `avifenc-all-444` | `ok` | 81 | 87.443 | 1.3796 | 0.6323 | 28,551 | +2.3 % |
| `kodim23` | `ferrisma-one-444` | `ok` | 81 | 87.551 | 1.4124 | 0.6291 | 28,168 | +1.0 % |
| `kodim23` | `sharp-one-444` | `ok` | 85 | 87.560 | 1.3484 | 0.6310 | 30,668 | +9.9 % |
| `kodim23` | `vips-one-444` | `ok` | 85 | 87.560 | 1.3484 | 0.6310 | 30,668 | +9.9 % |
| `kodim23` | `avifenc-one-444` | `ok` | 81 | 87.603 | 1.3746 | 0.6330 | 28,267 | +1.3 % |
| `kodim23` | `ferrisma-all-420` | `ok` | 80 | 87.822 | 1.9339 | 0.6492 | 27,709 | −0.7 % |
| `kodim23` | `sharp-all-420` | `ok` | 86 | 87.517 | 1.8955 | 0.6422 | 32,376 | +16.0 % |
| `kodim23` | `vips-all-420` | `ok` | 86 | 87.517 | 1.8955 | 0.6422 | 32,376 | +16.0 % |
| `kodim23` | `avifenc-all-420` | `ok` | 81 | 87.585 | 1.8338 | 0.6527 | 28,415 | +1.8 % |

### Target B (Sharp Default Range, SSIMULACRA2 68.2–73.1)

| Image | Config | Status | `q_nearest` | SSIMULACRA2 | Butteraugli max | Butteraugli 3-norm | Bytes at Target | vs Ferrisma `all-444` |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `dog` | `ferrisma-all-444` | `ok` | 50 | 68.739 | 4.6826 | 1.2662 | 187,096 | 0.0 % |
| `dog` | `sharp-all-444` | `ok` | 51 | 68.219 | 4.0683 | 1.2764 | 181,615 | −2.9 % |
| `dog` | `vips-all-444` | `ok` | 51 | 68.219 | 4.0683 | 1.2764 | 181,615 | −2.9 % |
| `dog` | `avifenc-all-444` | `ok` | 50 | 68.703 | 5.0360 | 1.2692 | 187,439 | +0.2 % |
| `dog` | `ferrisma-one-444` | `ok` | 50 | 68.645 | 5.0525 | 1.2685 | 185,930 | −0.6 % |
| `dog` | `sharp-one-444` | `ok` | 50 | 68.317 | 4.3465 | 1.2736 | 179,238 | −4.2 % |
| `dog` | `vips-one-444` | `ok` | 50 | 68.346 | 4.1288 | 1.2732 | 179,061 | −4.3 % |
| `dog` | `avifenc-one-444` | `ok` | 50 | 68.753 | 4.5836 | 1.2687 | 187,108 | 0.0 % |
| `dog` | `ferrisma-all-420` | `ok` | 51 | 67.841 | 5.0318 | 1.2761 | 189,027 | +1.0 % |
| `dog` | `sharp-all-420` | `ok` | 52 | 68.482 | 3.7887 | 1.2465 | 185,246 | −1.0 % |
| `dog` | `vips-all-420` | `ok` | 52 | 68.531 | 3.8121 | 1.2441 | 185,038 | −1.1 % |
| `dog` | `avifenc-all-420` | `ok` | 51 | 67.877 | 5.6176 | 1.2783 | 188,747 | +0.9 % |
| `flower` | `ferrisma-all-444` | `ok` | 50 | 73.679 | 4.2315 | 1.2610 | 92,365 | 0.0 % |
| `flower` | `sharp-all-444` | `ok` | 51 | 73.125 | 4.1693 | 1.2723 | 89,349 | −3.3 % |
| `flower` | `vips-all-444` | `ok` | 51 | 73.125 | 4.1693 | 1.2723 | 89,349 | −3.3 % |
| `flower` | `avifenc-all-444` | `ok` | 50 | 73.722 | 4.5676 | 1.2596 | 92,267 | −0.1 % |
| `flower` | `ferrisma-one-444` | `ok` | 50 | 73.695 | 3.9085 | 1.2617 | 91,786 | −0.6 % |
| `flower` | `sharp-one-444` | `ok` | 50 | 73.266 | 3.6208 | 1.2666 | 86,909 | −5.9 % |
| `flower` | `vips-one-444` | `ok` | 50 | 73.266 | 3.6208 | 1.2666 | 86,909 | −5.9 % |
| `flower` | `avifenc-one-444` | `ok` | 50 | 73.758 | 3.9357 | 1.2607 | 92,242 | −0.1 % |
| `flower` | `ferrisma-all-420` | `ok` | 51 | 72.719 | 3.8585 | 1.2794 | 92,333 | 0.0 % |
| `flower` | `sharp-all-420` | `ok` | 53 | 72.933 | 3.8324 | 1.2536 | 90,532 | −2.0 % |
| `flower` | `vips-all-420` | `ok` | 53 | 72.933 | 3.8324 | 1.2536 | 90,532 | −2.0 % |
| `flower` | `avifenc-all-420` | `ok` | 52 | 73.733 | 3.5705 | 1.2281 | 92,926 | +0.6 % |
| `kodim03` | `ferrisma-all-444` | `ok` | 50 | 69.302 | 3.2637 | 1.1992 | 10,630 | 0.0 % |
| `kodim03` | `sharp-all-444` | `ok` | 50 | 69.116 | 3.1234 | 1.2039 | 10,888 | +2.4 % |
| `kodim03` | `vips-all-444` | `ok` | 50 | 69.116 | 3.1234 | 1.2039 | 10,888 | +2.4 % |
| `kodim03` | `avifenc-all-444` | `ok` | 50 | 69.423 | 3.2416 | 1.2084 | 10,571 | −0.6 % |
| `kodim03` | `ferrisma-one-444` | `ok` | 50 | 69.374 | 3.2680 | 1.1987 | 10,638 | +0.1 % |
| `kodim03` | `sharp-one-444` | `ok` | 50 | 69.688 | 3.3449 | 1.1920 | 10,349 | −2.6 % |
| `kodim03` | `vips-one-444` | `ok` | 50 | 69.688 | 3.3449 | 1.1920 | 10,349 | −2.6 % |
| `kodim03` | `avifenc-one-444` | `ok` | 50 | 69.913 | 3.6852 | 1.1993 | 10,481 | −1.4 % |
| `kodim03` | `ferrisma-all-420` | `ok` | 51 | 68.574 | 3.1773 | 1.2259 | 10,620 | −0.1 % |
| `kodim03` | `sharp-all-420` | `ok` | 52 | 69.668 | 3.4327 | 1.1883 | 10,855 | +2.1 % |
| `kodim03` | `vips-all-420` | `ok` | 52 | 69.668 | 3.4327 | 1.1883 | 10,855 | +2.1 % |
| `kodim03` | `avifenc-all-420` | `ok` | 51 | 68.479 | 3.9943 | 1.2331 | 10,630 | 0.0 % |
| `kodim23` | `ferrisma-all-444` | `ok` | 51 | 70.721 | 3.4296 | 1.2142 | 10,698 | 0.0 % |
| `kodim23` | `sharp-all-444` | `ok` | 51 | 70.883 | 3.3561 | 1.2074 | 10,745 | +0.4 % |
| `kodim23` | `vips-all-444` | `ok` | 51 | 70.883 | 3.3561 | 1.2074 | 10,745 | +0.4 % |
| `kodim23` | `avifenc-all-444` | `ok` | 51 | 70.503 | 3.9234 | 1.2176 | 10,769 | +0.7 % |
| `kodim23` | `ferrisma-one-444` | `ok` | 51 | 70.554 | 3.3884 | 1.2139 | 10,745 | +0.4 % |
| `kodim23` | `sharp-one-444` | `ok` | 50 | 71.267 | 3.2762 | 1.2065 | 10,194 | −4.7 % |
| `kodim23` | `vips-one-444` | `ok` | 50 | 71.267 | 3.2762 | 1.2065 | 10,194 | −4.7 % |
| `kodim23` | `avifenc-one-444` | `ok` | 51 | 70.780 | 3.5279 | 1.2132 | 10,681 | −0.2 % |
| `kodim23` | `ferrisma-all-420` | `ok` | 52 | 70.945 | 3.1800 | 1.1942 | 10,661 | −0.3 % |
| `kodim23` | `sharp-all-420` | `ok` | 53 | 70.636 | 3.5593 | 1.2018 | 10,739 | +0.4 % |
| `kodim23` | `vips-all-420` | `ok` | 53 | 70.636 | 3.5593 | 1.2018 | 10,739 | +0.4 % |
| `kodim23` | `avifenc-all-420` | `ok` | 52 | 71.179 | 3.4029 | 1.1888 | 10,622 | −0.7 % |

**What the 4-tool quality matching & Butteraugli show:**
1. **At high quality (Target A), Ferrisma 10-bit AOM beats Sharp 8-bit AOM on bytes across every image and config:** Sharp and standalone `vips` require **+7.1% to +18.8% more bytes** (`all-444`: `dog` +16.5%, `flower` +7.1%, `kodim03` +18.8%, `kodim23` +9.5%) to match Ferrisma's Target A SSIMULACRA2. This reverses the 2026-11-06 rav1e result where Sharp was 5–10% smaller.
2. **At Sharp's default quality (Target B, SSIMULACRA2 68–73), Ferrisma and Sharp are within ±3.4% bytes:** `dog` +3.0% for Ferrisma (`187,096` vs `181,615 B`), `flower` +3.4% (`92,365` vs `89,349 B`), `kodim03` −2.4% (`10,630` vs `10,888 B`), `kodim23` −0.4% (`10,698` vs `10,745 B`).
3. **Sharp 0.35.6 and standalone `vips` 8.19.0 agree bit-for-bit** on `flower`, `kodim03`, and `kodim23` (same `libvips`/`aom 3.15.3` math below 4× reduction), and within `0.1–0.4%` on `dog` (minor `mozjpeg` vs Homebrew `libjpeg-turbo` decode difference).
4. **Butteraugli catches 4:2:0 chroma-edge degradation at Target A:** On `kodim03`, `4:2:0` inflates both bytes (**+14.6%** Ferrisma, **+31.0%** Sharp/vips) and Butteraugli max (**+39.7%** Ferrisma `1.55 → 2.17`, **+82.8%** Sharp/vips `1.19 → 2.18`). On `kodim23`, `4:2:0` drives Butteraugli max up **+36.6%** on Ferrisma (`1.42 → 1.93`) and **+34.1%** on Sharp/vips (`1.41 → 1.90`).

## 7. Single-Image Latency, Peak RSS, Semantics, and Raw Samples (Target A, All 4 Tools)

All **48 / 48** lanes passed quality repeatability (`|actual − matched| ≤ 0.1`), target proximity (`|Δ| ≤ 0.5`), and independent `heif-info` + `ffprobe` semantic checks (`rejected_or_incomplete_cells: []`). Every output verified exact dimensions (`1600×2133`, `1600×1067`, `512×341`), alpha `no`, full range (`pc`), `bt709` / `iec61966-2-1` / `smpte170m`, and stripped metadata (`yuv444p10le`/`yuv420p10le` 10-bit + CICP `1/13/6` for Ferrisma and `avifenc`; `yuv444p`/`yuv420p` 8-bit for Sharp and `vips`).

| Image | Config | `q` | SSIMULACRA2 (`Δ`) | BA max / 3-norm | Bytes | Output SHA-256 | Load before/after | Wall p50 s | Wall p95 s | ± s | CPU/wall | In-proc ms | Peak RSS MiB |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `dog` | `ferrisma-all-444` | 81 | 86.889 (+0.000) | 1.4872 / 0.6133 | 562,499 | `a880d96c…da62` | 14.58 / 14.70 | 0.2541 | 0.2856 | 0.0144 | 6.94 | 224.2 | 180.0 |
| `dog` | `sharp-all-444` | 86 | 87.075 (+0.186) | 1.3928 / 0.5571 | 670,742 | `2874aa70…981c` | 14.70 / 19.99 | 1.1748 | 2.6222 | 0.5958 | 8.09 | 1017.8 | 441.8 |
| `dog` | `vips-all-444` | 86 | 87.060 (+0.171) | 1.3928 / 0.5571 | 670,833 | `8c564137…421d` | 19.99 / 27.42 | 1.9030 | 1.9753 | 0.0366 | 6.88 | - | 274.8 |
| `dog` | `avifenc-all-444` | 81 | 86.809 (−0.080) | 1.6045 / 0.6174 | 564,223 | `134f88a0…a684` | 27.42 / 20.41 | 3.5255 | 3.5825 | 0.0341 | 1.40 | - | 365.2 |
| `dog` | `ferrisma-one-444` | 80 | 86.941 (+0.052) | 1.4328 / 0.6136 | 560,080 | `adccddda…3f02` | 20.41 / 16.29 | 1.4782 | 1.4928 | 0.0084 | 0.99 | 1488.4 | 151.4 |
| `dog` | `sharp-one-444` | 86 | 87.119 (+0.230) | 1.2928 / 0.5571 | 668,374 | `d73c0db3…acc4` | 16.29 / 10.80 | 11.4142 | 12.2601 | 0.2784 | 0.99 | 11221.8 | 315.9 |
| `dog` | `vips-one-444` | 86 | 87.079 (+0.190) | 1.3035 / 0.5566 | 668,479 | `833a9755…4379` | 10.42 / 13.14 | 12.2585 | 13.4794 | 0.5744 | 0.98 | - | 194.9 |
| `dog` | `avifenc-one-444` | 81 | 86.799 (−0.090) | 1.5627 / 0.6177 | 564,176 | `59d2de05…8089` | 13.14 / 10.08 | 4.7339 | 5.7525 | 0.3436 | 0.97 | - | 364.6 |
| `dog` | `ferrisma-all-420` | 81 | 86.710 (−0.179) | 1.7236 / 0.6173 | 564,653 | `6ee05ab3…40f5` | 10.08 / 10.23 | 0.2011 | 0.2073 | 0.0044 | 7.86 | 185.0 | 127.4 |
| `dog` | `sharp-all-420` | 87 | 87.126 (+0.237) | 1.6729 / 0.5233 | 738,023 | `731f77f8…c26c` | 10.23 / 11.56 | 1.0164 | 1.0442 | 0.0136 | 10.67 | 918.5 | 389.4 |
| `dog` | `vips-all-420` | 87 | 87.117 (+0.228) | 1.6729 / 0.5234 | 737,815 | `fae96d53…b0d4` | 11.56 / 13.42 | 1.7904 | 2.7415 | 0.2967 | 6.28 | - | 274.0 |
| `dog` | `avifenc-all-420` | 81 | 86.676 (−0.213) | 1.8171 / 0.6220 | 566,461 | `66cdeef4…8088` | 13.42 / 10.31 | 3.4457 | 3.4894 | 0.0310 | 1.37 | - | 364.6 |
| `flower` | `ferrisma-all-444` | 81 | 88.541 (+0.000) | 1.5432 / 0.6009 | 274,887 | `06909a99…d794` | 10.20 / 10.20 | 0.1232 | 0.1272 | 0.0016 | 6.67 | 111.2 | 117.6 |
| `flower` | `sharp-all-444` | 85 | 88.505 (−0.036) | 1.4217 / 0.5829 | 293,026 | `b8febd41…7515` | 10.27 / 12.28 | 0.5391 | 0.5539 | 0.0078 | 9.52 | 441.4 | 236.2 |
| `flower` | `vips-all-444` | 85 | 88.505 (−0.036) | 1.4217 / 0.5829 | 293,026 | `b8febd41…7515` | 12.28 / 11.02 | 1.3096 | 1.3458 | 0.0233 | 4.47 | - | 129.9 |
| `flower` | `avifenc-all-444` | 81 | 88.492 (−0.049) | 1.4385 / 0.6040 | 275,156 | `c17a2d9a…e816` | 11.02 / 10.19 | 1.0278 | 1.0715 | 0.0195 | 1.66 | - | 123.6 |
| `flower` | `ferrisma-one-444` | 81 | 88.528 (−0.013) | 1.6494 / 0.6007 | 274,108 | `35c8561d…1402` | 10.19 / 9.92 | 0.7205 | 0.7353 | 0.0106 | 0.98 | 698.8 | 93.7 |
| `flower` | `sharp-one-444` | 85 | 88.505 (−0.036) | 1.4032 / 0.5812 | 291,337 | `50cfc870…0998` | 9.53 / 8.07 | 4.7531 | 5.0625 | 0.1294 | 1.00 | 4637.5 | 169.4 |
| `flower` | `vips-one-444` | 85 | 88.505 (−0.036) | 1.4032 / 0.5812 | 291,337 | `50cfc870…0998` | 7.91 / 8.78 | 5.6360 | 5.7419 | 0.0518 | 0.99 | - | 111.5 |
| `flower` | `avifenc-one-444` | 81 | 88.471 (−0.070) | 1.6471 / 0.6045 | 275,265 | `1095c971…fb61` | 8.78 / 9.16 | 1.6415 | 1.6869 | 0.0176 | 0.99 | - | 123.7 |
| `flower` | `ferrisma-all-420` | 81 | 88.296 (−0.245) | 1.6677 / 0.6128 | 275,538 | `9030a09c…44f5` | 9.16 / 8.99 | 0.1100 | 0.1134 | 0.0015 | 6.80 | 97.9 | 88.2 |
| `flower` | `sharp-all-420` | 86 | 88.361 (−0.180) | 1.5900 / 0.5750 | 301,556 | `b5e97f1b…76a9` | 8.99 / 9.64 | 0.4891 | 0.4931 | 0.0043 | 9.60 | 419.9 | 209.8 |
| `flower` | `vips-all-420` | 86 | 88.361 (−0.180) | 1.5900 / 0.5750 | 301,556 | `b5e97f1b…76a9` | 9.64 / 10.18 | 1.2721 | 1.4249 | 0.0596 | 4.29 | - | 130.2 |
| `flower` | `avifenc-all-420` | 82 | 88.730 (+0.189) | 1.5859 / 0.5868 | 289,348 | `67b9c547…f4bc` | 10.18 / 11.77 | 1.0551 | 1.2451 | 0.0740 | 1.59 | - | 123.6 |
| `kodim03` | `ferrisma-all-444` | 80 | 87.870 (+0.000) | 1.5507 / 0.5712 | 28,991 | `467f094e…33ba` | 11.54 / 11.54 | 0.0550 | 0.0572 | 0.0012 | 1.80 | 44.2 | 28.8 |
| `kodim03` | `sharp-all-444` | 86 | 87.757 (−0.113) | 1.1916 / 0.5386 | 33,922 | `e624e3e7…273c` | 11.54 / 11.50 | 0.1834 | 0.1861 | 0.0017 | 3.79 | 106.4 | 97.1 |
| `kodim03` | `vips-all-444` | 86 | 87.757 (−0.113) | 1.1916 / 0.5386 | 33,922 | `e624e3e7…273c` | 11.50 / 12.19 | 0.9818 | 1.0092 | 0.0273 | 1.50 | - | 44.9 |
| `kodim03` | `avifenc-all-444` | 81 | 87.795 (−0.075) | 1.3974 / 0.5774 | 28,974 | `58a00193…3e38` | 12.19 / 12.19 | 0.1654 | 0.1672 | 0.0009 | 1.19 | - | 24.7 |
| `kodim03` | `ferrisma-one-444` | 81 | 87.846 (−0.024) | 1.4885 / 0.5723 | 29,001 | `1ffd888f…764b` | 12.19 / 11.77 | 0.0849 | 0.0860 | 0.0006 | 0.92 | 74.8 | 19.2 |
| `kodim03` | `sharp-one-444` | 86 | 87.862 (−0.008) | 1.2585 / 0.5373 | 33,545 | `817a2acb…b97a` | 11.77 / 10.40 | 0.6429 | 0.6475 | 0.0021 | 1.01 | 569.9 | 80.3 |
| `kodim03` | `vips-one-444` | 86 | 87.862 (−0.008) | 1.2585 / 0.5373 | 33,545 | `817a2acb…b97a` | 10.40 / 9.35 | 1.4190 | 1.4625 | 0.0325 | 0.98 | - | 35.1 |
| `kodim03` | `avifenc-one-444` | 81 | 87.839 (−0.031) | 1.4651 / 0.5773 | 28,987 | `5b427bbe…619a` | 9.35 / 9.00 | 0.2183 | 0.2550 | 0.0146 | 0.95 | - | 20.9 |
| `kodim03` | `ferrisma-all-420` | 84 | 88.044 (+0.174) | 2.1657 / 0.5133 | 34,022 | `17d9c611…cb8b` | 9.00 / 9.00 | 0.0541 | 0.0553 | 0.0010 | 1.79 | 42.0 | 24.0 |
| `kodim03` | `sharp-all-420` | 91 | 87.648 (−0.222) | 2.1782 / 0.4826 | 43,373 | `99f52d6f…1755` | 9.00 / 10.68 | 0.1704 | 0.1729 | 0.0012 | 3.88 | 136.1 | 92.8 |
| `kodim03` | `vips-all-420` | 91 | 87.648 (−0.222) | 2.1782 / 0.4826 | 43,373 | `99f52d6f…1755` | 10.68 / 10.04 | 0.9650 | 0.9913 | 0.0134 | 1.48 | - | 40.5 |
| `kodim03` | `avifenc-all-420` | 84 | 87.970 (+0.100) | 2.0907 / 0.5189 | 34,041 | `40311c66…418d` | 10.04 / 10.04 | 0.1711 | 0.1851 | 0.0050 | 1.16 | - | 21.0 |
| `kodim23` | `ferrisma-all-444` | 80 | 87.651 (+0.000) | 1.4160 / 0.6284 | 27,901 | `39a6e8a8…01db` | 10.04 / 9.88 | 0.0529 | 0.0605 | 0.0025 | 1.89 | 41.7 | 29.5 |
| `kodim23` | `sharp-all-444` | 84 | 87.713 (+0.062) | 1.4138 / 0.6331 | 30,754 | `a853366f…b148` | 9.88 / 9.88 | 0.1662 | 0.1734 | 0.0025 | 3.90 | 92.4 | 96.2 |
| `kodim23` | `vips-all-444` | 84 | 87.713 (+0.062) | 1.4138 / 0.6331 | 30,754 | `a853366f…b148` | 9.88 / 8.74 | 0.9228 | 0.9627 | 0.0159 | 1.50 | - | 45.0 |
| `kodim23` | `avifenc-all-444` | 81 | 87.443 (−0.208) | 1.3796 / 0.6323 | 28,107 | `773dce68…8f61` | 8.74 / 8.74 | 0.1658 | 0.1762 | 0.0047 | 1.21 | - | 24.8 |
| `kodim23` | `ferrisma-one-444` | 81 | 87.551 (−0.100) | 1.4124 / 0.6291 | 27,982 | `36f774b0…5047` | 8.74 / 8.74 | 0.0968 | 0.1034 | 0.0028 | 0.87 | 76.5 | 19.2 |
| `kodim23` | `sharp-one-444` | 85 | 87.560 (−0.091) | 1.3484 / 0.6310 | 30,354 | `bc81020c…fe4c` | 8.44 / 7.83 | 0.6167 | 0.6190 | 0.0023 | 1.01 | 543.8 | 80.4 |
| `kodim23` | `vips-one-444` | 85 | 87.560 (−0.091) | 1.3484 / 0.6310 | 30,354 | `bc81020c…fe4c` | 7.83 / 6.87 | 1.3650 | 1.7894 | 0.1439 | 0.97 | - | 35.1 |
| `kodim23` | `avifenc-one-444` | 81 | 87.603 (−0.048) | 1.3746 / 0.6330 | 28,154 | `5614e9a0…8ec0` | 6.87 / 6.64 | 0.1944 | 0.2002 | 0.0019 | 0.96 | - | 18.9 |
| `kodim23` | `ferrisma-all-420` | 80 | 87.822 (+0.171) | 1.9339 / 0.6492 | 28,102 | `163574d2…2da8` | 6.64 / 6.64 | 0.0479 | 0.0519 | 0.0014 | 1.84 | 37.9 | 23.9 |
| `kodim23` | `sharp-all-420` | 86 | 87.517 (−0.134) | 1.8955 / 0.6422 | 31,615 | `d48dde41…24b2` | 6.64 / 9.79 | 0.3213 | 0.4419 | 0.0488 | 2.03 | 173.5 | 91.8 |
| `kodim23` | `vips-all-420` | 86 | 87.517 (−0.134) | 1.8955 / 0.6422 | 31,615 | `d48dde41…24b2` | 11.65 / 15.71 | 1.0138 | 1.4526 | 0.1478 | 1.35 | - | 40.1 |
| `kodim23` | `avifenc-all-420` | 81 | 87.585 (−0.066) | 1.8338 / 0.6527 | 28,259 | `e8648645…7d92` | 15.71 / 18.29 | 0.2532 | 0.2745 | 0.0150 | 1.02 | - | 19.9 |

**Ferrisma vs Sharp 0.35.6 & standalone `vips` 8.19.0 ratios (Target A, >1× means Ferrisma is faster / smaller / lower RSS):**

| Image | Lane | Sharp/Ferrisma wall | Sharp/Ferrisma in-proc | Sharp/Ferrisma RSS | Sharp vs Ferrisma bytes (at `q`) | vips/Ferrisma wall | vips/Ferrisma RSS |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `dog` | `all-444` | 4.62× | 4.54× | 2.45× | +19.2 % | 7.49× | 1.53× |
| `dog` | `one-444` | 7.72× | 7.54× | 2.09× | +19.3 % | 8.29× | 1.29× |
| `dog` | `all-420` | 5.05× | 4.96× | 3.06× | +30.7 % | 8.90× | 2.15× |
| `flower` | `all-444` | 4.38× | 3.97× | 2.01× | +6.6 % | 10.63× | 1.10× |
| `flower` | `one-444` | 6.60× | 6.64× | 1.81× | +6.3 % | 7.82× | 1.19× |
| `flower` | `all-420` | 4.45× | 4.29× | 2.38× | +9.4 % | 11.56× | 1.48× |
| `kodim03` | `all-444` | 3.33× | 2.41× | 3.37× | +17.0 % | 17.85× | 1.56× |
| `kodim03` | `one-444` | 7.57× | 7.62× | 4.18× | +15.7 % | 16.71× | 1.83× |
| `kodim03` | `all-420` | 3.15× | 3.24× | 3.87× | +27.5 % | 17.84× | 1.69× |
| `kodim23` | `all-444` | 3.14× | 2.22× | 3.26× | +10.2 % | 17.44× | 1.53× |
| `kodim23` | `one-444` | 6.37× | 7.11× | 4.18× | +8.5 % | 14.10× | 1.82× |
| `kodim23` | `all-420` | 6.71× | 4.58× | 3.83× | +12.5 % | 21.16× | 1.68× |

<details>
<summary>Raw Hyperfine wall-clock samples (seconds, 10 runs after 1 warmup) and reference hashes</summary>

- Reference SHA-256: `dog` `e745ed1c81f01c6b154329fff4cf5ba10dc01c90b4751db97adc2cb6e770b9fc`, `flower` `bff2190d0528d54cdce7e90531161264a703524d35a1c7255698ff8aaf43849b`, `kodim03` `ec19888d210e3506e9e3b94b0d9d2017d662aedde63f0696846650b1f2852691`, `kodim23` `8f3ca73a61160224bd836443b7ab199177dd09ddfbf32345e7d016e25256a07a`.
- `dog ferrisma-all-444`: `[0.254688, 0.257539, 0.28555, 0.249878, 0.273733, 0.278917, 0.246683, 0.249442, 0.253511, 0.246199]`
- `dog sharp-all-444`: `[1.22107, 1.151476, 2.622232, 2.424999, 2.003834, 1.194627, 1.155001, 1.129175, 1.115591, 1.137679]`
- `dog vips-all-444`: `[1.893938, 1.858151, 1.872484, 1.975317, 1.9121, 1.912436, 1.887037, 1.912951, 1.960542, 1.889167]`
- `dog avifenc-all-444`: `[3.521925, 3.507667, 3.508884, 3.508624, 3.494727, 3.529016, 3.55415, 3.576787, 3.582535, 3.581838]`
- `dog ferrisma-one-444`: `[1.486776, 1.483918, 1.474348, 1.472535, 1.468536, 1.466277, 1.483385, 1.492774, 1.480881, 1.475455]`
- `dog sharp-one-444`: `[11.573379, 11.544558, 11.42367, 11.404792, 11.350293, 11.334532, 11.396318, 11.305862, 12.260106, 11.518788]`
- `dog vips-one-444`: `[12.210385, 12.233606, 13.338671, 12.409945, 12.622201, 13.4794, 11.79611, 11.93246, 11.932041, 12.283442]`
- `dog avifenc-one-444`: `[5.752499, 5.211303, 4.943162, 4.735162, 4.732689, 4.755193, 4.684545, 4.705557, 4.718018, 4.690179]`
- `dog ferrisma-all-420`: `[0.202194, 0.199306, 0.198437, 0.200057, 0.19351, 0.202592, 0.202954, 0.203875, 0.207276, 0.193503]`
- `dog sharp-all-420`: `[1.038644, 1.008071, 1.044185, 1.016599, 1.025288, 1.005357, 1.009087, 1.00704, 1.025358, 1.016251]`
- `dog vips-all-420`: `[1.868372, 1.78757, 1.768515, 1.770746, 1.79116, 1.871029, 1.923041, 1.78959, 1.789491, 2.741457]`
- `dog avifenc-all-420`: `[3.443767, 3.480881, 3.489426, 3.422824, 3.463478, 3.454777, 3.429667, 3.447724, 3.418067, 3.385919]`
- `flower ferrisma-all-444`: `[0.122159, 0.121301, 0.122659, 0.127219, 0.123318, 0.123179, 0.122353, 0.124017, 0.123377, 0.123826]`
- `flower sharp-all-444`: `[0.539177, 0.531053, 0.547663, 0.538945, 0.530396, 0.533951, 0.553948, 0.541433, 0.544947, 0.532121]`
- `flower vips-all-444`: `[1.301546, 1.317781, 1.292528, 1.311685, 1.2755, 1.307461, 1.304559, 1.345332, 1.345827, 1.339102]`
- `flower avifenc-all-444`: `[1.071535, 1.067118, 1.0477, 1.036211, 1.027553, 1.028035, 1.020274, 1.022175, 1.017329, 1.024132]`
- `flower ferrisma-one-444`: `[0.714221, 0.73037, 0.732634, 0.735319, 0.725639, 0.708106, 0.709994, 0.715305, 0.709717, 0.729109]`
- `flower sharp-one-444`: `[4.820195, 4.82308, 4.806171, 5.062531, 4.853646, 4.700113, 4.66343, 4.660646, 4.664228, 4.659695]`
- `flower vips-one-444`: `[5.559336, 5.639985, 5.621932, 5.667648, 5.622916, 5.718498, 5.741909, 5.626578, 5.647235, 5.63203]`
- `flower avifenc-one-444`: `[1.686879, 1.645463, 1.639884, 1.643199, 1.659825, 1.631628, 1.638671, 1.657927, 1.637698, 1.62565]`
- `flower ferrisma-all-420`: `[0.111196, 0.108295, 0.11008, 0.108634, 0.110397, 0.109888, 0.109509, 0.108895, 0.113433, 0.110129]`
- `flower sharp-all-420`: `[0.485735, 0.489045, 0.491984, 0.49058, 0.480433, 0.493117, 0.492279, 0.489192, 0.483045, 0.485077]`
- `flower vips-all-420`: `[1.280434, 1.246288, 1.250852, 1.263731, 1.243339, 1.240256, 1.424944, 1.353985, 1.308527, 1.311796]`
- `flower avifenc-all-420`: `[1.051842, 1.197974, 1.096069, 1.046926, 1.047138, 1.04425, 1.042372, 1.245054, 1.15056, 1.058337]`
- `kodim03 ferrisma-all-444`: `[0.057001, 0.057248, 0.053834, 0.055461, 0.053963, 0.056135, 0.054329, 0.054911, 0.055134, 0.054048]`
- `kodim03 sharp-all-444`: `[0.18122, 0.183669, 0.182798, 0.183393, 0.183496, 0.185438, 0.186102, 0.185107, 0.182676, 0.180759]`
- `kodim03 vips-all-444`: `[0.979146, 1.009158, 0.970418, 0.99189, 1.002617, 0.997388, 0.984403, 0.964554, 0.926062, 0.938075]`
- `kodim03 avifenc-all-444`: `[0.165152, 0.164691, 0.165685, 0.164466, 0.164843, 0.166947, 0.167158, 0.165313, 0.165585, 0.165975]`
- `kodim03 ferrisma-one-444`: `[0.085988, 0.084543, 0.084302, 0.08484, 0.08508, 0.085272, 0.085837, 0.084651, 0.084224, 0.085042]`
- `kodim03 sharp-one-444`: `[0.643355, 0.638977, 0.642815, 0.643578, 0.641872, 0.642977, 0.642879, 0.647547, 0.643157, 0.642012]`
- `kodim03 vips-one-444`: `[1.39339, 1.392277, 1.391818, 1.395955, 1.393629, 1.442071, 1.462484, 1.461523, 1.456313, 1.44711]`
- `kodim03 avifenc-one-444`: `[0.219099, 0.217233, 0.223265, 0.24442, 0.254989, 0.236835, 0.213519, 0.21749, 0.213291, 0.21637]`
- `kodim03 ferrisma-all-420`: `[0.05528, 0.055043, 0.054911, 0.052811, 0.053411, 0.052893, 0.052179, 0.054285, 0.054074, 0.054201]`
- `kodim03 sharp-all-420`: `[0.171616, 0.170401, 0.170404, 0.171283, 0.172938, 0.169319, 0.169635, 0.171499, 0.169652, 0.169399]`
- `kodim03 vips-all-420`: `[0.991267, 0.974505, 0.974595, 0.980057, 0.961792, 0.958425, 0.967421, 0.949845, 0.949219, 0.962555]`
- `kodim03 avifenc-all-420`: `[0.173299, 0.171233, 0.17101, 0.171806, 0.170943, 0.170235, 0.178138, 0.167829, 0.185065, 0.170651]`
- `kodim23 ferrisma-all-444`: `[0.054035, 0.052843, 0.053345, 0.052767, 0.053285, 0.052394, 0.052614, 0.053023, 0.060465, 0.051435]`
- `kodim23 sharp-all-444`: `[0.173388, 0.167789, 0.164621, 0.165282, 0.166449, 0.165974, 0.166879, 0.168382, 0.16553, 0.165817]`
- `kodim23 vips-all-444`: `[0.917478, 0.925172, 0.911738, 0.911721, 0.91753, 0.94023, 0.936494, 0.96271, 0.934583, 0.920423]`
- `kodim23 avifenc-all-444`: `[0.165783, 0.165838, 0.163204, 0.16463, 0.164052, 0.16504, 0.176186, 0.173226, 0.17216, 0.172226]`
- `kodim23 ferrisma-one-444`: `[0.094755, 0.09714, 0.093846, 0.099687, 0.095375, 0.099393, 0.09632, 0.103374, 0.097283, 0.096458]`
- `kodim23 sharp-one-444`: `[0.612779, 0.615887, 0.615085, 0.618211, 0.613623, 0.617513, 0.618993, 0.61877, 0.618505, 0.614831]`
- `kodim23 vips-one-444`: `[1.36309, 1.366939, 1.402912, 1.789392, 1.427319, 1.391755, 1.308384, 1.305987, 1.314448, 1.317202]`
- `kodim23 avifenc-one-444`: `[0.200192, 0.194951, 0.194266, 0.194456, 0.194983, 0.193806, 0.19556, 0.193551, 0.193846, 0.194223]`
- `kodim23 ferrisma-all-420`: `[0.048249, 0.047884, 0.047905, 0.048262, 0.046915, 0.047041, 0.047187, 0.047159, 0.048314, 0.051905]`
- `kodim23 sharp-all-420`: `[0.325093, 0.286876, 0.317559, 0.309288, 0.34326, 0.395685, 0.315413, 0.285338, 0.340833, 0.441933]`
- `kodim23 vips-all-420`: `[1.452572, 1.008206, 1.003899, 1.00944, 0.979398, 1.01222, 1.015313, 1.078414, 1.219604, 1.15186]`
- `kodim23 avifenc-all-420`: `[0.249814, 0.256662, 0.234203, 0.238061, 0.265447, 0.274507, 0.267531, 0.23668, 0.265814, 0.240384]`

</details>

## 8. High-MP Real-Photo Corpus (24.0 / 42.2 / 60.2 MP Originals & 48 MP Crop Lane)

Quality-matched (`all-444`, Target A = `ferrisma-q80`, 1 warmup + 5 `hyperfine` runs) across the verified external Wikimedia originals (`mountain` 24.0 MP, `deer` 24.0 MP, `elcito` 42.2 MP, `beach` 60.2 MP) plus the explicitly labeled `beach-48` derived crop lane (`independent_input_photo: false`, `proves_partial_decode: false`). All **15 / 15** cells passed quality matching and independent `heif-info`/`ffprobe` semantic checks (`rejected: []`).

| Lane (MP, Identity) | Config | `q` | SSIMULACRA2 (`Δ`) | BA max / 3-norm | Bytes (`at target`) | Output SHA-256 | Load before/after | Wall p50 / p95 (s) | CPU/wall | In-proc ms | Peak RSS MiB |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- | ---: | ---: | ---: | ---: |
| `mountain` (24.0 MP, indep.) | `ferrisma-all-444` | 80 | 85.728 (+0.000) | 1.5113 / 0.5223 | 401,599 (401,592) | `6affc702…fc61` | 7.48 / 7.28 | 0.2345 / 0.2380 | 4.69 | 222.4 | 130.9 |
| `mountain` (24.0 MP, indep.) | `sharp-all-444` | 86 | 85.622 (−0.106) | 1.6549 / 0.5764 | 475,307 (482,472) | `8f976c72…45a1` | 7.28 / 7.32 | 0.9767 / 1.0732 | 6.74 | 955.8 | 427.7 |
| `mountain` (24.0 MP, indep.) | `vips-all-444` | 86 | 85.622 (−0.106) | 1.6549 / 0.5764 | 475,307 (482,472) | `8f976c72…45a1` | 8.82 / 8.76 | 1.7703 / 1.7876 | 4.31 | - | 471.6 |
| `deer` (24.0 MP, indep.) | `ferrisma-all-444` | 81 | 86.900 (+0.000) | 1.4132 / 0.6560 | 334,245 (334,247) | `0c8fa56f…13fa` | 12.88 / 12.57 | 0.2091 / 0.2133 | 5.27 | 193.3 | 131.2 |
| `deer` (24.0 MP, indep.) | `sharp-all-444` | 83 | 86.928 (+0.028) | 1.4711 / 0.6483 | 358,158 (356,982) | `c602230e…cc5b` | 12.57 / 15.19 | 0.9975 / 1.2922 | 6.50 | 1053.3 | 432.5 |
| `deer` (24.0 MP, indep.) | `vips-all-444` | 83 | 86.928 (+0.028) | 1.4711 / 0.6483 | 358,158 (356,982) | `c602230e…cc5b` | 16.94 / 18.78 | 1.7458 / 1.7661 | 4.28 | - | 472.0 |
| `elcito` (42.2 MP, indep.) | `ferrisma-all-444` | 81 | 84.381 (+0.000) | 1.4019 / 0.5283 | 233,706 (233,715) | `b2e7e80b…2b4a` | 20.21 / 20.40 | 0.5772 / 0.5883 | 5.06 | 566.7 | 151.4 |
| `elcito` (42.2 MP, indep.) | `sharp-all-444` | 87 | 84.578 (+0.197) | 1.5756 / 0.5658 | 325,570 (317,012) | `60dc7869…c066` | 20.40 / 18.70 | 1.5589 / 1.6798 | 6.73 | 1422.4 | 633.6 |
| `elcito` (42.2 MP, indep.) | `vips-all-444` | 86 | 83.999 (−0.382) | 1.5299 / 0.5860 | 294,757 (311,621) | `cfa411c4…f611` | 17.76 / 16.91 | 2.5069 / 2.6562 | 4.37 | - | 676.3 |
| `beach` (60.2 MP, indep.) | `ferrisma-all-444` | 80 | 86.514 (+0.000) | 1.4972 / 0.5144 | 370,878 (370,876) | `a1333ac9…dcc8` | 11.40 / 11.40 | 0.1845 / 0.2027 | 8.16 | 170.8 | 146.7 |
| `beach` (60.2 MP, indep.) | `sharp-all-444` | 85 | 86.423 (−0.091) | 1.5095 / 0.5010 | 401,479 (404,759) | `2e375a8e…f499` | 11.40 / 9.84 | 1.2599 / 1.2723 | 5.52 | 1118.8 | 700.3 |
| `beach` (60.2 MP, indep.) | `vips-all-444` | 84 | 86.697 (+0.183) | 1.4691 / 0.4971 | 405,052 (399,521) | `1b3c689a…f87a` | 9.77 / 8.80 | 2.2475 / 2.2612 | 3.72 | - | 860.0 |
| `beach-48` (60.2→48 MP crop) | `ferrisma-all-444` | 81 | 86.323 (+0.000) | 1.6194 / 0.5168 | 411,465 (411,476) | `76c3e396…d21b` | 8.46 / 8.46 | 0.2835 / 0.2867 | 5.17 | 260.7 | 123.3 |
| `beach-48` (60.2→48 MP crop) | `sharp-all-444` | 86 | 86.555 (+0.232) | 1.9359 / 0.4859 | 465,688 (457,298) | `56d68cfb…db2d` | 8.11 / 7.41 | 1.2212 / 1.2423 | 6.33 | 1067.8 | 608.9 |
| `beach-48` (60.2→48 MP crop) | `vips-all-444` | 84 | 86.381 (+0.058) | 1.6184 / 0.5007 | 448,769 (446,401) | `09c4ed0e…2ded` | 7.29 / 8.05 | 2.1579 / 2.2037 | 4.03 | - | 846.3 |

**High-MP takeaways:**
1. **Ferrisma outperforms Sharp 0.35.6 and standalone `vips` 8.19.0 across every high-MP photo on latency, bytes, and peak RSS:**
   - `mountain` (24.0 MP): **4.17×** faster wall (**4.30×** in-process) than Sharp, **7.55×** faster than `vips`; **3.27×** lower RSS (`130.9` vs `427.7 MiB`); **16.8% smaller** at equal score.
   - `deer` (24.0 MP): **4.77×** faster wall (**5.45×** in-process) than Sharp, **8.35×** faster than `vips`; **3.30×** lower RSS (`131.2` vs `432.5 MiB`); **6.4% smaller** at equal score.
   - `elcito` (42.2 MP): **2.70×** faster wall (**2.51×** in-process) than Sharp, **4.34×** faster than `vips`; **4.18×** lower RSS (`151.4` vs `633.6 MiB`); **26.3% smaller** at equal score.
   - `beach` (60.2 MP): **6.83×** faster wall (**6.55×** in-process) than Sharp, **12.18×** faster than `vips`; **4.77×** lower RSS (`146.7` vs `700.3 MiB`); **8.4% smaller** at equal score.
   - `beach-48` (60.2→48 MP crop): **4.31×** faster wall (**4.10×** in-process) than Sharp, **7.61×** faster than `vips`; **4.94×** lower RSS (`123.3` vs `608.9 MiB`); **10.0% smaller** at equal score.
2. **Why `sharp` and `vips` diverge above 4× downscale (`elcito` 4.97×, `beach` 5.94×, `beach-48` 5.0×):** Sharp's `.resize()` uses libvips's default `gap=2.0` (which inserts a 2× integer box pre-shrink at ≥4× reduction), whereas `vips-avif.sh` passes `--gap 0.0` (exact Lanczos3). Below 4× (`mountain`/`deer` 3.75× and all default images), Sharp and `vips` produce byte-identical AVIFs.
3. **Parallel restart-interval JPEG decode vs cropped decode (`beach` vs `beach-48`):** Full-frame `beach` (60.2 MP, which carries JPEG restart markers) decodes in **26.3 ms** (`stages` below), whereas `elcito` (42.2 MP, sequential scan without restart markers) takes **225.9 ms** and cropped `beach-48` takes **134.6 ms** (confirming `beach-48` does not claim partial decoding).
4. **Historical cross-reference:** Earlier Ferrisma-only high-MP stage measurements on `elcito` and `beach` are preserved in [`v1.0-baseline-2026-11-12.md`](v1.0-baseline-2026-11-12.md) and [`jpeg-large-input-stage-2026-12-04.md`](jpeg-large-input-stage-2026-12-04.md); this record adds the first quality-matched 3-tool Sharp + standalone `vips` + Butteraugli comparison across all five high-MP lanes (and resolves the 2026-11-12 EXIF LONG-orientation block on `mountain` and `deer`).

<details>
<summary>High-MP raw Hyperfine wall-clock samples (seconds, 5 runs after 1 warmup) and reference hashes</summary>

- `mountain` ref SHA-256: `e381d051b0bc85dfba0c7e96918167673adcafd27d16ad1f595c9844d4b3d5d4`
- `mountain ferrisma-all-444`: `[0.235603, 0.233406, 0.233811, 0.234491, 0.238009]`
- `mountain sharp-all-444`: `[0.947335, 0.956794, 0.976724, 1.07319, 1.010785]`
- `mountain vips-all-444`: `[1.787556, 1.781677, 1.770314, 1.740674, 1.74253]`
- `deer` ref SHA-256: `5ebb3777ec5ddbb14cfc635e84f48629291ad603627f6ab39c7c9d68ac2f79e1`
- `deer ferrisma-all-444`: `[0.210887, 0.213281, 0.206155, 0.208429, 0.209086]`
- `deer sharp-all-444`: `[1.103232, 1.292249, 0.997464, 0.919651, 0.901545]`
- `deer vips-all-444`: `[1.745767, 1.766081, 1.730163, 1.711324, 1.758816]`
- `elcito` ref SHA-256: `b339135968f2af8ca3637cbb64d8b9db805386aa99e316df5c44b39592c3bae4`
- `elcito ferrisma-all-444`: `[0.565013, 0.587807, 0.576369, 0.588273, 0.577185]`
- `elcito sharp-all-444`: `[1.625447, 1.679761, 1.541012, 1.540903, 1.558878]`
- `elcito vips-all-444`: `[2.489012, 2.656227, 2.506882, 2.4668, 2.5437]`
- `beach` ref SHA-256: `18ba1fbfc174a7e8a56a4885d67288e75d463a43b984cec28c72c0c399a85d76`
- `beach ferrisma-all-444`: `[0.20272, 0.183528, 0.184473, 0.187766, 0.183032]`
- `beach sharp-all-444`: `[1.241782, 1.270115, 1.259938, 1.272259, 1.258896]`
- `beach vips-all-444`: `[2.247491, 2.250111, 2.261237, 2.155652, 2.204747]`
- `beach-48` ref SHA-256: `28e606b5a4000a91060c9a864928a37eee1df6f0b97782bf29770e91ab5e40b1`
- `beach-48 ferrisma-all-444`: `[0.284282, 0.282179, 0.28349, 0.286688, 0.278636]`
- `beach-48 sharp-all-444`: `[1.242315, 1.221249, 1.205708, 1.209915, 1.225901]`
- `beach-48 vips-all-444`: `[2.203656, 2.157932, 2.135516, 2.16503, 2.135723]`

</details>

## 9. Per-Stage Breakdown (Default Corpus + High-MP Corpus)

Ferrisma `report: *_us` converted to ms (1 warmup + 10 runs on default corpus, 1 warmup + 5 runs on high-MP corpus):

| Image | Config | Runs | Load before/after | Open p50 / p95 (ms) | Decode p50 / p95 (ms) | Transform p50 / p95 (ms) | Encode p50 / p95 (ms) | Total p50 / p95 (ms) |
| --- | --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| `dog` | `ferrisma-all-444` | 10 | 18.54 / 19.53 | 0.3 / 0.3 | 39.2 / 49.4 | 8.4 / 8.9 | 173.8 / 187.1 | 226.6 / 239.9 |
| `dog` | `ferrisma-one-444` | 10 | 19.53 / 17.05 | 0.3 / 0.3 | 52.0 / 54.5 | 74.3 / 74.5 | 1342.2 / 1354.7 | 1470.7 / 1483.5 |
| `dog` | `ferrisma-all-420` | 10 | 17.05 / 17.05 | 0.3 / 0.3 | 37.2 / 39.0 | 8.1 / 8.7 | 154.7 / 161.3 | 202.3 / 210.1 |
| `flower` | `ferrisma-all-444` | 10 | 17.05 / 17.92 | 0.1 / 0.1 | 6.1 / 6.2 | 3.5 / 3.6 | 109.3 / 114.9 | 120.7 / 126.0 |
| `flower` | `ferrisma-one-444` | 10 | 17.92 / 17.21 | 0.1 / 0.1 | 7.9 / 8.0 | 25.7 / 26.0 | 689.0 / 693.8 | 723.9 / 728.8 |
| `flower` | `ferrisma-all-420` | 10 | 17.21 / 17.59 | 0.1 / 0.1 | 6.1 / 6.2 | 3.4 / 3.6 | 90.9 / 94.6 | 101.7 / 105.7 |
| `kodim03` | `ferrisma-all-444` | 10 | 17.59 / 17.59 | 0.1 / 0.1 | 1.3 / 1.4 | 2.1 / 2.2 | 40.0 / 40.3 | 44.3 / 44.8 |
| `kodim03` | `ferrisma-one-444` | 10 | 17.59 / 17.59 | 0.0 / 0.1 | 1.3 / 1.4 | 2.7 / 2.8 | 73.9 / 74.5 | 78.7 / 79.3 |
| `kodim03` | `ferrisma-all-420` | 10 | 17.59 / 17.59 | 0.1 / 0.1 | 1.3 / 1.4 | 2.0 / 2.3 | 38.6 / 38.9 | 43.0 / 43.4 |
| `kodim23` | `ferrisma-all-444` | 10 | 17.59 / 17.59 | 0.1 / 0.1 | 1.3 / 1.4 | 2.0 / 2.1 | 37.6 / 38.4 | 41.7 / 42.7 |
| `kodim23` | `ferrisma-one-444` | 10 | 17.59 / 17.59 | 0.0 / 0.1 | 1.3 / 1.3 | 2.7 / 2.8 | 75.0 / 76.5 | 79.8 / 81.3 |
| `kodim23` | `ferrisma-all-420` | 10 | 17.59 / 17.59 | 0.1 / 0.1 | 1.3 / 1.4 | 2.1 / 2.2 | 33.7 / 34.6 | 37.9 / 38.9 |
| `mountain` | `ferrisma-all-444` | 5 | 8.76 / 9.10 | 0.1 / 0.1 | 65.5 / 66.1 | 7.8 / 8.0 | 154.1 / 162.6 | 230.3 / 238.0 |
| `deer` | `ferrisma-all-444` | 5 | 18.78 / 18.00 | 0.1 / 0.1 | 63.0 / 63.0 | 8.2 / 8.3 | 118.9 / 119.3 | 192.1 / 192.7 |
| `elcito` | `ferrisma-all-444` | 5 | 15.88 / 15.88 | 0.1 / 0.2 | 225.9 / 228.6 | 10.3 / 11.1 | 320.3 / 326.3 | 559.5 / 562.1 |
| `beach` | `ferrisma-all-444` | 5 | 8.80 / 8.80 | 0.3 / 0.4 | 26.3 / 26.8 | 17.3 / 17.6 | 122.0 / 123.5 | 169.7 / 171.3 |
| `beach-48` | `ferrisma-all-444` | 5 | 8.05 / 8.05 | 0.3 / 0.3 | 134.6 / 137.9 | 9.6 / 9.9 | 111.3 / 112.3 | 258.5 / 262.1 |

## 10. Preset Sweep & Equal-Bytes Trade-Off (`flower` and `kodim23`, All 4 Tools)

All cores, 4:4:4, matched to Target A (`flower` `88.541`, `kodim23` `87.651`), 1 warmup + 5 `hyperfine` runs per preset (Ferrisma/`avifenc` speeds `4, 6, 8, 10`, 10-bit; Sharp/`vips` efforts `0, 2, 4, 6`, 8-bit):

| Image | Tool | Preset | `q` | SSIMULACRA2 | BA max / 3-norm | Bytes at Target | vs Ferrisma s6 | Load before/after | Wall p50 / p95 (s) | In-proc ms | Peak RSS MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- | ---: | ---: | ---: |
| `flower` | `ferrisma` | 4 | 79 | 88.509 | 1.3879 / 0.5824 | 250,267 | −9.0 % | 13.12 / 14.34 | 1.9083 / 1.9329 | 1805.0 | 147.4 |
| `flower` | `ferrisma` | 6 | 81 | 88.541 | 1.5432 / 0.6009 | 274,890 | 0.0 % | 14.34 / 14.34 | 0.1388 / 0.1525 | 126.8 | 119.0 |
| `flower` | `ferrisma` | 8 | 80 | 88.616 | 1.6101 / 0.5969 | 280,216 | +1.9 % | 14.34 / 13.91 | 0.0923 / 0.0927 | 82.0 | 103.3 |
| `flower` | `ferrisma` | 10 | 80 | 88.630 | 1.4968 / 0.5962 | 306,820 | +11.6 % | 13.91 / 13.91 | 0.0643 / 0.0644 | 51.8 | 101.2 |
| `flower` | `sharp` | 0 | 86 | 88.577 | 1.4342 / 0.5865 | 351,336 | +27.8 % | 13.91 / 13.91 | 0.1478 / 0.1495 | 64.1 | 211.3 |
| `flower` | `sharp` | 2 | 86 | 88.537 | 1.5082 / 0.5802 | 324,576 | +18.1 % | 13.52 / 13.52 | 0.1923 / 0.2000 | 113.4 | 209.1 |
| `flower` | `sharp` | 4 | 85 | 88.505 | 1.4217 / 0.5829 | 294,444 | +7.1 % | 13.52 / 14.82 | 0.5810 / 0.6029 | 524.3 | 239.9 |
| `flower` | `sharp` | 6 | 83 | 88.502 | 1.3846 / 0.5792 | 278,938 | +1.5 % | 14.82 / 16.27 | 1.6613 / 1.9617 | 1555.0 | 239.8 |
| `flower` | `vips` | 0 | 86 | 88.577 | 1.4342 / 0.5865 | 351,336 | +27.8 % | 16.27 / 16.81 | 0.9805 / 1.1832 | - | 131.5 |
| `flower` | `vips` | 2 | 86 | 88.537 | 1.5082 / 0.5802 | 324,576 | +18.1 % | 17.46 / 17.67 | 1.0358 / 1.2012 | - | 117.4 |
| `flower` | `vips` | 4 | 85 | 88.505 | 1.4217 / 0.5829 | 294,444 | +7.1 % | 17.13 / 17.16 | 1.4165 / 1.5181 | - | 130.3 |
| `flower` | `vips` | 6 | 83 | 88.502 | 1.3846 / 0.5792 | 278,938 | +1.5 % | 17.16 / 22.06 | 2.4364 / 2.6456 | - | 137.7 |
| `flower` | `avifenc` | 4 | 79 | 88.450 | 1.5107 / 0.5853 | 252,197 | −8.3 % | 22.06 / 19.80 | 2.0298 / 2.0890 | - | 140.7 |
| `flower` | `avifenc` | 6 | 81 | 88.492 | 1.4385 / 0.6040 | 276,390 | +0.5 % | 19.80 / 18.85 | 1.6696 / 2.4010 | - | 123.7 |
| `flower` | `avifenc` | 8 | 81 | 88.532 | 1.6979 / 0.5998 | 282,977 | +2.9 % | 18.85 / 16.72 | 1.4830 / 2.5683 | - | 123.8 |
| `flower` | `avifenc` | 10 | 80 | 88.589 | 1.5050 / 0.5989 | 308,319 | +12.2 % | 16.72 / 16.02 | 0.9722 / 1.0735 | - | 123.7 |
| `kodim23` | `ferrisma` | 4 | 79 | 87.734 | 1.4207 / 0.6212 | 25,310 | −9.3 % | 15.22 / 14.56 | 0.4187 / 0.4229 | 405.7 | 32.6 |
| `kodim23` | `ferrisma` | 6 | 80 | 87.651 | 1.4160 / 0.6284 | 27,900 | 0.0 % | 14.56 / 14.56 | 0.0524 / 0.0530 | 41.7 | 29.4 |
| `kodim23` | `ferrisma` | 8 | 80 | 87.652 | 1.5503 / 0.6258 | 29,147 | +4.5 % | 14.56 / 14.56 | 0.0324 / 0.0329 | 22.2 | 27.0 |
| `kodim23` | `ferrisma` | 10 | 81 | 87.565 | 1.4087 / 0.6273 | 30,802 | +10.4 % | 14.56 / 14.56 | 0.0236 / 0.0251 | 13.0 | 26.2 |
| `kodim23` | `sharp` | 0 | 86 | 87.191 | 1.3744 / 0.6378 | 37,630 | +34.9 % | 14.56 / 14.56 | 0.0849 / 0.0908 | 12.1 | 100.7 |
| `kodim23` | `sharp` | 2 | 86 | 87.521 | 1.4374 / 0.6339 | 34,923 | +25.2 % | 14.56 / 14.56 | 0.0965 / 0.0972 | 18.9 | 100.3 |
| `kodim23` | `sharp` | 4 | 84 | 87.713 | 1.4138 / 0.6331 | 30,553 | +9.5 % | 14.56 / 14.44 | 0.1668 / 0.1698 | 162.4 | 98.2 |
| `kodim23` | `sharp` | 6 | 83 | 87.628 | 1.4203 / 0.6326 | 28,903 | +3.6 % | 14.44 / 16.32 | 0.4041 / 0.4175 | 282.6 | 105.6 |
| `kodim23` | `vips` | 0 | 86 | 87.191 | 1.3744 / 0.6378 | 37,630 | +34.9 % | 16.32 / 17.58 | 0.8913 / 0.9198 | - | 41.1 |
| `kodim23` | `vips` | 2 | 86 | 87.521 | 1.4374 / 0.6339 | 34,923 | +25.2 % | 17.58 / 16.65 | 0.8882 / 0.8992 | - | 41.2 |
| `kodim23` | `vips` | 4 | 84 | 87.713 | 1.4138 / 0.6331 | 30,553 | +9.5 % | 16.65 / 15.25 | 0.9319 / 0.9549 | - | 44.6 |
| `kodim23` | `vips` | 6 | 83 | 87.628 | 1.4203 / 0.6326 | 28,903 | +3.6 % | 15.25 / 14.67 | 1.1294 / 1.1450 | - | 46.6 |
| `kodim23` | `avifenc` | 4 | 79 | 87.683 | 1.4312 / 0.6230 | 25,494 | −8.6 % | 14.67 / 14.06 | 0.4307 / 0.4364 | - | 29.3 |
| `kodim23` | `avifenc` | 6 | 81 | 87.443 | 1.3796 / 0.6323 | 28,551 | +2.3 % | 14.06 / 14.06 | 0.1691 / 0.1743 | - | 24.8 |
| `kodim23` | `avifenc` | 8 | 81 | 87.624 | 1.5095 / 0.6297 | 29,201 | +4.7 % | 14.06 / 14.06 | 0.1473 / 0.1487 | - | 22.7 |
| `kodim23` | `avifenc` | 10 | 82 | 87.846 | 1.5106 / 0.6178 | 31,487 | +12.9 % | 14.06 / 13.41 | 0.1383 / 0.1391 | - | 21.8 |

**Equal-bytes speed comparison (answering the open question from `M2-sharp-comparison.md`):**
- **On `flower` (1600×1067):** Ferrisma default (`speed 6`, 10-bit) delivers **274,890 B** in **0.1388 s** wall (**126.8 ms** in-process). Sharp's closest byte-size preset is **effort 6** (**278,938 B**, still +1.5% larger) at **1.6613 s** wall (**1555.0 ms** in-process) — making Ferrisma **12.0× faster by wall time** (**12.3× in-process**) at equal bytes! Even compared against Sharp's fastest **effort 0** (0.1478 s wall / 64.1 ms in-process, **351,336 B** = +27.8% larger), Ferrisma `speed 6` is faster AND 22% smaller; Ferrisma `speed 10` (0.0643 s / 51.8 ms, 306,820 B) is faster AND 13% smaller.
- **On `kodim23` (512×341):** Ferrisma default (`speed 6`, **27,900 B**) takes **0.0524 s** wall (**41.7 ms** in-process) vs Sharp **effort 6** (**28,903 B**, +3.6% larger) at **0.4041 s** wall (**282.6 ms** in-process) — Ferrisma is **7.7× faster wall** (**6.8× in-process**) at smaller file size. Against Sharp **effort 0** (0.0849 s wall / 12.1 ms in-process, 37,630 B = +34.9% larger), Ferrisma `speed 10` (0.0236 s wall / 13.0 ms in-process, 30,802 B) is faster AND 18% smaller.

## 11. Small-Image / Batch Throughput (100 Crops, 640×427 → 320×213, Ferrisma vs Sharp)

100 deterministic `640×427` JPEG (`q90`, 4:2:0) crops (`50 dog`, `40 flower`, `5 kodim03`, `5 kodim23`), transcoded in-memory to `320×213` AVIF 4:4:4 at matched mean SSIMULACRA2 (**88.678**, min 87.318). Sharp 0.35.6 bracketed at `q83` (`88.374`, `1,445,272 B`) and `q84` (`88.788`, `1,521,216 B`; interpolated at target: **1,501,060 B**, +7.7% vs Ferrisma's **1,393,545 B**); timed runs used `q84`.

| Configuration | Quality (100 images) | Total Bytes | Throughput (3 runs) | Median img/s | Load before→after | Peak RSS MiB (separate run) |
| --- | --- | ---: | --- | ---: | --- | ---: |
| Ferrisma `Engine` (20 workers × 1 thread) | Mean S2 **88.678** (min 87.318); BA max **1.2797** (p95 1.4570, 3-norm 0.5932) | 1,393,545 | 390.8, 388.6, 391.5 | **390.8** | 13.38→11.94, 11.94→11.46, 11.46→10.70 | 247.6, 236.7, 270.4 |
| Ferrisma sequential (in-process) | same outputs | 1,393,545 | 27.8, 27.1, 27.3 | **27.3** | same process | same process |
| Sharp 0.35.6 defaults (4 in flight × 16 threads) | Mean S2 **88.739**; BA max **1.2252** (3-norm 0.5600) | 1,535,398 | 44.9, 44.8, 45.5 | **44.9** | 10.70→11.20, 11.20→11.67, 11.67→14.01 | 271.0, 258.2, 293.7 |
| Sharp 0.35.6 (20 in flight × 1 thread) | Mean S2 **88.788**; BA max **1.2204** (3-norm 0.5566) | 1,521,216 | 52.3, 52.5, 54.0 | **52.5** | 14.01→14.73, 14.73→14.73, 14.73→16.44 | 366.6, 384.1, 362.5 |
| Sharp 0.35.6 (10 in flight × 2 threads) | matched `q84` | 1,526,285 | 50.3, 52.0, 57.1 | **52.0** | 16.44→17.04, 17.04→19.04, 19.04→19.04 | 274.0, 288.5, 281.4 |
| Sharp 0.35.6 sequential (1 × 1) | Mean S2 **88.788**; BA max **1.2204** (3-norm 0.5566) | 1,521,216 | 3.9, 3.9, 3.7 | **3.9** | 19.04→10.57, 10.57→7.19, 7.19→12.73 | 91.8, 95.6, 112.2 |

**Batch takeaway:** At matched mean quality (~88.7 SSIMULACRA2), Ferrisma's `Engine::transcode_batch` delivers **390.8 images/s** — **7.4×** Sharp 0.35.6's best concurrency setting (52.5 images/s at 20×1) and **8.7×** Sharp's defaults (44.9 images/s), with **7.7% smaller interpolated bytes** (`1,393,545` vs `1,501,060 B`) and **33% lower peak RSS** (`247.6` vs `366.6 MiB` median). Sequentially in one process Ferrisma runs **7.0×** faster (`27.3` vs `3.9 images/s`).

## 12. Retained Rejected, Excluded, and Control Cells

Tolerances were never widened (`±0.1` repeatability, `±0.5` SSIMULACRA2 from target). Every timed quality-matched cell across the default 4-tool matrix (**48 / 48**), the preset sweep (**32 / 32**), and the high-MP 3-tool matrix (**15 / 15**) passed cleanly (`rejected-cells.json: []`, `sweep-rejected.json: []`). Negative controls and out-of-scope fixtures are retained explicitly:

| Category | Cell(s) | Status | Reason |
| --- | --- | --- | --- |
| Non-sRGB ICC workaround | `flower-display-p3` & `flower-adobe-rgb` `sharp-ignore-icc-negative-control` & `ignore-icc-negative-control` | `rejected-workaround` | Ignoring non-sRGB ICC drives Butteraugli max up **5.0×–10.2×**; hard-refused by harness & all comparator scripts |
| Opaque-RGB scorer limit | `alpha-rotation` (`abc_color_irot_alpha_irot.avif`) | `rejected-by-scorer` | Translucent alpha rejected (`unexpected decoded layout (alpha or gray)`); correctness-only |
| Redundant derived crop | `beach-24` (`[1752,1168,6000,4000]` of `beach`) | `superseded-by-independent-originals` | Two independent 24.0 MP originals (`mountain`, `deer`) are measured instead; `beach-48` is retained as the explicit derived crop lane |

## 13. Issue #61 Acceptance Criteria Checklist

| Issue #61 Criterion | Status | Evidence in This Record |
| --- | --- | --- |
| Representative 12/24/48 MP real-input coverage (independent originals or reviewed amendment); distinct scene/input/crop identities | **Complete** | Independent originals at **12.2 MP** (`dog`), **24.0 MP** (`mountain`, `deer`), **42.2 MP** (`elcito`), and **60.2 MP** (`beach`) bracket 48 MP from both sides; `beach-48` is measured strictly as a derived crop lane (`independent_input_photo=false`, `proves_partial_decode=false`). Enforced by `corpus.cjs` & `corpus*.json` (Sections 3 & 8). |
| Quality-matched Sharp & standalone libvips CLI comparisons with verified geometry, orientation, color intent, depth/chroma, and semantics before timing | **Complete** | Full 4-tool (`ferrisma`, `sharp 0.35.6`, `vips 8.19.0`, `avifenc 1.4.2`) default corpus (48/48 lanes) + 3-tool high-MP corpus (15/15 lanes) verified by `heif-info` & `ffprobe` (Sections 1, 4, 6, 7, 8). |
| Butteraugli as second quality opinion alongside SSIMULACRA2; non-sRGB ICC behavior (refusing Sharp ignore-profile workaround) | **Complete** | Bit-exact `ferrisma-libjxl` Butteraugli (`max` + `3-norm`) computed on every cell; Display P3 & Adobe RGB tested across all 4 tools, proving `ignoreIcc` increases Butteraugli max 5.0×–8.7× and verifying hard refusals (Sections 2 & 5). |
| Complete missing `stages`, `sweep`/equal-bytes, and small-image `batch` coverage; retain rejected/incomplete cells without widening tolerances | **Complete** | All 12 default + 5 high-MP `stages` rows, all 32 4-tool `sweep`/equal-bytes rows, and 100-image Ferrisma vs Sharp `batch` rows measured; `COMPARE_RETAIN_REJECTED=1` retained with zero widened tolerances (Sections 9, 10, 11, 12). |
| Record hardware, OS, toolchain, sources/binaries, threads, exact commands, warmups/reps, p50/p95, raw samples, per-stage costs, peak RSS, output sizes/hashes, quality scores | **Complete** | Recorded verbatim from `time-provenance.json`, `time.csv`, `stages.tsv`, `sweep.csv`, `batch.json`, and `icc-check.json` (Sections 1 & 4–11). |
| Bind every result to retained artifacts and reviewed source revision; separate observations by host/workload and state scorer opacity/alpha/ICC limits | **Complete** | Bound to commit `bae85141` + script SHA-256 digests, loaded-host Apple M1 Ultra caveat stated per table, scorer limits documented in Section 2. Idle-host and multi-OS tracking remains in [#62](https://github.com/sebastian-software/ferrisma/issues/62). |
