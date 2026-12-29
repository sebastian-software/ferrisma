# Quality-Matched High-MP Real-Photo Comparison Record (2026-12-30)

**Status:** Refreshes Section 8 (high-MP real-photo 3-tool race) of the [2026-12-09 quality-matched comparison record](quality-corpus-comparison-2026-12-09.md) on **Ferrisma `0.5.0`** (post-`#764`–`#770` pure-Rust codecs, `main` commit `37516205`) against **Sharp `0.35.6`** (bundled `libvips 8.18.8`, `aom 3.15.3`, `heif 1.23.7`, `lcms 2.20`, 8-bit) and standalone **libvips CLI `vips-8.19.0`** (`scripts/bench/vips-avif.sh`, 8-bit) across the four independent external high-MP photographs (**24.0 MP** `mountain` and `deer`, **42.2 MP** `elcito`, **60.2 MP** `beach`) plus the explicitly labeled **48 MP derived crop** `beach-48` (`independent_input_photo: false`, `proves_partial_decode: false`). Both **SSIMULACRA2** and **Butteraugli** (`max` and `3-norm` via `ferrisma-libjxl`) are recorded on every candidate.

This record updates the homepage `RACE` comparison (`homepage/app/ferrisma.ts`). The 4-tool default corpus, non-sRGB ICC check, preset sweep, and 100-image batch records remain in [quality-corpus-comparison-2026-12-09.md](quality-corpus-comparison-2026-12-09.md), and the cross-platform 5-engine batch suite remains in [batch-sharp-2026-12-23.md](batch-sharp-2026-12-23.md).

> [!WARNING]
> **Loaded-host caveat.** Every timing measurement below was recorded while this Apple M1 Ultra was shared with concurrent background workloads (1-minute load averages **6.31–15.40**, stated verbatim per row alongside raw wall-clock sample arrays). All quality and byte-size results are deterministic and unaffected by host load; timing numbers are indicative for this loaded host and workload, not idle-host release claims.

## 1. Host, Toolchain, Binaries, and Method

- **Host:** Apple M1 Ultra (16 performance + 4 efficiency cores, 20 logical), 64 GiB RAM, macOS 27.3.1 (build `26C91`), Darwin arm64.
- **Source revision:** `main` at `37516205` (`refactor(webp): remove ferrisma-libwebp-abi and migrate tests to pure Rust (#768)`), following `#764`–`#770` and release `ferrisma 0.5.0`.
- **Toolchain & comparator versions:**
  - `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`
  - `hyperfine 2.0.0`
  - `node v24.24.0`
  - **`sharp 0.35.6`** (`BENCH_SHARP_NODE_MODULES=$HOME/.cache/ferrisma-bench-sharp/node_modules`): bundled `libvips 8.18.8`, `aom 3.15.3`, `heif 1.23.7`, `lcms 2.20`, `mozjpeg 0826579`, `highway 1.4.0`
  - **Standalone `vips`**: `vips-8.19.0` (`/opt/homebrew/bin/vips`)
  - **`heif-info`** and **`ffprobe`**: optional AVIF container/stream probe metadata recorded in `time-provenance.json` by `scripts/bench/compare-sharp.py` (`inspect_avif_semantics`)
- **Measured binary & script SHA-256 digests:**
  - `target/release/ferrisma` (`ferrisma 0.5.0`, `--features cli`): `9985f62963adcc8c046a4bda87ab2b0407eb8c0355a37a92a81be6f9c7963f71`
  - `scripts/bench/quality-match/target/release/ferrisma-quality-match`: `98c992d64c97aea2c0faa1b825e30ff49fe749ae12514813886cac2a6bd4321b`
  - `scripts/bench/compare-sharp.py`: `0546ffc174c548fa12f1b795bc809de8fe106b5f83868d290af2535304b82b7e`
  - `scripts/bench/sharp-avif.cjs`: `9986a69f86ed21b58f76e18d44190a128888ab979ccbc9de1696284d08cb9bf3`
  - `scripts/bench/vips-avif.sh`: `3058503035f3709b6b17fa1de8814f5ed039aaef724223f238bc0cf4758d1a7c`
