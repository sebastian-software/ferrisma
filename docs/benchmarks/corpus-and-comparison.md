# Corpus and reproducible comparison inputs

This inventory extends the historical [M2 comparison](M2-sharp-comparison.md);
it does not replace or update its measurements. The complete 4-tool
(`ferrisma`, `sharp 0.35.6`, standalone `vips 8.19.0`, upstream `avifenc 1.4.2`)
quality-matched comparison record with **Butteraugli** as the second quality
opinion, non-sRGB ICC verification (Display P3 & Adobe RGB), high-MP real-photo
lanes (24.0 / 42.2 / 60.2 MP originals + 48 MP derived crop), completed
per-stage and preset-sweep/equal-bytes tables, and 100-image batch throughput
is in [quality-corpus-comparison-2026-12-09.md](quality-corpus-comparison-2026-12-09.md).
The indicative, loaded-host
[v1.0 baseline of 2026-11-12](v1.0-baseline-2026-11-12.md) uses this corpus
for interleaved encoder, decoder and Sharp timings. The question for a new run is
how current Ferrisma, Sharp, standalone libvips (`scripts/bench/vips-avif.sh`),
and upstream `avifenc` (`scripts/bench/avifenc-ref.sh`) compare on a specified
output geometry, color intent, and matched visual quality. Results are limited
to the measured files, implementations, presets, and host.
Per-codec timings of each workspace port against the original it translates
(scalar, SIMD and all threads, decision D2) are in the
[three-column record of 2026-11-17](v1.0-three-column-2026-11-17.md) (and
the earlier one of [2026-11-13](v1.0-three-column-2026-11-13.md)); they use
two of these photographs.

## Inventory

[`corpus.json`](../../scripts/bench/corpus.json) pins two existing photographs
and a correctness-only alpha/rotation AVIF. The dog is a 12.2 MP photograph
with EXIF orientation 6 and an sRGB ICC profile; the flower is 3.4 MP. The
alpha fixture is not a throughput photograph. Verify the committed files with:

```sh
node scripts/bench/corpus.cjs scripts/bench/corpus.json .
```

The script verifies SHA-256 and required inventory fields. Dimensions, color,
orientation, attribution, and licensing are recorded descriptions; a matching
hash does not independently prove those descriptions. Upstream attribution and
licenses are linked in the inventory and the respective test-data READMEs.

Three independent photographs are listed in
[`corpus-photos.json`](../../scripts/bench/corpus-photos.json):

