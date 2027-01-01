# Fuzzing and hostile-input policy

**Status:** Harness and four-job ASan campaign workflow exist (eight jobs until 2026-11-15). The first hosted campaign ([run 43117625746](https://github.com/sebastian-software/ferrisma/actions/runs/43117625746), 2026-11-11) found one JPEG XL panic and three macOS link failures; both are fixed. Bounded 10-minute local ASan runs of all three lanes on macOS ARM64 (2026-11-12) found no further failure; a 20-minute local ASan run of the JPEG XL output lane `transcode_jxl_out` (2026-11-15) found none either. The hosted smoke [run 43690971661](https://github.com/sebastian-software/ferrisma/actions/runs/43690971661) (2026-11-15) found a 1 GiB allocation request in jxl-oxide from an 11-byte JPEG XL codestream; it was bounded by the input cap the same day ([details](#hosted-smoke-run-43690971661-2026-11-15)), and on 2026-11-15 jxl-oxide left the engine's runtime altogether (owner decision, [ADR-0032](adr/0032-jpeg-xl-workspace-decoder-input.md)): every lane now reads JPEG XL through the workspace libjxl-rs reader, and the `transcode_own_jxl` lane, which differed only by that reader, is merged into `transcode` ([lanes since 2026-11-15](#lanes-since-2026-11-15)). The hosted ten-lane ASan campaign [run 43699233171](https://github.com/sebastian-software/ferrisma/actions/runs/43699233171) (2026-11-15) found no crash, timeout, out-of-memory or sanitizer report; its per-lane review with peak RSS is [written below](#hosted-campaign-run-43699233171-2026-11-15). The campaign on the merged lanes with the dav1d default decoder, [run 45288062218](#hosted-campaign-run-45288062218-dav1d-default-2026-11-24) (2026-11-24), found nothing either; see [results](#campaign-results). Since 2027-01-01 PNG input and the metadata sanitizers have their own lanes ([PNG lanes](#png-lanes), [metadata sanitizer lane](#metadata-sanitizer-lane), issue #857); they have run locally, and no hosted run has included them yet.

Ferrisma's public processing facade accepts untrusted JPEG, WebP, PNG, JPEG XL, and AVIF bytes. The core forbids unsafe Rust; optional decoder, assembler, SIMD and encoder dependencies do **not** inherit that guarantee. The workspace AVIF reader checks dimensions and reserves the emitted RGB frame before pixel decoding, but libavif/AOM still allocate opaque parser and codec buffers outside the engine budget.

## Reproducible fuzz target

Install the pinned `cargo-fuzz` and run the target with the repository's pinned native nightly toolchain:

```sh
cargo install cargo-fuzz --version 0.13.2 --locked
cargo fuzz run transcode -- -max_len=524288 -timeout=10 -rss_limit_mb=1024
```

The target accepts two framing modes so existing 1-byte seeds remain compatible
while extended inputs reach multi-threaded paths and every opt-in reader or
pipeline feature (issue #499):

- **Legacy 1-byte framing** (`bytes[0] != 0xFF`, or short inputs): one control
  byte `c0` followed by unchanged encoded image bytes. Bits 0–1 choose JPEG (0),
  JPEG XL (1, the workspace libjxl-rs reader), AVIF (2), or WebP (3); bit 2
  selects WebP instead of AVIF output; bits 3–4 select the profile policy (0
  uses rendered ICC for JPEG XL and assumes sRGB only when metadata is absent
  for the other formats, 1 is strict, 2 assumes sRGB when metadata is absent, 3
  requests rendered-ICC); bit 5 selects `f64` reference rather than `f32`; bits
  6–7 select a small output, 8192×1, 1×8192, or 64×64. Legacy `f32` runs use 2
  transform threads (rather than pinning `Threads::ONE`) and also run
  `pipeline::inspect` on JPEG and WebP inputs.
- **Extended 4-byte framing** (`[0xFF, c0, c1, c2]` followed by unchanged
  encoded image bytes): `c0` keeps the same 8 bits as legacy framing (with bit 5
  selecting 4:4:4 vs. 4:2:0 output chroma under native YUV); `c1` selects
  `transform_threads` (`1..=4`, exercising parallel JPEG strips, concurrent JXL
  region callbacks, parallel row transforms, and orientation gather),
  `encoder_threads` (`1..=2`), `AvifDecoder::Libaom` on AVIF inputs,
  `HdrPolicy` (`Refuse`, `ToneMapToSdr` with BT.2408 or Reinhard, `Preserve`),
  and `NativeYuvPolicy` (`Disabled`, `GammaDomainOrFallback`,
  `GammaDomainStrict`); `c2` selects `DecodeScaling::JpegHalf`, upright crops
  (none, even-origin `(0, 0, 4, 4)` and `(2, 2, 16, 16)`, odd-origin
  `(1, 1, 15, 13)`, plus 1:1 crop-passthrough output), managed-memory budget
  classes (2, 8, 16, or 32 MiB), and entry mode (`transcode`, `inspect` +
  `transcode`, or `Engine::run` recipes with `Focus::Metadata`).

Every execution checks its result rather than discarding errors: any
`ProcessingErrorKind::Internal` (defect or caught panic) fails the target, and
every `Ok` result checks format, non-zero requested dimensions, non-empty
encoded bytes within `max_output_bytes`, `decoder_requests >= 1`, and
`inspect` pixel limits. Existing JPEG and JPEG XL CI seeds keep their one-byte
0 and 1 prefixes and reach the transform with the policies their fixtures
require. The chosen policy remains explicit; unsupported color still fails
rather than being silently reinterpreted.

The driver sets limits of 512 KiB compressed input, 1 million input pixels,
512 KiB retained output, and 2 MiB engine-managed memory in legacy mode (or
2–32 MiB by budget class in extended mode). The extreme aspect-ratio lanes
exercise planning admission; a resource error is an expected result. These
limits do not cap codec scratch, thread/runtime overhead, or total RSS. Run
fuzzing in a sandbox with process-level limits and sanitizer support; preserve
and minimize crashes in `fuzz/artifacts/` or the upstream codec test corpus.

The shared driver has deterministic unit and seed tests using real JPEG, JPEG
XL, AVIF and WebP fixtures, including Libaom, native YUV crop passthrough and
planar resize, HDR tone-map and preserve, `JpegHalf`, multi-threaded multi-group
JXL crops, `pipeline::inspect`, `Engine::run` recipes, and the hostile #485 and
#488 regressions:

```sh
cargo test --manifest-path fuzz/Cargo.toml --lib
```

The hosted smoke seeds all eight tested input/output pairs. This workflow
configuration is not a completed campaign result; retain the exact run and
revision when reporting hosted coverage.

The default CI also runs **deterministic malformed-header smoke tests** for truncated JPEG/JXL/AVIF files and invalid API options, so regressions surface without an expensive nightly fuzz dependency.

## JPEG XL output lane

`transcode_jxl_out` (issues #27, #65) writes JPEG XL through the workspace
libjxl-rs encoder ([ADR-0039](adr/0039-jpeg-xl-output-through-the-workspace-encoder.md)):
lossy `VarDCT` through `ferrisma-jxl-encoder` and lossless effort 2 through
the port's fixed-profile entry point, both behind `jpeg-xl-write` in `cli`.
It uses the default features, so JPEG XL input goes through the workspace
libjxl-rs reader.

```sh
cargo fuzz run --sanitizer address transcode_jxl_out -- \
  -seed=1 -max_len=524289 -timeout=10 -rss_limit_mb=2048
```

One control byte (`bytes[0] != 0xFF`), or three extended control bytes
(`[0xFF, c0, c1]`, issue #499), then unchanged image bytes (`run_jxl_out_case`
in `fuzz/src/lib.rs`):

| Bits (`c0`) | Selects |
|---|---|
| 0–1 | input JPEG (0), JPEG XL (1), AVIF (2), WebP (3) |
| 2 | lossy `VarDCT` (0) or lossless effort 2 (1) |
| 3–4 | profile policy, as in `transcode` |
| 5–7 | geometry: 0 small (1–16 per axis, from the input length), 1 8192×1, 2 1×8192, 3 64×64, 4 inside 64×64 without enlargement (a small input keeps its size and its alpha edges), 5 inside 320×320 without enlargement (crosses the 256-pixel group), 6 and 7 64×64 at the lossy distance bounds 0.05 and 2.999 (lossless ignores the distance) |

In extended framing (`[0xFF, c0, c1]`), `c1` selects `transform_threads`
(`1..=4`, bits 0–1), `encoder_threads` (`1..=2`, bit 2), `AvifDecoder::Libaom`
on AVIF input (bit 3), `HdrPolicy` (`Refuse`, `ToneMapToSdr`, `Preserve`, bits
4–5), `DecodeScaling::JpegHalf` (bit 6), and an upright `(2, 2, 16, 16)` crop
(bit 7). Legacy 1-byte inputs use 2 transform threads and 1 encoder thread.
Limits: 512 KiB compressed input, 1 million input pixels, 512 KiB retained
output, and **32 MiB** engine-managed memory. The lossless sink reserves its
measured peak, about 76 bytes per opaque pixel and 101 with alpha (#223); 32
MiB admits 320×320 with alpha (about 10 MiB) and the resample plan of the
8192×1 and 1×8192 classes (about 18 MB for a small input; 16 MiB rejected it),
so every class reaches the encoder. A request that does not fit is
`ResourceExhausted`. Expected public errors are accepted except
`ProcessingErrorKind::Internal`, which fails the target (`fuzz_jxl_out`). On
success the target checks the JPEG XL signature (`FF 0A` or the container box),
the output limit, the requested dimensions (exact, or within the bound for
classes 4 and 5), and decodes the output with `ferrisma-jxl-decoder`: same
width and height, three or four channels, a complete decode. Pixels are not
compared.

`seed_campaign.py` writes 72 seeds for `transcode_jxl_out` (and 59 for
`transcode`): the four base fixtures at 64×64 in both profiles, the small class
and the distance bounds, alpha (`jxl-lossless/rgba-37x19.jxl`,
`effects_rgb_alpha8.jxl`, `abc_color_irot_alpha_irot.avif`), 16-, 31- and
12-bit RGB (`modular-palette16.jxl`, `modular-rgb31.jxl`,
`weld_sato_12B_8B_q0.avif`), gray JPEG and gray JPEG XL (8-, 12- and 16-bit
with alpha, which now expand to RGB(A) under ADR-0043 and encode), 257×3 and
3×257 inputs to 8192×1, 1×8192 and the bounded classes, the two-group
`rgb-300x260.jxl`, all hostile regressions from earlier campaigns plus #485
(AVIF alpha/frame-size overrides) and #488 (`jxl-oversized-regular-frame`,
`jxl-oversized-reference-frame`, `jxl-zero-duration-layer-flood`,
`jxl-skinny-allocator-cap`), and extended multi-threaded / Libaom / HDR /
`JpegHalf` / crop seeds. The deterministic replay
(`campaign_seeds_report_reachability`) classifies every seed of every engine
lane and asserts no `ProcessingErrorKind::Internal`. Two unit tests (`jxl_output_lane_*`) run in
every smoke without the seed directory: all four inputs in both profiles, every
exact geometry class from JPEG, and alpha surviving the round trip at 37×19 in
both profiles.

### Local ASan run, 2026-11-15

| | `transcode_jxl_out` |
|---|---|
| Features | default (`cli`) |
| Seed files | 46 (41 retained after the initial pass, 523 KB) |
| `-max_total_time` (s) | 1,200 (wall clock 20 min 25 s including the no-op rebuild) |
| Executions | 34,517 (28/s on a host shared with other agents' builds) |
| Coverage at `INITED` | `cov: 56227 ft: 131600` |
| Final coverage (`DONE`) | `cov: 67155 ft: 187437` |
| Retained corpus | 1,893 files, 9,910 KB (993 lossy, 917 lossless selectors) |
| libFuzzer peak RSS (MB) | 671 |
| Slowest unit (s) | below 1 |
| Crashes, leaks, timeouts, OOM, sanitizer reports | none |

Settings: macOS 27.2.1 arm64 (Apple M1 Pro); `rustc 1.100.0-nightly
(5a2be9f5f 2026-09-06)` from `rust-toolchain.toml`; cargo-fuzz 0.13.2;
`--sanitizer address`, `RUSTFLAGS=--cfg libavif_rs_asan`; `-seed=1
-max_total_time=1200 -max_len=524289 -timeout=10 -rss_limit_mb=2048`. The
ASan build of the full `cli` feature set linked on macOS ARM64 (9 min 57 s,
cold); no smaller feature set was needed. libFuzzer's length control
reached 196,895 bytes, the largest seed. One corpus for both profiles; no
dictionary. Source: fuzz driver at commit `325dc378` on `v1/fuzz-jxl-out`
(engine at `bc566916`). SHA-256: `Cargo.lock` `a5196d3a…4b94`,
`fuzz/Cargo.lock` `5b1dbea1…beba`, seed manifest `080d5e39…a6d8`, retained
corpus manifest `132f1c5c…66cd`. The corpus and log stayed on the local
host. This is a bounded local run, not the sustained, coverage-reviewed
campaign; source coverage was not measured, and the hosted Linux and macOS
lanes have not run.

## Recipe XMP focus parser lane

`parse_xmp_focus` (issue #489) feeds raw XMP payloads (valid UTF-8 directly, or
lossily decoded UTF-8 with 3-byte `U+FFFD` replacements for arbitrary mutations)
into the recipe `Focus::Metadata` parser (`ferrisma::recipe::__fuzz_parse_xmp_focus`
via `run_xmp_focus_case` in `fuzz/src/lib.rs`). It exercises identity and
input-derived EXIF orientations and asserts normalized coordinate invariants on
every parsed focus region. Malformed, truncated, or oversized non-ASCII XMP must
never panic.

```sh
cargo fuzz run parse_xmp_focus -- -max_len=131072 -timeout=5 -rss_limit_mb=1024
```

`seed_campaign.py` writes six seeds under `parse_xmp_focus/`: IPTC relative and
pixel-element regions, an MWG `Face`-over-`BarCode` list, and three multi-byte
CJK regressions straddling the 2,048-, 4,096-, and 65,536-byte slice caps.
`xmp_focus_lane_parses_valid_and_survives_multibyte_caps` and
`campaign_seeds_report_reachability` replay them deterministically in
`cargo test --manifest-path fuzz/Cargo.toml --lib`, and
[m1-fuzz-smoke.yml](../.github/workflows/m1-fuzz-smoke.yml) runs 3,000 bounded
attempts.

## PNG lanes

Issue #857. PNG input has its own targets, so the selector bits of `transcode`
and `transcode_jxl_out` keep their meaning and every older seed and corpus file
still selects the same case.

```sh
cargo fuzz run png_decode -- -max_len=65536 -timeout=5 -rss_limit_mb=1024
cargo fuzz run transcode_png -- -max_len=65536 -timeout=10 -rss_limit_mb=1024
```

Both take one control byte, then PNG bytes. Every PNG chunk ends in a CRC-32 and
the pixel stream in an Adler-32, so a plain mutation rarely gets past the
checksums. The driver repairs them (`prepare_png` in `fuzz/src/png.rs`); the
decoder is not changed for fuzzing. Bits 0–1 select the framing in both lanes:

| Value | The driver passes on |
|---|---|
| 0 | the bytes as they are; the checksum refusals stay reachable |
| 1 | the same chunks with correct CRCs |
| 2 | as 1, and the `IDAT` payloads are raw filtered scanlines that it wraps into stored deflate blocks, so a mutation changes filter types and samples directly |
| 3 | as 2, and the `iCCP` and compressed `iTXt` payloads are wrapped the same way |

**`png_decode`** calls `ferrisma-png` directly: `parse_metadata` with caps of
512×512 pixels and 64 KiB of inflated ICC or XMP data, then
`decode_streaming_rows` or `decode_adam7_rows`. Bits 2–3 select all rows, the
first half, the middle third, or the last row. The target checks the caps, the row
order and lengths, and that the reader never reports a writer error. After a
complete decode it compares every requested sample with the independent `png`
crate. A file that only `png` refuses is not a finding. There is one correction:
for 1-, 2- and 4-bit gray the driver masks the `tRNS` value that `png` gets, because
`png` does not mask it to the sample depth as the standard requires.

**`transcode_png`** runs the engine with 16 MiB of managed memory:

| Bits | Selects |
|---|---|
| 2–3 | PNG (0), baseline JPEG (1), WebP (2), progressive 4:4:4 JPEG with alpha flattened onto white (3) |
| 4–5 | `DropAll` (0), `RightsOnly` (1), `KeepSafe` (2), `KeepSafe` with `HdrPolicy::Preserve` (3) |
| 6 | `AssumeSrgbIfMissing` (0) or `UseRenderedIcc` (1) |
| 7 | 64×64 (0), or inside 256×256 without enlargement (1) |

It fails on `ProcessingErrorKind::Internal`. A successful output must have the
requested format and size, and the engine must read it back and report the same
`preserved_metadata`. A PNG output must also match between `ferrisma-png` and
`png`.

`seed_campaign.py` writes 59 seeds for `png_decode` (eleven PNG files from
libavif's test data, every color type and bit depth with and without Adam7, every
known chunk, and `tRNS` values with unused bits set) and 32 for `transcode_png`.

## Metadata sanitizer lane

`sanitize_metadata` (issue #857) calls the EXIF, XMP and IPTC sanitizers of
[ADR-0052](adr/0052-selective-metadata-preservation.md) through the hidden hook
`ferrisma::pipeline::__fuzz_sanitize_metadata`, under both `RightsOnly` and
`KeepSafe`:

```sh
cargo fuzz run sanitize_metadata -- -max_len=131072 -timeout=5 -rss_limit_mb=1024
```

Bits 0–1 of the control byte say what follows: EXIF (0), XMP (1), IPTC (2), or all
three (3) behind two big-endian `u16` lengths for EXIF and XMP. A refusal must be
`MalformedInput`, `InputLimitExceeded`, `OutputLimitExceeded` or
`ResourceExhausted`. A successful result must stay within 64 KiB of EXIF and
256 KiB of XMP, and it must be a fixed point: the same policy accepts it again,
drops nothing, and returns the same bytes. Nothing may disappear silently either:
if the sanitizer reports no dropped field for an XMP packet without IPTC, the
output must hold the same character data, apart from white space. The driver has
its own small scanner for that (`character_data` in `fuzz/src/metadata.rs`). It
does not look at attributes. `seed_campaign.py` writes 18 seeds: the metadata of
the JPEG and PNG files that `tests/metadata_preservation.rs` reads, small samples
of each kind, and short versions of the costly shapes below.

### Findings and local ASan run, 2027-01-01

Two defects turned up while the lanes were written. Both came from reading the
code and were then reproduced with the targets; a 100-second `png_decode` run
without the `tRNS` seeds had not found the first one. Both are fixed with a
regression test:

- **Transparency lost.** `ferrisma-png` compared a gray or truecolor `tRNS` value
  below 16 bits with all 16 bits. ISO/IEC 15948 §11.3.2.1 says to mask the bits
  above the sample depth. A file with such bits set decoded with its transparent
  pixels opaque. The `tRNS` seeds above reproduce it; the test is
  `trns_ignores_bits_above_the_sample_depth` in
  `crates/ferrisma-png/tests/conformance.rs`.
- **Cost out of proportion to the input.** Three XMP and IPTC shapes within the
  input limits took quadratic time, and a long namespace URI was copied for every
  name that used it. The test is
  `hostile_xmp_and_iptc_within_the_limits_stay_cheap` in `src/metadata.rs`. ASan
  build, one input under both policies:

| Input | Before | After |
|---|---|---|
| 177 KB XMP, thousands of URIs with one prefix | stopped at 100 s | 0.23 s |
| 462 KB XMP, many declarations in scope of many elements | stopped at 100 s | 0.40 s |
| 260 KB IPTC, distinct creators | 35 s | 0.21 s |
| 150 KB XMP, one 100 KB URI on 5,000 attributes | 2.3 s, 1,101 MB peak RSS | 0.14 s, 121 MB |

With both fixes, each target ran for five minutes without a crash, timeout,
out-of-memory or sanitizer report:

| | `png_decode` | `transcode_png` | `sanitize_metadata` |
|---|---|---|---|
| Seed files | 59 | 32 | 17 |
| Executions | 282,663 (939/s) | 127,600 (423/s) | 325,919 (1,082/s) |
| Coverage at `INITED` | `cov: 3351 ft: 7184` | `cov: 26101 ft: 47324` | `cov: 1986 ft: 4670` |
| Final coverage (`DONE`) | `cov: 3835 ft: 11988` | `cov: 27843 ft: 73391` | `cov: 2860 ft: 11676` |
| libFuzzer peak RSS (MB) | 561 | 697 | 605 |
| Slowest unit (s) | below 1 | below 1 | below 1 |

Settings: macOS 27.3.1 arm64 (Apple M1 Ultra, shared with other builds); `rustc
1.100.0-nightly (5a2be9f5f 2026-09-06)` from `rust-toolchain.toml`; cargo-fuzz
0.13.2 with its default AddressSanitizer, `RUSTFLAGS=--cfg libavif_rs_asan`;
`-seed=1 -max_total_time=300 -max_len=524289 -timeout=10 -rss_limit_mb=2048`. The
corpora and logs stayed on the local host. This is a bounded local run, not a
sustained campaign, and source coverage was not reviewed.

## Sustained campaign workflow

[M1 Sustained Fuzz Campaign](../.github/workflows/m1-fuzz-campaign.yml) runs
in the weekly deep tier ([Deep validation](../.github/workflows/deep.yml) →
`nightly.yml` with `tier: deep`) and on `workflow_dispatch`: the multi-format
driver, the [JPEG XL output lane](#jpeg-xl-output-lane), the two
[PNG lanes](#png-lanes) and the [metadata sanitizer lane](#metadata-sanitizer-lane)
each run on native Linux x86-64 and macOS ARM64, plus the [JPEG port's `decode` lane](#jpeg-port-target)
and the [dav1d port's `dav1d` and `dav1d-mt` lanes](#dav1d-port-target) on the
same two runners (sixteen jobs; ten until 2027-01-01). Until 2026-11-15 there were also the `transcode_own_avif`
lane (workspace AVIF/AOM writer) and the opt-in `transcode_own_jxl` lane
(workspace JPEG XL decoder), merged into the multi-format driver when rav1e and
jxl-oxide left the runtime; run 43699233171 still had them (ten jobs). The
rav1e and jxl-oxide lanes no longer exist. Since 2026-11-22 (`7875d539`) the
AVIF reader in every lane is the dav1d port; libaom, the reader of the
2026-11-15 run, is selectable only. Dispatch the registered `M1 Decoder Fuzz Smoke` workflow with the
`campaign` input set to `true` to run it on a branch; the default remains the
quick smoke. Each job uses the pinned nightly and cargo-fuzz 0.13.2 with explicit
AddressSanitizer, a libFuzzer seed of 1, and a 1,800-second mutation budget.
The input limit is 524,289 bytes including the selector; per-input timeout is
10 seconds (120 seconds for the multi-frame `dav1d` and `dav1d-mt` video lanes,
and 240 seconds during their ASan + source-coverage replay) and the libFuzzer RSS
limit is 4 GiB for the engine lanes (whose
per-run engine memory stays capped at 32 MiB while macOS ASan + 30-minute
in-memory corpora exceed 2 GiB) and 2 GiB for the port lanes. A 150-minute job
timeout (270 minutes for `dav1d-port`) and 40-minute coverage-replay timeout
(180 minutes for `dav1d-port`) bound setup and replay separately. These limits
are not a bound on all operating-system resources.

The checked-in seed generator frames the eight successful input/output pairs,
additional AVIF grid, alpha, ICC and upstream proof-of-concept files, JPEG XL
orientation fixtures, and valid and malformed JPEG ICC tag tables.
Deterministic seed tests report whether
each starting input encodes or is rejected, and assert both output encoders
are reached for the applicable decoder. The generator hashes the exact starting
bytes. Mutations and duration vary with scheduling and hardware despite the
fixed PRNG seed; the seed does not make the resulting corpus deterministic.

The `transcode` target runs each AVIF-output input through the workspace
AOM writer at both 10 and 8 bits (`avif_depths`, `run_case_at_depth`), as
the former `transcode` (rav1e) and `transcode_own_avif` lanes did together;
WebP-output inputs run once. Tests assert the reported encoder is
`libavif/aom` (`libavif-rs/aom` until 2026-11-16) for every AVIF output. Encoder choice and
bit depth are explicit lane settings and do not consume or rewrite image bytes.

Artifacts include the source commit and tree, toolchain, host, lockfile hashes,
seed hashes and classifications, full fuzz log and final libFuzzer statistics,
retained corpus and any crash files. A separate instrumented replay produces
source coverage data and a report for the retained corpus. Coverage describes
what that replay reached; it is not a correctness or security guarantee.
Failures and timeouts require inspection, and the default smoke remains a quick,
separate check. The standalone fuzz lockfile pins its dependencies; its AVIF
profile exceptions mirror the four generated packages in the root workspace.
Dependencies are fetched with `--locked`; mutation and replay builds run
offline, and lockfile hashes are checked after tests, the campaign and replay.
Seed classifications and source-coverage counts must be inspected before
claiming that a particular ICC or AVIF path was reached.
Record the actual job URLs, durations, crashes, coverage, and limitations
after each execution; the configuration alone is not a result. An ASan
campaign alone does not satisfy all release hardening gates.

The campaign and coverage steps set `RUSTFLAGS=--cfg libavif_rs_asan`, which
cargo-fuzz appends to its own flags. The generated dav1d and AOM ports register
C static initializers as `INIT_ARRAY` statics in `__mod_init_func`
(`.init_array` on Linux); the cfg disables ASan instrumentation of exactly
those statics, as the codec's own sanitizer tooling does. Without it the macOS
linker rejects the instrumented `cdylib` outputs of `libavif-dav1d` and
`libavif-aom` with `initializer pointer has no target`; this was a build
failure, not a decoder memory-safety finding. Linux linked without the cfg.

## Campaign results

### Lanes since 2026-11-15

jxl-oxide is no longer a reader of the engine (ADR-0032 amendment of
2026-11-15), so no lane can select it. `transcode` reads JPEG XL through the
workspace libjxl-rs reader, and the former `transcode_own_jxl` lane (and the
fuzz crate's `own-jxl` feature), which differed from `transcode` only by
that reader, is retired: its JPEG XL orientation seeds moved to
`transcode` as `jxl-orientation-1` … `-8`, and its other seeds were
byte-identical to seeds `transcode` already has. No seed was dropped. The `transcode_own_avif` lane, which differed from
`transcode` only by its AVIF encoder once rav1e left (ADR-0037), is merged
the same way: `transcode` runs AVIF-output inputs at 10 and 8 bits, and the
own-AVIF seeds were byte-identical to `transcode`'s AVIF-output seeds. The
deterministic replay re-classifies the two hostile JPEG XL seeds on
`transcode` (they were read by jxl-oxide there before): the oversized TOC
section is `MalformedInput` (before: `ResourceExhausted` from the adapter's
allocation bound) and the unknown colour space is `MalformedInput` (before:
`UnsupportedColor`), in every lane, as libjxl rejects them. The sustained
campaign runs the remaining lanes on Linux x86-64 and macOS ARM64. The
records below are kept as they were measured; they name the readers of
their day.

### Hosted campaign, run 45288062218 (dav1d default, 2026-11-24)

[Run 45288062218](https://github.com/sebastian-software/ferrisma/actions/runs/45288062218)
of the M1 Sustained Fuzz Campaign, dispatched on branch `v1/fuzz-review-272` at
`c2d0e178` (tree `7e9b4d09`, identical to `main` at the time), succeeded in all six
jobs. It is the first hosted campaign that covers the **dav1d AVIF decoder, the
default since `7875d539`**, with libjxl-rs as the only JPEG XL reader and the
libavif/AOM writer as the only AVIF encoder; rav1e, jxl-oxide and the
`transcode_own_jxl` and `transcode_own_avif` lanes no longer exist. Same
settings as [run 43699233171](#hosted-campaign-run-43699233171-2026-11-15):
`nightly-2026-09-07`, cargo-fuzz 0.13.2, AddressSanitizer with
`--cfg libavif_rs_asan`, `-seed=1`, `-max_total_time=1800`, `-timeout=10`,
`-rss_limit_mb=2048`; no workflow change. Starting corpora: 73 seeds for the
engine lanes (`seeds.sha256` digest `a5bbe32638b0`; the merged `transcode` set)
and 30 for the JPEG port (`6ad7dac125a9`); seed replay passed in every job. No
`fuzz/artifacts/` directory contained a file.

**Review result:** no crash, no timeout, no out-of-memory, no sanitizer report
and no `slowest_unit_time_sec` above 0 in any lane.

| Lane (target) | Platform | Executions | Exec/s | Crashes | Timeouts | OOMs | Corpus (inputs, size) | Features (final) | Peak RSS |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| `transcode` | Linux x86-64 | 300,789 | 167 | 0 | 0 | 0 | 3,956, 15 MB | 143,495 | 620 MB |
| `transcode` | macOS ARM64 | 638,045 | 354 | 0 | 0 | 0 | 5,038, 17 MB | 148,730 | 805 MB |
| `transcode_jxl_out` | Linux x86-64 | 74,701 | 41 | 0 | 0 | 0 | 2,563, 9.2 MB | 192,811 | 632 MB |
| `transcode_jxl_out` | macOS ARM64 | 128,397 | 71 | 0 | 0 | 0 | 3,014, 13.1 MB | 235,269 | 820 MB |
| JPEG port `decode` | Linux x86-64 | 49,783 | 27 | 0 | 0 | 0 | 1,173, 14.1 MB | 15,547 | 824 MB |
| JPEG port `decode` | macOS ARM64 | 67,728 | 37 | 0 | 0 | 0 | 1,305, 11.9 MB | 18,829 | 834 MB |

Peak RSS is libFuzzer's `stat::peak_rss_mb` of the whole fuzz process on an
ASan build (highest 834 MB, below the 2 GiB limit); the same caveats as for the
earlier run apply, and exec/s must not be compared across platforms or lanes.
Compared with the earlier run, the engine lanes execute fewer inputs per second
on both platforms and reach more coverage points; the lanes differ in decoder
and encoder, so no throughput conclusion is drawn.

| Lane (target) | Platform | Regions | Functions | Lines |
| --- | --- | ---: | ---: | ---: |
| `transcode` | Linux x86-64 | 13.56% of 828,612 | 16.11% of 34,155 | 15.43% of 830,891 |
| `transcode` | macOS ARM64 | 16.32% of 678,027 | 25.49% of 22,934 | 18.86% of 730,405 |
| `transcode_jxl_out` | Linux x86-64 | 12.07% of 828,612 | 14.75% of 34,155 | 10.42% of 830,891 |
| `transcode_jxl_out` | macOS ARM64 | 14.48% of 678,027 | 22.77% of 22,934 | 12.38% of 730,405 |
| JPEG port `decode` | Linux x86-64 | 55.02% of 24,693 | 77.69% of 641 | 63.36% of 16,020 |
| JPEG port `decode` | macOS ARM64 | 61.78% of 20,357 | 80.00% of 610 | 69.91% of 14,142 |

As before, the engine rows cover the whole instrumented binary (every linked
codec), so they compare lanes, not codecs; the Linux and macOS binaries differ
in size (different linked code), so their totals are not comparable either.

### Hosted campaign, run 43699233171 (2026-11-15)

[Run 43699233171](https://github.com/sebastian-software/ferrisma/actions/runs/43699233171)
of the M1 Sustained Fuzz Campaign, dispatched on `main` at `05d1e0ac` (tree
`4692800b`), succeeded in all ten jobs. Every lane used the pinned
`nightly-2026-09-07` (rustc 1.100.0-nightly `5a2be9f5f`), cargo-fuzz 0.13.2,
AddressSanitizer with `--cfg libavif_rs_asan`, `-seed=1`,
`-max_total_time=1800`, `-timeout=10` and `-rss_limit_mb=2048`; the three
macOS lanes that failed to link in run 43117625746 linked and ran. Starting
corpora: 82 seeds for every engine lane (`seeds.sha256` digest `f756adef2d6d`)
and 26 for the JPEG port (`fbbeb24c003a`); the replay of the seeds passed in
every job. The artifacts (retention 30 days) hold the logs, retained corpora,
`coverage.profdata` and the coverage reports; no `fuzz/artifacts/` directory
contained a file in any lane.

**Review result:** no crash, no timeout, no out-of-memory, no sanitizer
report and no `slowest_unit_time_sec` above 0 in any of the ten lanes. Nothing
needs a follow-up from this run.

Readers and writers of that day (not those of `main` now): `transcode` and
`transcode_jxl_out` read JPEG XL with jxl-oxide and AVIF with libaom, and
wrote AVIF with rav1e; `transcode_own_jxl` read JPEG XL with libjxl-rs
(`own-jxl`); `transcode_own_avif` wrote AVIF with the workspace libavif/AOM
writer. Since 2026-11-15 libjxl-rs is the only JPEG XL reader and libavif/AOM
the only AVIF writer, and since 2026-11-22 dav1d decodes AVIF.

| Lane (target) | Platform | Executions | Exec/s | Crashes | Timeouts | OOMs | Corpus (inputs, size) | Features (final) | Peak RSS |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| `transcode` | Linux x86-64 | 357,989 | 198 | 0 | 0 | 0 | 4,388, 23 MB | 131,840 | 603 MB |
| `transcode` | macOS ARM64 | 789,796 | 438 | 0 | 0 | 0 | 5,439, 28 MB | 134,325 | 711 MB |
| `transcode_jxl_out` | Linux x86-64 | 57,256 | 31 | 0 | 0 | 0 | 2,210, 10.3 MB | 172,605 | 689 MB |
| `transcode_jxl_out` | macOS ARM64 | 90,819 | 50 | 0 | 0 | 0 | 2,633, 13.9 MB | 195,385 | 857 MB |
| `transcode_own_jxl` (retired) | Linux x86-64 | 1,061,566 | 589 | 0 | 0 | 0 | 2,562, 263 KB | 46,057 | 626 MB |
| `transcode_own_jxl` (retired) | macOS ARM64 | 1,269,851 | 705 | 0 | 0 | 0 | 2,843, 308 KB | 48,311 | 740 MB |
| `transcode_own_avif` (retired) | Linux x86-64 | 146,309 | 81 | 0 | 0 | 0 | 2,344, 7.4 MB | 81,561 | 583 MB |
| `transcode_own_avif` (retired) | macOS ARM64 | 378,949 | 210 | 0 | 0 | 0 | 3,421, 11.8 MB | 110,305 | 693 MB |
| JPEG port `decode` | Linux x86-64 | 31,767 | 17 | 0 | 0 | 0 | 1,122, 12.6 MB | 15,181 | 739 MB |
| JPEG port `decode` | macOS ARM64 | 82,248 | 45 | 0 | 0 | 0 | 1,339, 14.1 MB | 20,333 | 946 MB |

Executions, exec/s, corpus and features are libFuzzer's final line
(`DONE`); crashes, timeouts and OOMs are read from the log and the empty
artifact directories. Each lane ran 1,801 seconds. Peak RSS is libFuzzer's
`stat::peak_rss_mb` (`-print_final_stats=1`), the peak resident set of the
whole fuzz process including the ASan runtime and its shadow memory, in the
units libFuzzer prints. It is below the 2 GiB limit in every lane (highest:
946 MB, JPEG port on macOS ARM64; the largest engine lane: 857 MB,
`transcode_jxl_out` on macOS ARM64). The rows are a throughput and memory
record of an ASan build on shared hosted runners; exec/s must not be compared
across platforms or lanes.

Source coverage of the retained corpus, from the replay's
`llvm-cov report` (the engine rows cover the whole instrumented binary,
including every linked codec, so the percentages are small by construction):

| Lane (target) | Platform | Regions | Functions | Lines |
| --- | --- | ---: | ---: | ---: |
| `transcode` | Linux x86-64 | 11.11% of 758,260 | 16.49% of 27,778 | 10.31% of 786,131 |
| `transcode` | macOS ARM64 | 11.38% of 703,751 | 16.49% of 26,897 | 10.47% of 749,306 |
| `transcode_jxl_out` | Linux x86-64 | 12.46% of 758,260 | 16.20% of 27,778 | 11.34% of 786,131 |
| `transcode_jxl_out` | macOS ARM64 | 12.42% of 703,751 | 16.24% of 26,897 | 11.83% of 749,306 |
| `transcode_own_jxl` (retired) | Linux x86-64 | 5.56% of 758,271 | 11.63% of 27,779 | 4.70% of 786,137 |
| `transcode_own_jxl` (retired) | macOS ARM64 | 5.90% of 703,762 | 12.07% of 26,898 | 4.90% of 749,312 |
| `transcode_own_avif` (retired) | Linux x86-64 | 10.53% of 758,260 | 13.80% of 27,778 | 11.88% of 786,131 |
| `transcode_own_avif` (retired) | macOS ARM64 | 12.24% of 703,751 | 14.38% of 26,897 | 13.11% of 749,306 |
| JPEG port `decode` | Linux x86-64 | 54.56% of 24,693 | 77.22% of 641 | 62.85% of 16,020 |
| JPEG port `decode` | macOS ARM64 | 62.24% of 20,357 | 80.49% of 610 | 70.49% of 14,142 |

The JPEG port's binary contains only the port, so its figures are the
meaningful ones: about two thirds of its lines and four fifths of its
functions were reached. The engine lanes link all four format families, the
vendored AVIF ports and the encoders; a lane that feeds one format cannot
reach the others, so these numbers say which lane reached more, not how much
of a codec was reached. Per-codec coverage needs a report filtered to that
codec's sources and has not been produced. `transcode_own_jxl` reaches the
least because its inputs are JPEG XL only. Coverage describes what the
replay reached; it is not a correctness or security guarantee.

### Hosted campaign, run 43117625746 (2026-11-11)

The first dispatch of the six-job workflow ran on the #194 branch. Only the two
Linux own-JXL and own-AVIF lanes completed their 1,800-second budget.

- **Linux `transcode`:** after 75,175 executions libFuzzer stopped on a panic in
  `jxl-color` 0.11.0 `icc/synthesize.rs:274` ("Unknown color space, ICC profile
  not embedded?"), reached from public `transcode` through the default
  JXL-Oxide adapter: the JPEG XL header used an enum colour encoding whose
  colour space was unknown, and `JxlImage::rendered_icc` synthesizes a profile
  from it. The 40-byte input `crash-510ca0e9c63aeae240305a2f57956ff3f3f7db72`
  is retained without its selector byte as
  `tests/fixtures/hostile/jxl-unknown-colour-space.jxl` and as a campaign
  seed. The adapter now rejects unknown or XYB colour spaces, an unknown
  transfer function and a zero gamma (a divisor in the same synthesis code) with
  `UnsupportedColor` before any profile synthesis or rendering
  ([ADR-0012](adr/0012-codec-source-contract.md)). Tests:
  `hardening_tests::jxl_oxide_unknown_colour_space_is_a_controlled_error`,
  `public_transcode_rejects_unknown_jxl_colour_space` (all three color
  policies) and `workspace_jxl_unknown_colour_space_is_a_controlled_error`
  (the workspace decoder rejects the same bytes as malformed). The zero-gamma
  branch has no minimized input yet.
- **All three macOS lanes:** the ASan build failed while linking
  `libavif-dav1d` and `libavif-aom`; no input was executed. See the
  `libavif_rs_asan` note above.

### Hosted smoke, run 43690971661 (2026-11-15)

[Run 43690971661](https://github.com/sebastian-software/ferrisma/actions/runs/43690971661)
(`M1 Decoder Fuzz Smoke`, job `fuzz`, Linux x86-64) stopped after about 2,800
executions of `transcode` with `libFuzzer: out-of-memory (malloc(1077953535))`
on the 285-byte input `oom-444b7241bd4fef31ceb81b35807441cf9714188c`
(SHA-1): selector 1, then a bare JPEG XL codestream.

- **Reader.** `transcode` pins `JpegXlDecoder::JxlOxide` (`run_case`), so
  the input went through jxl-oxide 0.12.6, not the workspace reader that is
  the engine default since 2026-11-12.
- **Site.** Reproduced with the ASan build on macOS ARM64 (same request):
  `jxl_frame::GroupData::ensure_allocated` (jxl-frame 0.13.3, `lib.rs:95`, `try_reserve`),
  reached from `Frame::feed_bytes` during `JxlImage::builder().read` in the
  adapter's constructor. jxl-frame reserves the full declared size of a TOC
  section before it copies the section. The TOC entry is `U32(Bits(10),
  1024 + Bits(14), 17408 + Bits(22), 4211712 + Bits(30))`; the input sets the
  last selector with all 30 bits, 4,211,712 + 2^30 - 1 = 1,077,953,535 bytes.
  `cargo fuzz tmin` reduced it to 12 bytes (11 without the selector,
  `ff 0a 30 40 10 09 01 ff ff ff ff`), kept as
  `tests/fixtures/hostile/jxl-oversized-toc-section.jxl`.
- **Original.** libjxl at the pinned `a16d32d0` (`djxl`, scalar build) reads
  sections in place and checks `pos + toc_entry.size <= avail_in`
  (`dec_frame.cc`); it rejects both the 284-byte and the 11-byte codestream
  as truncated (also with `--allow_partial_files`), peak footprint 1.9 MB.
  The workspace libjxl-rs reader accepts the header and rejects the decode
  as `MalformedInput` (under the strict policy the header's color is refused
  first, `UnsupportedColor`).
- **Fix (adapter, not jxl-oxide).** The jxl-oxide adapter now passes an
  `AllocTracker` whose limit is `max_input_bytes`, the engine's
  compressed-input cap, while jxl-oxide reads the file; jxl-frame charges
  each section buffer to it before reserving. Every section of an admitted
  file fits in that cap, truncated files included, so only a declared size
  that no admitted input can hold is refused. The refusal is
  `AllocationFailed`, which the facade reports as `ResourceExhausted`, as
  the workspace reader reports its own allocation failures. After the read
  the limit is lifted: render buffers are sized from the header after the
  pixel check and stay outside any limit (#200). Tests:
  `hardening_tests::jxl_oxide_oversized_toc_section_is_resource_exhaustion`,
  `public_transcode_bounds_jxl_oxide_frame_data_by_the_input_cap` (512 KiB
  and the 64 MiB default), `workspace_jxl_oversized_toc_section_is_a_controlled_error`,
  and the fuzz crate's `oversized_jxl_toc_section_is_a_controlled_error`;
  `seed_campaign.py` adds the seed to the `transcode`, `transcode_own_jxl`
  and `transcode_jxl_out` lanes, and `campaign_seeds_report_reachability`
  asserts its classification.
- **Neighbors (source review of the jxl-oxide 0.12.6 crates).** The TOC has
  at most 65,536 entries (and its permutation as many); splines are capped
  at min(2^24, pixels / 4) and patches by libjxl's limits; MA-tree lookup
  tables at 1,024 entries; extra-channel and frame names at 1,071 bytes.
  One more allocation is sized from a field without a bound by the
  remaining input: `jxl_color::icc::read_icc` resizes the encoded ICC
  buffer to `enc_size` (at most 2^28 bytes, zero-filled) before decoding
  it, where libjxl grows it in 1 KiB steps as symbols arrive; and because
  `JxlImageBuilder::read` retries header parsing after each 4 KiB chunk,
  a truncated stream repeats that allocation per chunk. The tracker does
  not cover it and the adapter cannot reach it without parsing the header
  itself, so it is recorded for #200 and #213, not fixed.

Local ASan reruns after the fix (2026-11-15), 600 s each from the
`seed_campaign.py` seeds of each lane, with the smoke's limits:

| | `transcode` | `transcode_jxl_out` | `transcode_own_jxl` |
|---|---|---|---|
| Features | default (`cli`) | default (`cli`) | `own-jxl` |
| Seed files | 17 | 48 | 12 |
| `-max_len` / `-timeout` (s) | 16,384 / 5 | 65,536 / 10 | 16,384 / 5 |
| Executions | 193,915 | 37,114 | 395,573 |
| Coverage at `INITED` | `cov: 22820 ft: 31935` | `cov: 56105 ft: 126495` | `cov: 14504 ft: 17342` |
| Final coverage (`DONE`) | `cov: 37097 ft: 90214` | `cov: 65147 ft: 178331` | `cov: 20717 ft: 42687` |
| Retained corpus files | 3,245 | 1,972 | 2,102 |
| libFuzzer peak RSS (MB) | 483 | 663 | 538 |
| Crashes, leaks, timeouts, OOM, sanitizer reports | none | none | none |

Settings: macOS 27.2.1 arm64 (Apple M1 Pro), shared with other agents'
builds (execution counts are not throughput evidence); `rustc
1.100.0-nightly (5a2be9f5f 2026-09-06)`; cargo-fuzz 0.13.2; `--sanitizer
address`, `RUSTFLAGS=--cfg libavif_rs_asan`; `-seed=1 -max_total_time=600
-rss_limit_mb=1024` (so `-malloc_limit_mb` is 1,024 as in the smoke). The
own-JXL lane's length control stayed at 274 bytes, so it explored only
small codestreams. Before the fix the same `transcode` binary reproduced the
hosted `malloc(1077953535)` on the original input; afterwards it is
`ResourceExhausted`. Source: branch `v1/fuzz-oom-jxl`. The corpora stayed on
the local host. This is a bounded local run, not the sustained campaign.

### Bounded local ASan runs (2026-11-12)

These runs confirm the two fixes and add a short mutation pass. They are **not**
the sustained campaign: each lane had a 600-second budget on a host shared with
other build jobs, so execution counts are not throughput evidence.

| | `transcode` | `transcode_own_avif` | `transcode_own_jxl` |
|---|---|---|---|
| Features | default (`cli`) | default (`cli`) | `own-jxl` |
| Seed files (from `seed_campaign.py`) | 16 | 5 | 11 |
| `-max_total_time` (s) | 600 | 600 | 600 |
| Executions | 237,741 | 123,843 | 489,701 |
| Final edge coverage (`cov`) | 34,720 | 34,228 | 20,152 |
| Retained corpus files | 3,812 | 2,396 | 2,232 |
| libFuzzer peak RSS (MB) | 563 | 606 | 762 |
| Crashes, leaks, timeouts, OOM | none | none | none |

Common settings: macOS 27.0 (Darwin 27.0.0) arm64, Apple M1 Ultra;
`rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` from `rust-toolchain.toml`;
cargo-fuzz 0.13.2; `--sanitizer address`, `RUSTFLAGS=--cfg libavif_rs_asan`,
`ASAN_OPTIONS=detect_odr_violation=0` (cargo-fuzz's default);
`-seed=1 -max_len=524289 -timeout=10 -rss_limit_mb=2048`. libFuzzer's length
control kept the effective maximum input near the largest seed (21,916 bytes
for `transcode`; 378 bytes for own-JXL, whose JPEG XL seeds are 40–174 bytes),
so the 512 KiB driver limit was not explored. Source: engine and fuzz driver at
commit `984910f8` (later commits on that branch change only documentation and
the workflow). Lockfile SHA-256: `Cargo.lock` `2f082fab…3086`,
`fuzz/Cargo.lock` `e28859d0…4631`. The seed manifest printed by
`seed_campaign.py` has SHA-256 `f9ae92b4…37b1`; replaying the hosted crash
input through the rebuilt ASan `transcode` binary exits cleanly. Retained
corpus manifests (SHA-256 over the sorted `shasum -a 256` listing):
`transcode` `5ee12e43…c862`, own-AVIF `01f7c47d…3416`, own-JXL
`5ed39970…55d5`. The corpora and logs stayed on the local host and were not
uploaded.

The deterministic seed test (`FERRISMA_FUZZ_SEEDS=… cargo test --manifest-path
fuzz/Cargo.toml --lib --features own-jxl`) passed: every own-AVIF seed encoded
at 8 and 10 bits; the default lane rejected the AVIF grid seed under the
rendered-ICC selector (`UnsupportedInput`: the ICC transform accepts opaque RGB
only), the upstream proof-of-concept file (`UnsupportedInput`), both malformed
ICC tag tables and the hostile JPEG XL seed (`UnsupportedColor`); the workspace
JPEG XL decoder rejected the hostile seed as `MalformedInput`.

### Deterministic hostile-input corpus

- `hardening_tests::upstream_libavif_corpus_returns_controlled_public_results`
  runs every upstream libavif `.avif` test file (grid, alpha, `clap`, gain-map,
  animation, HDR, ICC, truncated-extent and proof-of-concept inputs) through
  public `transcode` under all three color policies. None panics or reports
  `Internal`; `clap` is `UnsupportedInput`, PQ/HLG and container ICC without
  the ICC policy are `UnsupportedColor`, animation is `UnsupportedInput`, and
  grid/alpha stills encode.
- `cms::tests::hostile_icc_profiles_are_rejected_or_converted_without_panicking`
  derives 398 profiles from a real v4 profile: truncations, every header and
  tag-table word set to 0 and `u32::MAX`, wrong data/PCS color spaces and
  seeded byte flips. Each either converts a row or is rejected as unsupported
  color.
- Existing focused tests cover AVIF container/bitstream CICP and ICC conflicts,
  mirror-before-rotation order, oversized ICC properties, and truncated boxes
  (`avif_meta_tests`, `codecs::avif`), plus truncated JPEG/JXL/AVIF headers.

### Limitations

- No coverage-reviewed sustained run exists yet; rerun the hosted workflow with
  the fixes and record its eight jobs here.
- Source coverage was not measured locally. An ASan coverage build of
  `transcode` (with the same cfg) linked on macOS ARM64 and replayed all 3,812
  retained inputs without a failure, but `llvm-tools-preview` is not installed
  on that host, so the profile was not merged or reported. The hosted workflow
  installs the tools; its coverage report is still needed.
- ASan only; no UBSan, MSan or independent sanitizer. The Rust engine forbids
  `unsafe`, but the generated libavif/AOM/dav1d ports, assembly and other codec
  dependencies do not inherit that guarantee.
- The own-JXL seeds are tiny; add larger JPEG XL inputs (ICC, alpha, animation,
  extra channels) before the sustained run.
- JPEG safe-API fuzzing is tracked separately in #73; color semantics in #17
  and #41.

## What counts as hardening evidence

A fuzz target's existence is not hardening evidence. The evidence is in the
[campaign results](#campaign-results) and in the
[preflight and resource audit](#preflight-and-resource-audit-2026-11-12),
which names what is still open. Orientation and metadata handling are checked
by the tests listed in the [silent-drops inventory](silent-drops-audit-2026-11-15.md)
([ADR-0019](adr/0019-source-side-orientation.md), [ADR-0042](adr/0042-no-silent-loss-refuse-or-report.md)).

## CI bounded smoke

The separate [M1 Decoder Fuzz Smoke](../.github/workflows/m1-fuzz-smoke.yml) uses the root pinned nightly and cargo-fuzz 0.13.2, verifies deterministic seed success, seeds eight input/output pairs from four real JPEG/JXL/AVIF/WebP fixtures, and runs **3,000 bounded attempts** with a 16 KiB maximum input and a 1 GiB process RSS cap. It then generates the campaign seeds, classifies them with `campaign_seeds_report_reachability` (the JPEG XL output lane's invariants included), and runs 3,000 bounded attempts of `transcode_jxl_out` from its 48 seeds with a 64 KiB maximum input, a 10-second timeout and the same RSS cap. The same job runs 3,000 attempts each of `parse_xmp_focus`, `png_decode`, `transcode_png` and `sanitize_metadata` with the limits in their sections. Separate jobs in the same nightly workflow run 3,000 bounded attempts each for the JPEG port (`decode`), the JPEG XL port (`djxl`), the dav1d port (`dav1d` and `dav1d-mt`), and the WebP port (`webp-port`, which compiles all ten targets in `codecs/libwebp-rs/fuzz/` and runs 3,000 bounded attempts each of `dec_fuzzer`, `advanced_api_fuzzer`, and `mux_demux_api_fuzzer`). This is useful to catch shallow codec/protocol panics and integration bugs. It does **not** constitute a sustained, coverage-reviewed fuzz campaign and is not proof of process-wide memory safety; actual release acceptance still requires broader corpora, sanitizers and target-specific time budgets.

### Expanded hosted smoke, 2026-11-11

[Workflow run 43072724334](https://github.com/sebastian-software/ferrisma/actions/runs/43072724334)
completed successfully on revision `8d34b360940a3ad7cff19436baf47f5ae75bd1e4`
with Ubuntu 26.04 x86-64, `nightly-2026-09-07-x86_64-unknown-linux-gnu`,
and cargo-fuzz 0.13.2. The deterministic test exercised all eight combinations
of the four input fixtures and two output formats. The fuzz phase ran 3,000
iterations in 16 seconds without a reported crash; libFuzzer reported 406
retained corpus inputs and `rss: 405Mb`. The command specified a 16 KiB input
limit, a five-second per-input timeout, and a 1 GiB RSS limit. The job log does
not print an explicit sanitizer selection, so this record does not assert one.

The uploaded [corpus artifact](https://github.com/sebastian-software/ferrisma/actions/runs/43072724334/artifacts/13878059847)
has SHA-256 `a0a15b4dc3cfdcc637bcdbdb9c453c4c73a1995985f0c876063c51d49088d4dc`.
This single short run does not close the sustained-campaign, coverage review,
independent sanitizer, or security-sensitive release gates above.

## Preflight and resource audit (2026-11-12)

Source review of `src/pipeline.rs`, `src/memory.rs` and the codec adapters at
commit `984910f8`. "Before decode" means before pixel data is rendered.

| Check | State |
|---|---|
| Compressed byte cap | `max_input_bytes` (default 64 MiB) is checked before any decoder opens, in `transcode*` and `inspect`. |
| Pixel cap, AVIF/WebP/own-JXL | Passed into the adapter and checked from container/sequence headers before the frame is decoded or reserved (`new_bounded`). |
| Pixel cap, JPEG | Header-only `JpegSource::new`; the facade checks `max_input_pixels` before the first scanline request. |
| Pixel cap, JXL-Oxide | Construction parses the header and buffers frame data (bounded by the compressed size); the facade checks the pixel cap before rendering. Unrenderable colour encodings are rejected at construction (above). Obsolete since 2026-11-15: jxl-oxide is not a reader any more. |
| Geometry overflow | Pixel counts use `u64`; budget reservations use `checked_add`/`checked_mul` and fallible `try_reserve_exact`; region and row sizes use checked conversions. |
| Engine allocation admission | `MemoryBudget` (`max_managed_bytes`, default 2 GiB since 2026-11-16, 1 GiB from 2026-11-15, 256 MiB before; the fuzz driver sets its own 2 MiB) admits every engine row, frame, orientation and encoder-frame buffer; the 8192×1 driver lane is rejected by planning before encode. |
| Opaque codec memory | Not admitted: libjpeg-turbo-rs, JXL-Oxide render buffers, libavif/AOM parser state, libjxl-rs, libwebp-rs, rav1e and libavif encoder internals. Reports flag this with `opaque_decoder_memory`/`opaque_encoder_memory`. Since 2026-11-15 JXL-Oxide's `AllocTracker` bounds its buffered frame data by `max_input_bytes` while the file is read ([run 43690971661](#hosted-smoke-run-43690971661-2026-11-15)); its render buffers and its encoded-ICC buffer were still unbounded when jxl-oxide left the runtime on 2026-11-15, which made both moot. |
| Output cap | `max_output_bytes` is checked after the encoder returns its complete output, not incrementally. |
| Cancellation | No caller-driven cancellation or deadline exists. `ProcessingErrorKind::Cancelled` arises only when an output sink or backend aborts. A hostile input is bounded by the byte/pixel caps and the caller's process limits, not by a time budget. |
| Process RSS | Not measured against `MemoryBudget` yet; libFuzzer peak RSS above is the only process-level observation and includes ASan overhead. |

No new engine gap required a code change in this audit beyond the JPEG XL
colour rejection; the opaque-memory, incremental output cap, cancellation and
RSS items remain open follow-ups.

## Early input limits

The experimental public facade rejects compressed input exceeding a configurable byte cap (default **64 MiB**) before opening any decoder and rejects image dimensions above a configured **100-megapixel** default. The AVIF adapter checks primary, alpha, and grid container extents and every selected color and alpha tile's AV1 sequence header **before full-frame decode**, lowers libavif/dav1d/libaom frame-size and dimension limits before decode to reject crafted AV1 `frame_size_override_flag` overrides before allocation, and caps ICC copies at 16 MiB. This mitigates common decompression-bomb cases; it does **not** bound memory used by libavif/AOM, JPEG XL or encoders. Ferrisma's bounded color/orientation parser and libavif each inspect the AVIF container. Always retain process RSS and sandbox limits for hostile inputs. See [ADR-0031](adr/0031-workspace-libavif-input-experiment.md) for the current boundary; the measured fuzz run below predates this reader replacement.

## First measured fuzz result

[Workflow run 41235323267](https://github.com/sebastian-software/ferrisma/actions/runs/41235323267) completed 3,000 seeded/mutated invocations using cargo-fuzz 0.13.2 and a nightly compiler, without a reported crash. The final corpus was 141 inputs; the log's reported peak RSS was about 139 MiB. This is only a shallow smoke. Continuous fuzzing with longer duration, realistic large color profiles, AVIF grids/alpha and independent sanitizers is **still required** for a security-sensitive release.

## JPEG port target

The workspace JPEG port has its own cargo-fuzz target, `decode`, in
[codecs/libjpeg-turbo-rs/fuzz](../codecs/libjpeg-turbo-rs/fuzz/README.md),
decided in codec [ADR 0009](../codecs/libjpeg-turbo-rs/docs/adr/0009-coverage-guided-fuzzing.md).
It takes plain JPEG bytes and runs each input through eight cases of the
port's safe decoding API: output formats, scales from 1/8 to 16/8, the
islow (including uncropped `rgb-islow-fancy`), ifast and float IDCTs, fancy and
fast upsampling, a column crop with skipped rows, metadata reads, and failing
on the first warning. Rows are read with `Scanlines::for_each_row` over the
full remaining height so inputs at or above `parallel.rs`'s 262,144-pixel
threshold activate the multi-threaded DRI, pipelined, and progressive paths
(issue #499). For every eligible case (and `rgb-islow-fancy` on every input),
the driver derives `2..=4` threads from the input bytes and asserts matching
success/failure plus byte-exact pixel and warning parity against `threads == 1`
([ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md)).
Unlike the engine's `transcode` target, it reaches decoder options that
Ferrisma's adapter does not use. Images above one megapixel are skipped, as in
upstream's targets.

The seeds are upstream's test images, the in-scope `djpeg` inputs that
upstream's CTest suite writes with the release oracle (progressive,
arithmetic, unusual sampling, ICC), the engine's JPEG fixtures, and four
synthetic 640×512 YUV420 JPEGs (`seed_corpus.py`: row-aligned DRI, odd-interval
DRI, non-DRI pipelined, and progressive) that reach every multi-threaded path
in `src/parallel.rs` from iteration 1; the T.83 compliance data is not
redistributable and stays out. A unit test of the fuzz crate checks that each
8-bit seed finishes at least one case and passes serial-vs-parallel parity.
The nightly smoke runs 3,000 attempts of this target in a separate job, and
the dispatched sustained campaign adds an ASan job on Linux x86-64 and macOS
ARM64 with the same 30-minute budget, artifacts and coverage replay as the
other lanes. Both hosted lanes ran in [run 43699233171](#hosted-campaign-run-43699233171-2026-11-15) and found nothing.

### Local bounded run, 2026-11-12

On revision `4d01f840` (macOS ARM64, `nightly-2026-09-07`, cargo-fuzz
0.13.2, AddressSanitizer, upstream `fuzz/jpeg.dict`, 2 GiB RSS limit, 10 s
per-input timeout), two local runs of 180 s and 600 s of configured budget
executed 9,959 and 30,775 inputs without a crash, a timeout or a sanitizer
report. The second started from the 25 seeds plus the first run's corpus,
reached 5,451 coverage points, kept 1,031 inputs, and reported a peak RSS of
907 MB. This is a short local smoke on a shared host, not a sustained
campaign, and it says nothing about throughput.

## JPEG XL port target

The JPEG XL port has its own cargo-fuzz target, `djxl`, in
[codecs/libjxl-rs/fuzz](../codecs/libjxl-rs/fuzz/README.md) (issue #94),
set up like the JPEG port's: a separate crate with its own workspace and
lockfile, never a dependency of the library. It translates upstream's
`tools/djxl_fuzzer.cc` and its tracking memory manager to the port's decoder
API. The `transcode` lanes reach the port only through the engine's adapter
(float RGBA, full frames, one-shot input); `djxl` also reaches streamed input
in random chunks with a flush, the image-out callback, 8-, 16-bit and
half-float output in every endianness and alignment, kept orientation,
non-coalesced frames, previews, extra-channel buffers, JPEG reconstruction,
decompressed boxes, both decoder dispatch targets, and both the eager parallel
runner and Ferrisma's lazy parallel runner
(`jxl_thread_parallel_runner_create_lazy` with
`jxl_decoder_set_lazy_thread_parallel_runner`, issue #499, selected by flag bit
19). The root direct `jxl_decode` target (`fuzz/fuzz_targets/jxl_decode.rs`)
likewise exercises no-runner, eager, and lazy parallel runners with atomic
callback tracking. Four flag bytes at the
end of the input choose the setup, as upstream's. The bounds are upstream's:
frames and previews above 2^21 pixels and more than five times that in all
are skipped, and the memory manager caps the decoder's and the runner's
allocations at 1 GiB in use and 5 GiB in total. Every input must free all it
allocated, so a leak through the memory manager is a finding too.

`seed_corpus.py` copies every JPEG XL file of the port's tests
(`codecs/libjxl-rs/tests/data`) and of the engine's fixtures (373 files,
including the #488 hostile regressions), each with one of four flag setups
alternating between eager and lazy parallel runners. The driver's tests
(`cargo test --manifest-path fuzz/Cargo.toml --lib`) decode known images in
every buffer, callback, streaming, coalescing, dispatch, and runner combination
and in every output type; with `LIBJXL_FUZZ_SEEDS` they run every seed without
a failed check (265 of 373 finish and the rest stop at a decoder error, most of
them the decoder-geometry sampling files, hostile regressions, and extra-channel
files the port's tests expect to be rejected). The stopped seeds have not been
compared with upstream's `djxl_fuzzer` under the same flags. The nightly smoke
runs 3,000 attempts of the target in the `jxl-port` job. The sustained campaign
has no lane for it yet.

### Local ASan run, 2026-12-03

| | `djxl` |
|---|---|
| Seed files | 365 (233 retained after the initial pass, 1,235 KB) |
| `-max_total_time` (s) | 600 |
| Executions | 40,872 (67/s on a host shared with other agents' builds) |
| Coverage at `INITED` | `cov: 24063 ft: 61764` |
| Final coverage (`DONE`) | `cov: 26208 ft: 83159` |
| Retained corpus | 2,598 files, 99 MB |
| libFuzzer peak RSS (MB) | 837 |
| Slowest unit (s) | below 1 |
| Crashes, leaks, timeouts, OOM, sanitizer reports | none |

Settings: macOS 27.2.1 arm64 (Apple M1 Ultra), shared with other agents'
builds (execution counts are not throughput evidence); `rustc 1.100.0-nightly
(5a2be9f5f 2026-09-06)`; cargo-fuzz 0.13.2; `--sanitizer address`; `-seed=1
-max_len=524288 -timeout=10 -rss_limit_mb=2048`. libFuzzer's length control
reached 387,144 bytes, the largest seed. Source: engine at `8e88105c` plus
this target. The corpus stayed on the local host. This is a ten-minute local
run, not a campaign, and source coverage was not measured.

### Miri, 2026-12-03 (updated 2026-12-08)

The port's `unsafe` is concentrated in the decoder C ABI, the memory-manager
owners, the thread runners, the brotli state machine and skcms. Miri (pinned
nightly, Stacked Borrows, isolation on, `JXL_DECODER_TARGET=scalar`) runs the
following subset cleanly on macOS ARM64, 110 tests (expanded from 48 tests on
2026-12-08); the nightly tier of `JXL: Checks` runs it on Linux x86-64 (job
`miri`):

```sh
JXL_DECODER_TARGET=scalar cargo miri test --locked -p ferrisma-libjxl --lib
JXL_DECODER_TARGET=scalar cargo miri test --locked -p ferrisma-libjxl \
  --test brotli_bit_reader --test brotli_memory --test brotli_instance \
  --test brotli_compound_dictionary --test brotli_context_map --test brotli_tree_group \
  --test brotli_ringbuffer --test brotli_stream_blocks --test brotli_stream_api \
  --test decoder_input --test decoder_state --test decoder_api \
  --test frame_owners --test retained_frame_owners --test frame_buffers --test image \
  --test external_image --test cms
JXL_DECODER_TARGET=scalar cargo miri test --locked -p ferrisma-libjxl \
  --test brotli_stream original_metadata_callback_replacement_and_reload
JXL_DECODER_TARGET=scalar cargo miri test --locked -p ferrisma-libjxl \
  --test brotli_registered registered_one_shot_small_reference_cases_match_original
```

Findings resolved under Miri:

- **Thread runner tests (2026-12-03):** the unit tests first failed under
  Stacked Borrows because they took `storage.as_mut_ptr()`, a fresh `&mut`
  reborrow of the runner's whole storage, to destroy it while its workers still
  held `&self` inside `Condvar::wait`. The library's own destroy path goes
  through the raw pointer it was given and does not do this; the tests now keep
  one raw pointer for the runner's life.
- **Brotli header splitters (2026-12-04, #331):** `split_context_map` and
  `split_tree_group` now borrow disjoint fields directly from the shared header
  arena, fixing their Stacked Borrows failures without changing the layout or
  the decoded bytes.
- **Integer-to-function-pointer and opaque provenance (2026-12-08):**
  `DecoderStateStorage` and `SharedDictionaryStorage` (`src/brotli/layout.rs`)
  now store `metadata_start_func`, `metadata_chunk_func`,
  `metadata_callback_opaque`, `alloc_func`, `free_func`, and
  `memory_manager_opaque` as typed `Option<unsafe extern "C" fn(...)>` function
  pointers and `*mut c_void` instead of `usize`, removing all `transmute` casts
  in `src/brotli/stream.rs`, `src/brotli/stream_blocks.rs`, and the Brotli
  probes while keeping the exact C layout, null representation, and decoded
  bytes.
- **Ring-buffer wrap copy aliasing (2026-12-08):** `StateOwner::wrap_ringbuffer`
  in `src/brotli/ringbuffer.rs` now derives both source and destination pointers
  from a single `storage.as_mut_ptr()` instead of calling `storage.as_ptr()`
  before `storage.as_mut_ptr()`, resolving a Stacked Borrows invalidation caught
  by `brotli_ringbuffer`.
- **Test support and probe aliasing (2026-12-08):** `tests/support/decoder_input.rs`,
  `tests/brotli_context_map.rs`, `tests/brotli_tree_group.rs`, and the Brotli
  stream/instance/state/ringbuffer probes now keep a single root raw pointer for
  allocator and callback contexts (and owned raw buffers in `decoder_input`)
  while the decoder retains opaque or input pointers, and compare stored
  function pointers with `std::ptr::fn_addr_eq`.

All three findings reported in PR #336 are now fixed with zero Miri errors or
provenance warnings. In addition to the 110-test nightly CI subset above, the
full `brotli_stream` (10 tests, ~39 min on macOS ARM64) and
`brotli_stream_api_retention` (51 whole-stream captures, ~39 min) suites and
`brotli_state::actual_callable_defaults_retain_initialized_payloads_and_native_alignment`
also passed cleanly locally under Miri.

Not run in nightly CI: `thread_runners` did not finish within 600 s under Miri,
the full `brotli_stream` / `brotli_stream_api_retention` suites take ~39 min
each under Miri (the nightly job runs `brotli_stream`'s metadata callback test
and `brotli_stream_api` directly instead), and suites that read files
(`skcms_parser`, among others) need `-Zmiri-disable-isolation`; the other
integration suites were not tried.

### Miri on the AVIF reader's plane views, 2026-12-23

dav1d and libavif allocate planes without zeroing them, so the stride padding
between rows is uninitialized and no `&[u8]` or `&[u16]` may cover it. One
synthetic test (8 and 10 bits, 4:4:4, 4:2:2, and 4:2:0, with alpha) checks
`YuvPlane` and the RGB conversion against such planes. It passes with the scalar
and the AVX2 kernels:

```sh
export MIRIFLAGS=-Zmiri-recursive-validation
cargo miri test --target x86_64-unknown-linux-gnu -p ferrisma-avif-read --lib \
  uninitialized_stride_padding_is_never_read
RUSTFLAGS=-Ctarget-feature=+avx2,+fma \
  cargo miri test --target x86_64-unknown-linux-gnu -p ferrisma-avif-read --lib \
  uninitialized_stride_padding_is_never_read
```

The flag is required: without it, Miri does not look at the bytes behind a
reference. With the former plane view, one `&[u8]` over all rows, the same command
reports uninitialized memory at the first padding byte. The NEON kernels cannot
run, because Miri does not support `vminnmq_f32`. The test skips its comparison
with the port under Miri: `avifReformatAlpha` advanced its row pointers past the
end of the buffers after the last pixel, as the C original does, and Miri rejected
that. The conversion has no pointers any more since 2026-12-26. This run is local and not part of CI.

Since 2026-12-26 the plane view is `avif::safe::Plane` in libavif, and
`ferrisma-avif-read` forbids `unsafe`, so the test moved with the view. It covers
the rows of `Plane`; the conversion to RGB only sees slices of these rows. The tests of
the image check the planes of a codec, which have such padding too, and `safe::rows`
converts RGB to YUV. The decoder is Rust code too: `decode::` and
`encoder::` read files and join grids with a codec that returns fixed samples, and
`input::` covers the data that samples and codecs share:

```sh
MIRIFLAGS=-Zmiri-recursive-validation \
  cargo miri test -p ferrisma-libavif --lib -- \
  plane:: image:: safe::rows safe::resource decode:: input:: encoder:: libyuv::
```

### Sanitizers and what has not run

The port's tests run under ThreadSanitizer in the nightly tier (`tsan` in
`JXL: Checks`, issue #100). For a local AddressSanitizer run of the port's
test suite, give libtest and the encoder-runner workers 64 MiB stacks. ASan
enlarges the encoder's SIMD DCT frames enough to exhaust the default stack
on AArch64 (#340). The focused `dispatch_scope` test sets its own stacks so
it can also run directly. The `djxl` fuzz run exercises the decoder.

```sh
# ASan over the port's tests (macOS ARM64 or Linux x86-64)
RUST_MIN_STACK=67108864 RUSTFLAGS=-Zsanitizer=address \
  cargo +nightly-2026-09-07 test -Zbuild-std \
  --target aarch64-apple-darwin -p ferrisma-libjxl --lib --tests
# A longer djxl run, from codecs/libjxl-rs
cargo fuzz run --sanitizer address djxl fuzz/corpus/djxl -- \
  -seed=1 -max_total_time=1800 -max_len=524288 -timeout=10 -rss_limit_mb=2048
```

The decoder C ABI on targets other than 64-bit Linux and macOS needs other
hardware or cross toolchains and has not been checked.

## dav1d port target

The workspace dav1d 1.5.4 port has its own cargo-fuzz targets, `dav1d` and
`dav1d-mt`, in
[codecs/libavif-rs/crates/dav1d/fuzz](../codecs/libavif-rs/crates/dav1d/fuzz/README.md)
(issue #150), set up like the JPEG and JPEG XL ports' fuzz crates: a separate
crate with its own workspace and lockfile, never a dependency of the library,
using only `libfuzzer-sys` besides `ferrisma-dav1d`. It translates
upstream's `tests/libfuzzer/dav1d_fuzzer.c` to `ferrisma-dav1d`'s Rust API:

- `dav1d` mirrors `dav1d_fuzzer` (`n_threads = 1`, `max_frame_delay = 1`);
- `dav1d-mt` mirrors `dav1d_fuzzer_mt` (`n_threads = 4`, `max_frame_delay = 4`).

While the engine's `transcode` lanes reach dav1d only through single-still
ISOBMFF/AVIF frames wrapped by `ferrisma-avif-read`, these targets feed raw IVF
bitstreams directly into `parse_sequence_header` and `Decoder` — covering
multi-frame sequences, frame and tile threading, film grain, 8/10/12-bit
profiles, a copy of each frame in its own memory so AddressSanitizer catches
over-reads, and dropping a picture after its decoder. Both targets keep
upstream's `DAV1D_FUZZ_MAX_SIZE` (`4096 * 4096` pixels) and have no logger, like
upstream's `-Denable_logging=false` fuzz builds. Until 2026-12-27 they called
the C API of the port.

`seed_corpus.py` builds 12 offline IVF seeds from checked-in BSD-2-Clause
libavif and Ferrisma AVIF fixtures (8-, 10-, and 12-bit stills plus two
multi-frame animated sequences) and, with `--test-data`, adds every `.ivf`
stream and archived `oss-fuzz/` regression (within `--max-len`) from
VideoLAN's pinned `dav1d-test-data` repository, verified against
`codecs/libavif-rs/provenance/dav1d-test-inputs.json`. Raw `.obu` streams
(including the `argon/` files) are excluded because the target consumes IVF
framing and Argon streams carry no redistribution license.

Both targets run in the daily nightly smoke (`dav1d-port` in
[m1-fuzz-smoke.yml](../.github/workflows/m1-fuzz-smoke.yml), 3,000 bounded
attempts each at 64 KiB max input) and in the weekly deep sustained campaign
(`dav1d-port` in [m1-fuzz-campaign.yml](../.github/workflows/m1-fuzz-campaign.yml),
30-minute ASan runs on Linux x86-64 and macOS ARM64 with `--cfg libavif_rs_asan`,
512 KiB max input, 2 GiB RSS cap, and `llvm-cov` source-coverage replay).

### Local ASan run, 2026-12-05

| | `dav1d` | `dav1d-mt` |
|---|---|---|
| Seed files (offline AVIF-derived IVF) | 12 (107 KB) | 12 (107 KB) |
| `-max_total_time` (s) | 60 (wall clock 61 s) | 60 (wall clock 61 s) |
| Executions | 7,238 (118/s) | 4,743 (77/s) |
| Coverage at `INITED` | `cov: 15382 ft: 24847` | `cov: 16352 ft: 27328` |
| Final coverage (`DONE`) | `cov: 22157 ft: 117591` | `cov: 21879 ft: 115530` |
| Retained corpus | 1,290 files, 15,939 KB | 1,292 files, ~20 MB |
| libFuzzer peak RSS (MB) | 429 | 452 |
| Slowest unit (s) | 0 | 0 |
| Crashes, leaks, timeouts, OOM, sanitizer reports | none | none |

Settings: macOS 27.2.1 arm64 (Apple M1 Ultra); `rustc 1.100.0-nightly
(5a2be9f5f 2026-09-06)`; cargo-fuzz 0.13.2; `--sanitizer address`,
`RUSTFLAGS="--cfg libavif_rs_asan"`; `-seed=1 -max_total_time=60
-max_len=524288 -timeout=10 -rss_limit_mb=2048 -print_final_stats=1`. The
driver unit tests (`DAV1D_FUZZ_SEEDS=... cargo test --locked --manifest-path
fuzz/Cargo.toml --lib -- --nocapture`) decoded all 12/12 seeds (24 pictures
total) in both single- and multi-threaded modes. This is a bounded 60-second
local smoke on the offline seeds without `dav1d-test-data` or `llvm-cov`
replay; sustained 30-minute hosted runs on Linux x86-64 and macOS ARM64 with
the full pinned `dav1d-test-data` corpus await the first scheduled or
dispatched campaign run.

## Local ASan smokes for multi-threaded and opt-in coverage (issue #499, 2026-12-11)

Bounded local AddressSanitizer smokes on macOS ARM64 (`nightly-2026-09-07`,
cargo-fuzz 0.13.2, `RUSTFLAGS=--cfg libavif_rs_asan` for root targets,
`-max_len=65536`) verifying the expanded harnesses without crashes,
`ProcessingErrorKind::Internal` errors, serial-vs-parallel mismatches, leaks, or
sanitizer findings:

| Target | Seeds | Runs (wall) | Coverage (`INITED` → `DONE`) | Retained corpus | Peak RSS | Findings |
| --- | ---: | ---: | --- | --- | ---: | --- |
| `transcode` (root) | 59 | 2,000 (12 s) | `cov: 78528 ft: 151166` → `cov: 86505 ft: 199247` | 431 files, 2,206 KB | 609 MB | none |
| `transcode_jxl_out` (root) | 72 | 1,000 (14 s) | `cov: 71370 ft: 166330` → `cov: 75405 ft: 192209` | 319 files, 1,101 KB | 497 MB | none |
| `jxl_decode` (root) | 373 | 1,000 (2 s) | `DONE cov: 23179 ft: 66908` | 379 files, 841 KB | 672 MB | none |
| `decode` (JPEG port) | 24 | 3,000 (116 s) | `cov: 6924 ft: 14877` → `cov: 7902 ft: 24021` | 723 files, 2,118 KB | 781 MB | none |
| `djxl` (JXL port) | 373 | 3,000 (7 s) | `cov: 22907 ft: 65622` → `cov: 23937 ft: 76562` | 688 files, 1,584 KB | 782 MB | none |

These are bounded local smokes, not a sustained hosted campaign; source coverage
was not measured, and the next scheduled or dispatched sustained campaign will
exercise these expanded paths on Linux x86-64 and macOS ARM64.

## WebP port targets

The workspace WebP port has ten cargo-fuzz targets in
[codecs/libwebp-rs/fuzz](../codecs/libwebp-rs/fuzz/README.md) (port
[ADR 0005](../codecs/libwebp-rs/docs/adr/0005-toolchain-and-unsafe-policy.md),
issue #500): a separate crate with its own workspace and lockfile, never a
dependency of the library, using only `libfuzzer-sys` besides `ferrisma-libwebp`.
The ten targets translate upstream libwebp's `tests/fuzzer/` suite:
`dec_fuzzer`, `simple_api_fuzzer`, `advanced_api_fuzzer`, `huffman_fuzzer`,
`enc_fuzzer`, `enc_dec_fuzzer`, `animdecoder_fuzzer`, `mux_demux_api_fuzzer`,
`animation_api_fuzzer`, and `animencoder_fuzzer`.

While the engine's `transcode` lanes reach WebP only through `webp-read` and
`webp-write` on single stills, these port targets exercise VP8/VP8L decoding
options, incremental decoding (`WebPIUpdate`/`WebPIAppend`), VP8L Huffman tree
parsing, encoding and lossless round-trip exactness, animation decoding and
encoding, and the mux/demux chunk and frame iterators. The encoder targets embed
upstream's `img_*.h` test pictures at compile time, so building all ten targets
requires the pinned `upstream/libwebp` submodule.

`codecs/libwebp-rs/fuzz/seed_corpus.py` collects WebP inputs up to 64 KiB from
`upstream/libwebp-test-data/*.webp` (127 files) and the engine's checked-in
`tests/fixtures/**/*.webp` (4 files, including `animated.webp`), framing each
seed to match the target's `arbitrary` input tuple: raw bytes for `dec_fuzzer`,
a 10-byte option prefix cycling across one-shot/incremental, cropping, scaling,
dithering, filtering, threading, and colorspace setups for `advanced_api_fuzzer`,
and both Demux (`0x00`) and Mux (`0x01`) 1-byte prefixes for
`mux_demux_api_fuzzer`.

In the daily nightly smoke (`webp-port` in
[m1-fuzz-smoke.yml](../.github/workflows/m1-fuzz-smoke.yml)), CI initializes
`upstream/libwebp` and `upstream/libwebp-test-data`, builds all ten targets with
`cargo fuzz build` (catching compilation rot across the entire crate), and runs
3,000 bounded attempts each of `dec_fuzzer`, `advanced_api_fuzzer`, and
`mux_demux_api_fuzzer` with `-max_len=65536 -timeout=5 -rss_limit_mb=1024` and
upstream's `fuzz.dict`. The sustained campaign has no lane for WebP yet.

### Local ASan smoke, 2026-12-11

| | `dec_fuzzer` | `advanced_api_fuzzer` | `mux_demux_api_fuzzer` |
|---|---|---|---|
| Seed files | 131 (118 retained at `INITED`, 1,115 KB) | 131 (124 retained at `INITED`, 1,176 KB) | 262 (23 retained at `INITED`, 22 KB) |
| Runs | 3,000 (6 s) | 3,000 (7 s) | 3,000 (<1 s) |
| Coverage at `INITED` | `cov: 4570 ft: 16352` | `cov: 5957 ft: 20136` | `cov: 783 ft: 1146` |
| Final coverage (`DONE`) | `cov: 4900 ft: 19869` | `cov: 6215 ft: 25460` | `cov: 925 ft: 1459` |
| Retained corpus | 395 files, 3,445 KB | 477 files, 3,992 KB | 89 files, 40 KB |
| libFuzzer peak RSS (MB) | 373 | 411 | 61 |
| Slowest unit (s) | 0 | 0 | 0 |
| Crashes, leaks, timeouts, OOM, sanitizer reports | none | none | none |

Settings: macOS arm64; `nightly-2026-09-07` from `rust-toolchain.toml`;
cargo-fuzz 0.13.2 (default ASan); all ten targets built via `cargo fuzz build`;
each smoke target run with `-runs=3000 -max_len=65536 -timeout=5
-rss_limit_mb=1024 -dict=upstream/libwebp/tests/fuzzer/fuzz.dict`. This is a
bounded local smoke, not a sustained campaign.