- **Reference decoder:** `sharp-mozjpeg` (`sharp 0.35.6` auto-oriented sRGB PNG -> `ferrisma-quality-match ref` unquantized linear-light Lanczos3 `f32`), identical to the 2026-12-09 protocol.
- **Comparator semantics & material differences:**
  - **Ferrisma (`0.5.0`)**: workspace pure-Rust `ferrisma-libjpeg-turbo` decode, exact sRGB linear-light `f32` Lanczos3, `moxcms` ICC transform (`--use-rendered-icc` on `beach`/`beach-48`; `--assume-srgb` on untagged/EXIF-sRGB `mountain`, `deer`, `elcito`), 10-bit AVIF (`yuv444p10le`) via workspace pure-Rust `ferrisma-libavif`/`ferrisma-libaom` at speed 6, explicit CICP `1/13/6` full range, all metadata stripped.
  - **Sharp (`0.35.6`)**: `mozjpeg` decode, `.autoOrient()`, `.pipelineColourspace("scrgb")`, Lanczos3 resize (libvips default `gap=2.0`, inserting a 2× box pre-shrink at >=4× reduction on `elcito`, `beach`, `beach-48`), `.toColourspace("srgb")`, 8-bit AVIF (`yuv444p`) via `aom 3.15.3` at effort 4, metadata stripped. The three untagged inputs (`mountain`, `deer`, `elcito`) carry no embedded ICC profile, and both `beach` lanes (`srgb-icc`) explicitly pass `icc=ignore` to Sharp, so none of the five lanes runs an ICC import in libvips.
  - **Standalone `vips` (`vips-8.19.0`, `scripts/bench/vips-avif.sh`)**: multi-step `vips` CLI pipeline (`autorot` -> optional `extract_area` -> `colourspace scrgb` -> `resize --kernel lanczos3 --gap 0.0` -> `colourspace srgb` -> `heifsave --compression av1 --bitdepth 8 --effort 4 --keep none`) writing intermediate `.v` files in a temp directory. As with Sharp, the three untagged inputs have no embedded ICC and both `beach` lanes pass `icc=ignore`, so none of the five lanes performs a libvips `icc_import`.
- **Warmups, repetitions, and statistics:**
  - `time`: 1 warmup + 5 `hyperfine --shell=none` runs per cell (`all-444`, Target A = `ferrisma-q80`), reporting `p50` (median), nearest-rank `p95`, CPU/wall, in-process median (`ferrisma` `report: total_us` / `sharp-avif.cjs repeat=5`), separate-process peak RSS (`/usr/bin/time -l`), and raw wall-clock samples.
  - `stages`: 1 warmup + 5 runs per Ferrisma lane (`open`, `decode`, `transform`, `encode`, `total`).
  - Note on `mountain`: the initial `mountain` timing run coincided with a transient background load spike (`16.66–19.60`); `mountain` `time` and `stages` were re-timed together across all three tools once load settled (`6.31–7.75`), keeping the exact same `prepare` and `match` outputs.
- **Exact commands executed:**
  ```sh
  export BENCH_SHARP_NODE_MODULES="$HOME/.cache/ferrisma-bench-sharp/node_modules"
  for lane in mountain deer elcito beach beach-48; do
    LOUT="/tmp/ferrisma-large-runs-2026-12-30/$lane"
    for phase in prepare match time stages; do
      COMPARE_LARGE_CORPUS=/tmp/ferrisma-large-corpus COMPARE_IMAGE_SET="$lane" \
        COMPARE_TOOLS=ferrisma,sharp,vips COMPARE_CONFIGS=all-444 COMPARE_TARGETS=A \
        COMPARE_RETAIN_REJECTED=1 COMPARE_RUNS=5 COMPARE_MAX_LOAD=100 \
        python3 -I scripts/bench/compare-sharp.py "$phase" "$LOUT"
    done
  done
  ```

## 2. High-MP Real-Photo Corpus (24.0 / 42.2 / 60.2 MP Originals & 48 MP Crop Lane)