- **Grandiose Landscape of Mountain He-Huan**, 6000×4000, by Weifukuo,
  [Wikimedia Commons](https://commons.wikimedia.org/wiki/File:Grandiose_Landscape_of_Mountain_He-Huan(WDPA_9287)_by_WEI-FU-KUO_04.jpg),
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
- **Deer with their friend myna bird at Koneswaram temple, Trincomalee**,
  6000×4000, by J.Hamsalojan,
  [Wikimedia Commons](https://commons.wikimedia.org/wiki/File:Deer_with_their_friend_myna_bird_at_Koneswaram_temple,_Trincomalee.jpg),
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). The
  downloaded file's SHA-1 matches Commons' `5d0937d720e7f2aab6730b840a21f71458ae33f9`.
- **Veduta Elcito**, 7952×5304 (42.2 MP), by U9POI57 at Italian Wikipedia,
  [Wikimedia Commons](https://commons.wikimedia.org/wiki/File:Veduta_Elcito.jpg),
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).

All three original JPEGs have orientation 1, EXIF ColorSpace sRGB, and no
embedded APP2 `ICC_PROFILE` marker (verified by byte inspection on the pinned
SHA-256 files; earlier prose erroneously listed an sRGB ICC profile for
`mountain` and `deer`). All three lanes therefore use `--assume-srgb` for their
emitted samples.
Their pinned SHA-256 hashes are verified before preparation and again from the
working copy. The retained reference images are decoded and resized to 1600×1067;
the benchmark AVIF outputs are resized and re-encoded derivatives of the
corresponding originals. Those derivatives remain subject to the respective
CC BY-SA 4.0 terms. When sharing them, retain each creator, source and license
link above, identify these modifications, and satisfy the applicable
share-alike terms. The benchmark artifact includes this guide and the manifest
with each creator, source and license URL. The native-host workflow fetches all three; to reproduce
locally, download the three original files to `ferrisma-mountain.jpg`,
`ferrisma-deer.jpg`, and `ferrisma-elcito.jpg`, then run `node scripts/bench/corpus.cjs
scripts/bench/corpus-photos.json /path/to/photos`. The original files are not
checked in. These are separate sources and scenes.

A separately downloaded, real 60.2 MP photo extends the available size range:

- **Beach volleyball sunset**, 9504×6336 pixels, by Joseph Gage,
  [Wikimedia Commons](https://commons.wikimedia.org/wiki/File:Beach_volleyball_sunset_(53458847235).jpg),
  [original Flickr page](https://www.flickr.com/photos/181920661@N03/53458847235/),
  [CC BY-SA 2.0](https://creativecommons.org/licenses/by-sa/2.0/). The original
  JPEG is 13,658,158 bytes with a 3,144-byte sRGB IEC61966-2.1 ICC profile.
  ImageMagick reported undefined EXIF orientation. Preserve the attribution and
  applicable share-alike terms when distributing derivatives.
- Its pinned SHA-256 and source are in
  [`corpus-large.json`](../../scripts/bench/corpus-large.json). The fetched
  bytes also matched Commons' published SHA-1
  `6ca410d95eeca4dfe2110d9680cfd0db2e45eb7e` on 2026-11-11. Fetch to a
  user-selected cache directory with at least 14 MB free, then verify:

```sh
mkdir -p /tmp/ferrisma-corpus
curl --fail --location --max-filesize 14000000 \
  'https://upload.wikimedia.org/wikipedia/commons/e/e9/Beach_volleyball_sunset_%2853458847235%29.jpg' \
  -o /tmp/ferrisma-corpus/ferrisma-beach-volleyball-53458847235.jpg
node scripts/bench/corpus.cjs scripts/bench/corpus-large.json /tmp/ferrisma-corpus
```

A partial transfer fails the hash check. Resume it with `curl --continue-at -`
using the same URL and output path, then verify again. Never use a failed hash
as a benchmark input. The JPEG is not checked in; select one of the optional large-image lanes below.

The inventory does **not** contain an independent 48 MP photograph; its
independent originals bracket 48 MP at 42.2 MP (`elcito`) and 60.2 MP (`beach`).
All three corpus manifests (`corpus.json`, `corpus-photos.json`,
`corpus-large.json`) separate `scene_id`, `input_id`, and `crop_id`, and
`scripts/bench/corpus.cjs` rejects any derived crop lane that claims
`independent_input_photo: true` or `proves_partial_decode: true`.
The optional `beach-24` and `beach-48` lanes select native-pixel regions of the
same original: respectively `(1752, 1168, 6000, 4000)` and
`(752, 168, 8000, 6000)` as upright `(x, y, width, height)`. Both pipelines
crop before resizing, with no upscaling or derivative JPEG. These are regions
of one scene, not independent photographs. Both receive the full 60.2 MP JPEG,
so do not describe the measurement as a 24 or 48 MP input decode or assume
partial decoding. The `beach` lane uses the whole original. The 48 MP crop
resizes to 1600×1200; the other two resize to 1600×1067.

## Comparison and retained evidence

The existing `compare-sharp.py` remains the comparison harness; its default
is the four fixed historical image cases, with selectable comparators via
`COMPARE_TOOLS` (`ferrisma`, `sharp`, `vips`, `avifenc`; default `ferrisma,sharp`).
`prepare` verifies the pinned dog and flower bytes, builds the CLI and
`quality-match` scorer, and prepares the references (falling back to
`magick` + `quality-match` when Sharp is not selected). `match` measures output
sizes, **SSIMULACRA2**, and **Butteraugli** (max-norm `L_inf` and 3-norm `L3`
via `ferrisma-libjxl`'s bit-exact Butteraugli port, `intensity_target = 80.0`
nits) against an independent linear-light Lanczos3 reference; it records the
hashes of inputs, references, binaries, scripts, scorer limits, scene/input/crop
metadata, and tool availability in `match-provenance.json`. `time` refuses an
incomplete, changed, or non-bracketing match (or retains rejected/unbracketed/
unavailable cells in `rejected-cells.json` when `COMPARE_RETAIN_REJECTED=1`,
without ever widening the `0.1` repeatability or `0.5` SSIMULACRA2 tolerances).
`icc-check` tests non-sRGB ICC inputs (Display P3 and Adobe RGB) and verifies
that ignoring a non-sRGB profile is refused by the harness and comparator scripts.
A completed `time-provenance.json` binds the CSV hash and expected and actual
lane counts; an interrupted or failed run remains marked incomplete. Ferrisma
encodes AVIF with its workspace libavif/AOM writer at speed 6 by default; the
preset sweep measures speeds 4, 6, 8, and 10 separately.

Run the setup and phases from the checkout with a compatible Sharp installation
and the other prerequisites in the [historical method](M2-sharp-comparison.md):

```sh
export BENCH_SHARP_NODE_MODULES=/path/to/node_modules
python3 -I scripts/bench/compare-sharp.py prepare /tmp/ferrisma-compare
python3 -I scripts/bench/compare-sharp.py match /tmp/ferrisma-compare
COMPARE_RUNS=20 python3 -I scripts/bench/compare-sharp.py time /tmp/ferrisma-compare
```

For a focused run, set `COMPARE_IMAGE_SET=dog`, `flower`, `kodim03`, or
`kodim23`. For the independent photographs use `mountain`, `deer`, or `elcito` with
`COMPARE_LARGE_CORPUS` set to the verified photo directory; for the external
beach photo use `beach`, `beach-24`, or `beach-48` and set
`COMPARE_LARGE_CORPUS=/tmp/ferrisma-corpus`. Set the same image set on **each**
phase. These selections support only `prepare`, `match`, and `time`; they fail
for the batch, ceiling, and sweep modes. To limit the configuration matrix to
the all-core 4:4:4 pair and target A, set `COMPARE_CONFIGS=all-444` and
`COMPARE_TARGETS=A` on both `match` and `time`. Use a distinct output directory
for each selection. The large lanes request a 2 GiB Ferrisma memory budget and
the independent reference construction can require substantially more process
memory; they are measured across `ferrisma`, `sharp 0.35.6`, and `vips 8.19.0`
in [quality-corpus-comparison-2026-12-09.md](quality-corpus-comparison-2026-12-09.md#8-high-mp-real-photo-corpus-240--422--602-mp-originals--48-mp-crop-lane).
Both comparators receive the same crop and
output geometry. `beach` carries an embedded sRGB ICC profile (where Sharp's
historical `ignoreIcc` workaround applies only to this verified sRGB profile,
not arbitrary ICC); `mountain`, `deer`, and `elcito` have no embedded ICC
profile and use the explicit sRGB assumption.
The independent reference decodes and crops before its own linear-light resize.

Run timing only on a quiet machine, record power and background-load conditions,
and repeat with an alternate lane order before interpreting small differences.
This harness currently uses a fixed order, one warmup, and the specified number
of process samples. `time.csv` reports median (p50), nearest-rank p95, raw wall-clock samples,
input, reference and final output SHA-256, output bytes, shared target, actual
SSIMULACRA2 and their difference, Butteraugli max and 3-norm distances, exact
argument array, and process peak RSS from a separate invocation. At 20 samples
p95 is the 19th sorted value; such a small sample does not characterize tail
behavior. Retain the raw Hyperfine JSON, matching TSV and provenance JSON,
output files, references, tool versions, machine details, and the exact commands
alongside any report. Process wall time includes startup and I/O; peak RSS is
not an allocation count and its sampling run is not one of the timed samples.

The `time` mode requires matching evidence produced by this version of the
harness. Missing Hyperfine, the scorer, or a selected comparator fails the
relevant mode (or records unavailable third-party comparators explicitly in
`rejected-cells.json` when `COMPARE_RETAIN_REJECTED=1`). A successful mode does
not prove fairness: check output geometry, ICC conversion, orientation, alpha,
bit depth, subsampling, quality ceilings, and preset differences before
comparing (`output-semantics.json` captures `heif-info` and `ffprobe` checks).
The current scorer supports opaque sRGB RGB only, not alpha compositing or
arbitrary ICC transforms. The historical Sharp `ignoreIcc` workaround applies
only to verified sRGB profiles and is refused by the harness and comparator
scripts on non-sRGB ICC inputs (use `icc=convert-two-step` in `sharp-avif.cjs`
or `icc=convert` in `vips-avif.sh` / `avifenc-ref.sh`). The alpha fixture is
inventoried as correctness-only and is rejected by the RGB scorer. The
historical 8-bit Sharp versus 10-bit Ferrisma AVIF distinction and the
independent scorer's decoder bias remain material. Standalone libvips CLI
support lives in `scripts/bench/vips-avif.sh` (`COMPARE_TOOLS=ferrisma,vips`),
and an upstream C `avifenc` reference lane lives in
`scripts/bench/avifenc-ref.sh` (`COMPARE_TOOLS=ferrisma,avifenc`).