Quality-matched (`all-444`, Target A = `ferrisma-q80`, 1 warmup + 5 `hyperfine` runs) across the verified external Wikimedia originals (`mountain` 24.0 MP `e1c73ee8…a13b`, `deer` 24.0 MP `64b54177…5e43`, `elcito` 42.2 MP `1c40fab3…a49d`, `beach` 60.2 MP `f3194042…32fe`) plus the explicitly labeled `beach-48` derived crop lane (`independent_input_photo: false`, `proves_partial_decode: false`). All **15 / 15** cells passed SSIMULACRA2 quality-matching acceptance (`rejected: []`, repeatability within `±0.1`, target within `±0.5`, and exact output dimensions enforced by `ferrisma-quality-match`); `scripts/bench/compare-sharp.py` (`inspect_avif_semantics`) additionally records optional `heif-info`/`ffprobe` probe metadata without enforcing separate semantic assertions.

| Lane (MP, Identity) | Config | `q` | SSIMULACRA2 (`Δ`) | BA max / 3-norm | Bytes (`at target`) | Output SHA-256 | Load before/after | Wall p50 / p95 (s) | CPU/wall | In-proc ms | Peak RSS MiB |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- | ---: | ---: | ---: | ---: |
| `mountain` (24.0 MP, indep.) | `ferrisma-all-444` | 80 | 85.728 (+0.000) | 1.5113 / 0.5223 | 401,599 (401,592) | `6affc702…fc61` | 6.34 / 6.31 | 0.1999 / 0.2012 | 4.83 | 185.4 | 134.0 |
| `mountain` (24.0 MP, indep.) | `sharp-all-444` | 86 | 85.622 (−0.106) | 1.6549 / 0.5764 | 475,307 (482,472) | `8f976c72…45a1` | 6.31 / 7.30 | 0.9625 / 0.9665 | 6.87 | 841.7 | 444.0 |
| `mountain` (24.0 MP, indep.) | `vips-all-444` | 86 | 85.622 (−0.106) | 1.6549 / 0.5764 | 475,307 (482,472) | `8f976c72…45a1` | 7.30 / 7.75 | 1.7620 / 1.8841 | 4.17 | - | 476.2 |
| `deer` (24.0 MP, indep.) | `ferrisma-all-444` | 81 | 86.900 (+0.000) | 1.4132 / 0.6560 | 334,245 (334,247) | `0c8fa56f…13fa` | 15.40 / 14.96 | 0.1676 / 0.1722 | 5.56 | 156.1 | 134.0 |
| `deer` (24.0 MP, indep.) | `sharp-all-444` | 83 | 86.928 (+0.028) | 1.4711 / 0.6483 | 358,158 (356,982) | `c602230e…cc5b` | 14.96 / 15.09 | 0.9099 / 0.9451 | 7.28 | 791.3 | 442.2 |
| `deer` (24.0 MP, indep.) | `vips-all-444` | 83 | 86.928 (+0.028) | 1.4711 / 0.6483 | 358,158 (356,982) | `c602230e…cc5b` | 15.09 / 12.85 | 1.7033 / 1.7422 | 4.35 | - | 420.0 |
| `elcito` (42.2 MP, indep.) | `ferrisma-all-444` | 81 | 84.381 (+0.000) | 1.4019 / 0.5283 | 233,706 (233,715) | `b2e7e80b…2b4a` | 12.11 / 12.50 | 0.5090 / 0.5132 | 5.32 | 504.8 | 148.5 |
| `elcito` (42.2 MP, indep.) | `sharp-all-444` | 87 | 84.578 (+0.197) | 1.5756 / 0.5658 | 325,570 (317,012) | `60dc7869…c066` | 12.50 / 13.99 | 1.5171 / 1.5285 | 6.96 | 1438.6 | 635.8 |
| `elcito` (42.2 MP, indep.) | `vips-all-444` | 86 | 83.999 (−0.382) | 1.5299 / 0.5860 | 294,757 (311,621) | `cfa411c4…f611` | 13.99 / 14.33 | 2.7395 / 2.7758 | 4.25 | - | 764.7 |
| `beach` (60.2 MP, indep.) | `ferrisma-all-444` | 80 | 86.566 (+0.000) | 1.5267 / 0.5145 | 370,837 (370,833) | `da26102e…1da4` | 10.82 / 10.82 | 0.1548 / 0.1576 | 8.70 | 140.2 | 145.4 |
| `beach` (60.2 MP, indep.) | `sharp-all-444` | 85 | 86.423 (−0.143) | 1.5095 / 0.5010 | 401,479 (406,626) | `2e375a8e…f499` | 10.82 / 9.87 | 1.2238 / 1.2264 | 5.72 | 1096.8 | 754.0 |
| `beach` (60.2 MP, indep.) | `vips-all-444` | 84 | 86.697 (+0.131) | 1.4691 / 0.4971 | 405,052 (401,094) | `1b3c689a…f87a` | 9.87 / 8.94 | 2.1453 / 2.1693 | 3.84 | - | 1031.3 |
| `beach-48` (60.2→48 MP crop) | `ferrisma-all-444` | 81 | 86.240 (+0.000) | 1.6769 / 0.5165 | 411,303 (411,306) | `4fa279b7…8dfa` | 8.31 / 8.31 | 0.2433 / 0.2452 | 5.07 | 233.3 | 124.8 |
| `beach-48` (60.2→48 MP crop) | `sharp-all-444` | 85 | 85.938 (−0.302) | 1.9717 / 0.5080 | 443,341 (454,293) | `f1585f3a…1964` | 8.28 / 7.98 | 1.1682 / 1.2008 | 6.52 | 1084.1 | 612.5 |
| `beach-48` (60.2→48 MP crop) | `vips-all-444` | 84 | 86.381 (+0.141) | 1.6184 / 0.5007 | 448,769 (443,021) | `09c4ed0e…2ded` | 7.90 / 7.42 | 2.2986 / 2.3237 | 4.04 | - | 840.7 |

**Takeaways (Ferrisma 0.5.0 vs Sharp 0.35.6, libvips 8.19.0, and the 2026-12-09 Ferrisma 0.2.0 baseline):**

1. **Across the four independent 24–60 MP photographs, Ferrisma 0.5.0 finishes 3.0× to 7.9× sooner than Sharp 0.35.6 (2.9× to 7.8× in-process) and 5.4× to 13.9× sooner than standalone `vips` 8.19.0:**
   - `mountain` (24.0 MP): **4.81×** faster wall (**4.54×** in-process) than Sharp, **8.81×** faster than `vips`; **3.31×** lower peak RSS (`134.0` vs `444.0 MiB`); **16.8% smaller** at equal score.
   - `deer` (24.0 MP): **5.43×** faster wall (**5.07×** in-process) than Sharp, **10.16×** faster than `vips`; **3.30×** lower peak RSS (`134.0` vs `442.2 MiB`); **6.4% smaller** at equal score.
   - `elcito` (42.2 MP): **2.98×** faster wall (**2.85×** in-process) than Sharp, **5.38×** faster than `vips`; **4.28×** lower peak RSS (`148.5` vs `635.8 MiB`); **26.3% smaller** at equal score.
   - `beach` (60.2 MP): **7.91×** faster wall (**7.82×** in-process) than Sharp, **13.86×** faster than `vips`; **5.19×** lower peak RSS (`145.4` vs `754.0 MiB`); **8.8% smaller** at equal score.
   - `beach-48` (60.2→48 MP derived crop): **4.80×** faster wall (**4.65×** in-process) than Sharp, **9.45×** faster than `vips`; **4.91×** lower peak RSS (`124.8` vs `612.5 MiB`); **9.5% smaller** at equal score.
2. **Improvement over Ferrisma 0.2.0 (`2026-12-09`) on the same Apple M1 Ultra:** wall-clock medians dropped across every lane (`mountain` 234.5 → 199.9 ms, `deer` 209.1 → 167.6 ms, `elcito` 577.2 → 509.0 ms, `beach` 184.5 → 154.8 ms, `beach-48` 283.5 → 243.3 ms — **12–20% faster**), driven primarily by faster AV1 encoding and JPEG decoding in the post-`#626`/`#654`/`#764`–`#770` pure-Rust codec workspace.
3. **Output byte-identity check:** `mountain`, `deer`, and `elcito` (untagged sRGB) produced byte-identical Ferrisma AVIF outputs to `0.2.0` (`6affc702…fc61`, `0c8fa56f…13fa`, `b2e7e80b…2b4a`). `beach` and `beach-48` (embedded sRGB ICC through `moxcms`) reflect the updated `moxcms` version (`0.9.2`), shifting `beach` SSIMULACRA2 slightly upward (`86.514 → 86.566`, `370,878 → 370,837 B`).

<details>
<summary>High-MP raw Hyperfine wall-clock samples (seconds, 5 runs after 1 warmup) and reference hashes</summary>

- `mountain` ref SHA-256: `e381d051b0bc85dfba0c7e96918167673adcafd27d16ad1f595c9844d4b3d5d4`
- `mountain ferrisma-all-444`: `[0.200628, 0.19844, 0.199762, 0.201234, 0.199917]`
- `mountain sharp-all-444`: `[0.956982, 0.966534, 0.965643, 0.957766, 0.96253]`
- `mountain vips-all-444`: `[1.851277, 1.884091, 1.74392, 1.761992, 1.753788]`
- `deer` ref SHA-256: `5ebb3777ec5ddbb14cfc635e84f48629291ad603627f6ab39c7c9d68ac2f79e1`
- `deer ferrisma-all-444`: `[0.170331, 0.167601, 0.172163, 0.166159, 0.165073]`
- `deer sharp-all-444`: `[0.893528, 0.893025, 0.945062, 0.909912, 0.910516]`
- `deer vips-all-444`: `[1.679458, 1.742246, 1.703336, 1.689797, 1.729583]`
- `elcito` ref SHA-256: `b339135968f2af8ca3637cbb64d8b9db805386aa99e316df5c44b39592c3bae4`
- `elcito ferrisma-all-444`: `[0.50904, 0.513155, 0.509973, 0.507771, 0.508762]`
- `elcito sharp-all-444`: `[1.505174, 1.515625, 1.517125, 1.521505, 1.528504]`
- `elcito vips-all-444`: `[2.739489, 2.768538, 2.77584, 2.649859, 2.599102]`
- `beach` ref SHA-256: `18ba1fbfc174a7e8a56a4885d67288e75d463a43b984cec28c72c0c399a85d76`
- `beach ferrisma-all-444`: `[0.153938, 0.157616, 0.154797, 0.152171, 0.155929]`
- `beach sharp-all-444`: `[1.226426, 1.223822, 1.214376, 1.225647, 1.209896]`
- `beach vips-all-444`: `[2.145288, 2.15379, 2.144515, 2.133678, 2.169262]`
- `beach-48` ref SHA-256: `28e606b5a4000a91060c9a864928a37eee1df6f0b97782bf29770e91ab5e40b1`
- `beach-48 ferrisma-all-444`: `[0.242248, 0.245175, 0.242162, 0.24327, 0.244092]`
- `beach-48 sharp-all-444`: `[1.144999, 1.161706, 1.200799, 1.191929, 1.168166]`
- `beach-48 vips-all-444`: `[2.32159, 2.25864, 2.280501, 2.323675, 2.298583]`

</details>

## 3. Per-Stage Breakdown (High-MP Corpus)

Ferrisma `0.5.0` `report: *_us` converted to ms (1 warmup + 5 runs per lane):

| Image | Config | Runs | Load before/after | Open p50 / p95 (ms) | Decode p50 / p95 (ms) | Transform p50 / p95 (ms) | Encode p50 / p95 (ms) | Total p50 / p95 (ms) |
| --- | --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| `mountain` | `ferrisma-all-444` | 5 | 7.75 / 7.75 | 0.1 / 0.1 | 56.4 / 57.0 | 8.0 / 8.3 | 117.7 / 119.3 | 184.4 / 186.6 |
| `deer` | `ferrisma-all-444` | 5 | 12.85 / 12.85 | 0.1 / 0.1 | 54.9 / 55.5 | 7.6 / 7.8 | 93.4 / 94.7 | 158.5 / 159.4 |
| `elcito` | `ferrisma-all-444` | 5 | 14.33 / 13.82 | 0.1 / 0.2 | 198.5 / 201.8 | 11.1 / 11.7 | 311.0 / 320.8 | 520.9 / 535.5 |
| `beach` | `ferrisma-all-444` | 5 | 8.54 / 8.54 | 0.3 / 0.3 | 25.9 / 26.2 | 17.4 / 17.6 | 92.7 / 93.7 | 139.6 / 140.6 |
| `beach-48` | `ferrisma-all-444` | 5 | 7.42 / 7.42 | 0.3 / 0.3 | 136.3 / 141.2 | 9.7 / 10.1 | 85.9 / 93.8 | 238.9 / 241.4 |
