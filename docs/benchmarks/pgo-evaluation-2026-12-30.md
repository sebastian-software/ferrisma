# Profile-guided optimization (PGO) evaluation for codec workloads

Controlled local AArch64 evaluation of LLVM profile-guided optimization (PGO)
on Ferrisma's `ferrisma` CLI (`--release --features cli`, stable Rust 1.100.1 /
LLVM 23.1.5) across all four codec families—JPEG, WebP (lossy and lossless),
JPEG XL (lossy and lossless), and AVIF (`dav1d` and `libaom`)—addressing the
open decision **"Use profile-guided optimization (PGO)?"** in issue #743.

## Decision and recommendation

- **Recommendation: Decline for `#743`, v1.0, and `crates.io` library builds;
  Defer for prebuilt release artifacts (`bindings/node` `.node` addons and any
  future prebuilt CLI binaries).**
- **Cross-build byte equality (consistent with ADR-0041): 100% preserved.**
  Across all 25 benchmark cases and 4 release builds (636 timed outputs, 736
  including warm-ups), every single output file was byte-identical across
  `default`, `lto` (fat LTO, `codegen-units=1`), `pgo-default`, and `pgo-lto`.
  (This verifies output invariance across Ferrisma's build configurations;
  ADR-0041's separate upstream-original oracle checks were not re-run here.)
- **Headline runtime result:**
  - **`pgo-default` vs. `default`:** Geometric-mean speedup of **−5.47%**
    across all 20 out-of-distribution (OOD) workloads (**−6.81%** across the 16
    non-JXL OOD workloads that actually received PGO profiles) and **−7.93%**
    across 5 in-distribution (ID) workloads. Gains concentrate in branch-heavy
    encoders and lossless WebP decode (**−23.6%** WebP lossless decode,
    **−15.9%** JPEG progressive encode, **−13.0%** WebP lossy `m=4` encode,
    **−7.0% to −7.4%** WebP lossless encode, **−5.5% to −8.7%** AVIF `libaom`
    encode/decode), while regressing JPEG decode (**+2.9%**), WebP lossy decode
    (**+1.5%** on 12 MP `dog`, **+5.3%** on 24 MP `bryce`), and 12–24 MP
    linear-light resize (`transform_us`, **+6.1% to +7.0%**).
  - **`pgo-lto` (CGU-matched fat LTO + PGO) vs. `lto`:** Geometric-mean
    **regression of +0.75%** across all 20 OOD workloads (**+0.89%** excluding
    JXL; **−1.09%** on the 5 ID workloads). While `pgo-lto` still sped up AVIF
    `libaom` (**−5.3% to −7.7%**) and JPEG progressive encode (**−2.9%** vs.
    `lto`), whole-program fat LTO combined with a skewed multi-codec profile
    regressed several lower-weight paths: **+19.6%** on 24 MP `bryce.webp`
    decode, **+12.4%** on 12 MP `dog-q75.webp` decode, **+7.8%** on JPEG
    baseline encode, and **+0.72% to +1.98%** on WebP lossy/lossless encode
    vs. plain `lto`.
- **Two blocking practical constraints discovered during the experiment:**
  1. **`ferrisma-libjxl` LLVM 23.1.5 compile-time blowup:** Unmodified
     workspace-wide `-Cprofile-generate` caused `ferrisma-libjxl` alone to
     exceed **15m 47s** (cancelled; baseline without PGO is **1m 46s**) on a
     20-core Apple M1 Ultra. Reducing `ferrisma-libjxl` to `opt-level=1`,
     `opt-level=s`, `cgu=64`, `--disable-preinline`, or `-disable-vp=true` did
     not resolve the blowup. Compiling `ferrisma-libjxl` at `opt-level=0` for
     `pgo-gen` completed in `12.88s`, but recorded 423.8M un-inlined SIMD/slice
     counts that caused `-Cprofile-use` at `opt-level=3` to exceed **6m 57s**
     (cancelled). Completing the benchmark required a custom `RUSTC_WRAPPER`
     excluding `ferrisma-libjxl` from `-Cprofile-*`.
  2. **Distribution mismatch (`crates.io` vs. prebuilds):** Ferrisma's primary
     published distribution is 17 source crates on `crates.io`
     ([publish.yml](../../.github/workflows/publish.yml),
     [publishing.md](../publishing.md)), where PGO cannot be shipped. The
     source-level hot spots that PGO improved (bounds checks, cold panic
     outlining, and inlining in `ferrisma-libwebp`, `ferrisma-jpeg-enc`, and
     `ferrisma-libaom`—see
     [webp-arm-profiling-2026-12-29.md](webp-arm-profiling-2026-12-29.md)) can
     be fixed directly in Rust so **every** consumer (`crates.io`, `cargo
     install`, and Node.js prebuilds) benefits without PGO's build-time,
     profile-skew, or reproducibility costs.

### Re-evaluation triggers

Revisit PGO **only for prebuilt release binaries** (`@ferrisma/*` Node.js
prebuilds or future GitHub Release CLI binaries) when all three conditions hold:

1. Source-level codegen hot spots in `ferrisma-libwebp` (#744),
   `ferrisma-jpeg-enc`, and `ferrisma-libaom` have landed and been re-measured.
2. `ferrisma-libjxl` compiles cleanly under unmodified `-Cprofile-generate` and
   `-Cprofile-use` without requiring a `RUSTC_WRAPPER` workaround (after either
   function splitting in `libjxl-rs` or a future LLVM fix).
3. Prebuilt artifacts become a primary release channel and a balanced
   multi-codec profile (or PGSO-disabled / thin-LTO PGO configuration, e.g.
   `-Cllvm-args=-pgso=false`) is verified on both AArch64 and x86-64 to improve
   or match non-PGO LTO without double-digit decoder regressions.

## Where PGO can and cannot apply in Ferrisma

| Distribution channel | Current mechanism | Can ship PGO? | Key constraints |
| --- | --- | --- | --- |
| `crates.io` library crates (17 crates: `ferrisma`, `ferrisma-libaom`, `ferrisma-dav1d`, `ferrisma-libwebp`, `ferrisma-libjxl`, `ferrisma-libjpeg-turbo`, `ferrisma-jpeg-enc`, `ferrisma-png`, `ferrisma-kernels`, etc.) | Source tarballs published by [publish.yml](../../.github/workflows/publish.yml) | **No** | Cargo ignores dependency `[profile.*]` settings and builds from source with the consumer's `RUSTFLAGS` and toolchain. `.profdata` files are coupled to LLVM major version (stable 1.100.1 uses LLVM 23.1.5; downstream Rust 1.99+ users span multiple LLVM releases), target ISA, and `codegen-units`. |
| CLI via `cargo install --locked --features cli ferrisma` | Built from source on the user's machine ([getting-started.md](../getting-started.md)) | **No** | Same as `crates.io`. Users who want extra throughput can opt into `lto = "fat"` and `codegen-units = 1` (already documented in `README.md`) or run their own workload-specific PGO. |
| Node.js N-API prebuilds (`bindings/node`, 6 targets: `darwin-arm64`, `linux-x64-gnu`, `linux-arm64-gnu`, `linux-x64-musl`, `linux-arm64-musl`, `win32-x64-msvc`) | Built natively in [node-prebuilds.yml](../../.github/workflows/node-prebuilds.yml) (`lto = "thin"`, `codegen-units = 1`, `strip = "symbols"` in [bindings/node/Cargo.toml](../../bindings/node/Cargo.toml)) | **Yes (in CI)** | All 6 current matrix legs run on native hosts (including Alpine Docker containers on native `x64`/`arm64` runners for musl), so native profile execution is possible today, but any future cross-compiled target (such as `win32-arm64` on x64) would break native profiling. Requires installing `llvm-tools` (`llvm-profdata`) on every leg, maintaining a Node.js training harness per platform, and running CGU-matched two-pass builds inside the workflow's 45-minute job timeout (for reference, the CLI builds measured below took `2.36×` vs. `default` for `pgo-default` and `1.58×` vs. `lto` / `3.99×` vs. `default` for fat-LTO `pgo-lto`; `bindings/node`'s `lto = "thin"` profile was not timed directly), and introduces non-reproducible binary output across rebuilds. |
| Prebuilt standalone CLI binaries | Not currently published | **Yes (if added later)** | Same native-runner, two-pass CI, and multi-codec profile-skew trade-offs as Node.js prebuilds. |

## Environment and method

| Item | Value |
| --- | --- |
| Ferrisma revision | `37516205` (`375162056a62ccc40844db16cce33a4245dc6c78`) |
| Host | Apple M1 Ultra (20 cores: 16 P + 4 E, 64 GiB RAM), macOS 27.3.1 (`arm64`) |
| Rust toolchain | `rustc 1.100.1 (20ddd0171 2026-11-25)`, LLVM 23.1.5 (`stable-aarch64-apple-darwin`) |
| Profile merger | Stable toolchain `llvm-profdata` (`LLVM version 23.1.5-rust-1.100.1-stable`) |
| Feature set | `cargo build --release --locked --features cli --bin ferrisma` |
| Runner | [run_interleaved.py](../../scripts/bench/ci-perf/run_interleaved.py), fresh process per sample, alternating forward/reverse order, `LC_ALL=C`, 1 warm-up + 5 or 7 timed repetitions |
| Host load | 1-minute load average `2.5–8.6` across the 20 cores during timed runs |

Toolchain note: `rust-toolchain.toml` pins `nightly-2026-09-07` (`profile = "minimal"`,
components `rustfmt` and `clippy`, without `llvm-tools-preview`), and Xcode's
`xcrun llvm-profdata` is Apple LLVM 21.0.0 (incompatible with LLVM 23 `.profraw`
files). All four builds therefore used Ferrisma's production release toolchain,
stable Rust 1.100.1 (`RUSTUP_TOOLCHAIN=stable`), whose installed `llvm-profdata`
matches `rustc`'s LLVM 23.1.5 exactly.

### Four compared builds

Every build compiled into its own clean `CARGO_TARGET_DIR` under
`/tmp/ferrisma-pgo-eval/` sequentially (uncontended CPU for build-time
measurements):

1. **`default`**: Cargo release defaults (`opt-level=3`, `lto=false`,
   `codegen-units=16`, `panic=unwind`).
2. **`lto`**: `CARGO_PROFILE_RELEASE_LTO=fat`,
   `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`.
3. **`pgo-default`**: `default` release profile with
   `RUSTFLAGS="-Cprofile-use=<merged-cgu16.profdata>"`, trained from a
   `cgu=16` instrumented build (`pgo-gen`).
4. **`pgo-lto`**: `lto` (`fat`, `cgu=1`) profile with
   `RUSTFLAGS="-Cprofile-use=<merged-cgu1.profdata>"`, trained from a matched
   `cgu=1` instrumented build (`pgo-gen-cgu1`).

Both PGO pipelines used a `RUSTC_WRAPPER` that stripped `-Cprofile-generate=*`
and `-Cprofile-use=*` **only** for `--crate-name jxl` (`ferrisma-libjxl`) while
leaving `ferrisma-libjxl` at full `opt-level=3` and applying full `opt-level=3`
IR PGO to all 28 remaining crates (`ferrisma`, `ferrisma-kernels`,
`ferrisma-libjpeg-turbo`, `ferrisma-jpeg-enc`, `ferrisma-libwebp`,
`ferrisma-sharpyuv`, `ferrisma-libaom`, `ferrisma-dav1d`,
`ferrisma-dav1d-kernels`, `ferrisma-libavif`, `ferrisma-avif-read`,
`ferrisma-avif-write`, `ferrisma-jxl-decoder`, `ferrisma-jxl-encoder`,
`ferrisma-png`, `moxcms`, `ferrisma-simd`, `zlib-rs`, `flate2`, `fdeflate`,
etc.).

## Build time, binary size, and tooling friction

### Clean build times and binary sizes

| Build | Wall time | User CPU | Total pipeline wall | Raw binary | Stripped (`strip`) | vs. `default` stripped |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `default` (`cgu=16`) | 108.53 s | 527.31 s | 108.53 s (1.00×) | 21.19 MiB | 19.05 MiB | 0.0% |
| `lto` (`fat`, `cgu=1`) | 275.09 s | 380.57 s | 275.09 s (2.53×) | 17.24 MiB | 15.89 MiB | −16.6% |
| `pgo-gen` (`cgu=16`, `jxl` excluded) | 131.99 s | 579.55 s | — | 30.41 MiB | 27.53 MiB | +44.5% |
| `pgo-default` (`cgu=16`, 0 warnings) | 117.95 s | 525.41 s | **255.59 s (2.36×)**\* | 20.37 MiB | 17.99 MiB | −5.6% |
| `pgo-gen-cgu1` (`cgu=1`, `jxl` excluded) | 169.01 s | 382.05 s | — | 24.48 MiB | 22.79 MiB | +19.6% |
| `pgo-lto` (`fat`, `cgu=1`, 0 warnings) | 259.99 s | 364.58 s | **433.31 s (3.99× vs. `default`; 1.58× vs. `lto`)**\* | 16.37 MiB | 15.21 MiB | −20.1% (−4.3% vs. `lto`) |

\* Total PGO pipeline wall time = instrumented build + 25-case training run
(`5.48s` for `cgu=16`; `4.17s` for `cgu=1`) + `llvm-profdata merge` (`0.17s` /
`0.14s`) + profile-guided build.

### Measured tooling and compiler friction

1. **`ferrisma-libjxl` LLVM 23.1.5 instrumentation blowup:**
   Without PGO, `ferrisma-libjxl` alone compiles in **106.44 s** (98% of the
   `108.53 s` critical path of the default workspace build). Under
   `-Cprofile-generate` (LLVM 23.1.5), `ferrisma-libjxl` hit severe compile-time
   degradation across every tested optimization setting except `opt-level=0`:

   | `ferrisma-libjxl` test configuration | Outcome |
   | --- | --- |
   | Default `opt-level=3`, no PGO | Finished in **106.44 s** (`user 277.35 s`) |
   | `-Cprofile-generate`, `opt-level=3`, `cgu=16` | Still running at **15m 47s** (cancelled) |
   | `-Cprofile-generate`, `opt-level=3`, `cgu=64` | Exceeded **120 s** cap (timed out) |
   | `-Cprofile-generate`, `opt-level=3`, `-Cllvm-args=--disable-preinline` | Exceeded **180 s** cap (timed out) |
   | `-Cprofile-generate`, `opt-level=3`, `-Cllvm-args=-disable-vp=true` | Exceeded **60 s** cap (timed out) |
   | `-Cprofile-generate`, `opt-level=1` | Still running at **155 s** (cancelled) |
   | `-Cprofile-generate`, `opt-level=s` | Exceeded **60 s** cap (timed out) |
   | `-Cprofile-generate`, `opt-level=0` | Finished in **12.88 s** (`user 22.33 s`) |
   | `-Cprofile-use`, `opt-level=3` (using `opt-level=0` `jxl` profile) | Still running at **6m 57s** (cancelled); top 20 profile functions were all un-inlined `jxl` slice/SIMD helpers (up to 423.8M counts), triggering aggressive inlining blowup |

   When `opt-level=0` was used for `ferrisma-libjxl`, the instrumented training
   runs also flooded stderr with `LLVM Profile Warning: Unable to track new
   values: Running out of static counters`. Excluding `jxl` cleanly via
   `RUSTC_WRAPPER` eliminated both the blowup and every runtime counter warning.

2. **`codegen-units` coupling between instrumentation and final builds:**
   Applying the `cgu=16` profile (`merged-clean.profdata`) directly to the
   `cgu=1` fat-LTO build triggered **303 CFG hash-mismatch warnings** in
   `ferrisma-libaom`, discarding profile counts in hot AV1 encoder functions
   including `ferrisma_av1_update_and_record_txb_context` (8.54M counts
   discarded), `ferrisma_av1_write_coeffs_txb` (7.23M),
   `ferrisma_av1_txfm_rd_in_plane` (796K), and
   `ferrisma_av1_sum_intra_stats` (654K). Building a separate `cgu=1`
   instrumented binary (`pgo-gen-cgu1`, `169.01 s`) eliminated all 303 warnings.

3. **Build reproducibility and determinism:**
   Every image output remained 100% bit-identical across builds, but PGO makes
   the **compiled binary itself** sensitive to profile noise (multi-threaded
   counter races in `pgo-gen`, training corpus selection, and LLVM minor
   versions). In addition, omitting `LLVM_PROFILE_FILE=".../run-%p-%m.profraw"`
   causes all training invocations to write into a single default `.profraw`
   file; explicit per-process files (`25` distinct `.profraw` files) were used
   for both clean profiles (`16,336` functions / `198,427` blocks / `3.30B`
   counts for `cgu=16`; `11,124` functions / `175,631` blocks / `2.71B` counts
   for `cgu=1`).

## Training corpus vs. evaluation corpus

All source files come from the repository or its pinned Git submodules
(`codecs/libwebp-rs/upstream/libwebp-test-data` and
`codecs/libjxl-rs/upstream/libjxl` with its nested `testdata`,
`third_party/sjpeg`, and `third_party/brotli` submodules). Derived multi-format
inputs were generated once deterministically with the `default` `ferrisma`
binary.

### Training corpus (25 invocations across all 4 codec families + PNG, alpha, ICC)

Seven repository/submodule sources (distinct from the OOD evaluation images):

- `codecs/libjxl-rs/tests/data/decode-test/flower.png.im_q85_420.jpg` (2268×1512, 3.43 MP photo; also evaluated in-distribution)
- `codecs/libjxl-rs/upstream/libjxl/third_party/sjpeg/tests/testdata/source3.jpg` (1600×1200, 1.92 MP photo with ICC; also evaluated in-distribution)
- `codecs/libjxl-rs/upstream/libjxl/testdata/external/wesaturate/500px/cvo9xd_keong_macan_srgb8.png` (500×500, ICC)
- `codecs/libjxl-rs/upstream/libjxl/testdata/external/wesaturate/500px/tmshre_riaphotographs_alpha.png` (500×500, RGBA + ICC)
- `codecs/libjxl-rs/upstream/libjxl/testdata/external/wesaturate/500px/u76c0g_bliznaca_srgb8.png` (500×500, ICC)
- `codecs/libavif-rs/upstream/libavif/tests/data/paris_icc_exif_xmp.png` (403×302, ICC + EXIF + XMP)
- `codecs/libjxl-rs/upstream/libjxl/testdata/jxl/splines.png` (2048×2048, synthetic graphic)

The 25 training invocations covered: JPEG decode; JPEG baseline and progressive
encode; WebP lossy (`m=0/4/6`) and lossless (`level=4`) decode and encode;
JPEG XL lossy (`d=1.0`) and lossless decode and encode; AVIF decode (`dav1d`
default and `libaom` selectable) and encode (`s=6` 4:2:0 and `s=8` 4:4:4);
PNG decode/encode; RGBA alpha; ICC conversion; and both single-threaded (`1T`)
and multi-threaded (`4T`) runs.

### Profile count distribution in `merged-cgu1.profdata`

Grouping `llvm-profdata show --all-functions --counts` by symbol-name prefixes
shows that profile block counts concentrated heavily in a few large codec
buckets (note that `libaom` and `webp-lossless` buckets combine encode and
decode symbols, `webp-lossy-enc` groups all non-`dec`, non-`vp8l`/`lossless`
symbols in `ferrisma-libwebp`, and `ferrisma-libjxl` was excluded from
instrumentation):

| Component bucket | Functions | Executed | Share of total block counts | Max block count |
| --- | ---: | ---: | ---: | ---: |
| `libaom` (AVIF encode + `libaom` decode) | 4,151 | 697 | **21.99%** | 34,768,816 |
| `webp-lossless` (VP8L encode + decode) | 207 | 142 | **21.11%** | 72,777,408 |
| `webp-lossy-enc` (remaining `ferrisma-libwebp` symbols) | 600 | 297 | **20.59%** | 22,908,366 |
| `ferrisma-kernels` | 83 | 21 | **10.57%** | 83,958,208 |
| `ferrisma` engine | 1,566 | 420 | **10.35%** | 54,603,688 |
| `jpeg-enc` (`ferrisma-jpeg-enc`) | 52 | 39 | 4.66% | 6,522,624 |
| `other` (std/alloc/shared) | 1,804 | 359 | 3.59% | 7,488,000 |
| `png` (`ferrisma-png`/`zlib-rs`/`fdeflate`) | 148 | 80 | 2.83% | 16,917,332 |
| `jpeg-dec` (`ferrisma-libjpeg-turbo`) | 752 | 299 | **1.58%** | 8,111,970 |
| `webp-lossy-dec` (VP8 decode) | 282 | 146 | **1.57%** | 3,501,350 |
| `dav1d` (AVIF decode) | 865 | 106 | **1.11%** | 2,971,648 |
| `moxcms` (ICC) | 614 | 68 | **0.05%** | 540,672 |

In `merged-cgu1.profdata` (`175,631` total blocks), just `3,731` blocks
(`2.12%`, count `>= 21,892`) accounted for **99%** of all counts. The top three
codec buckets (`libaom`, `webp-lossless`, and `webp-lossy-enc`) summed to
**63.69%** of total recorded block counts, whereas the three decoder-specific
buckets (`jpeg-dec`, `webp-lossy-dec`, and `dav1d`) summed to **4.26%**. Because
`libaom` and `webp-lossless` mix encode and decode paths (and `ferrisma-libjxl`
was uninstrumented), these totals measure bucket-level count concentration
rather than a strict encoder-versus-decoder split.

### Evaluation corpus (20 OOD + 5 ID cases)

- **Out-of-distribution (OOD, never seen during PGO training):**
  - `dog`: `codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg`
    (4032×3024 stored / 3024×4032 upright EXIF 6, 12.19 MP, sRGB ICC) plus
    derived WebP lossy (12.19 MP), WebP lossless (1.92 MP), JXL lossy (4.92 MP),
    JXL lossless (1.92 MP), and AVIF (4.92 MP) files.
  - `bryce`: `codecs/libwebp-rs/upstream/libwebp-test-data/bryce.webp`
    (11158×2156, 24.06 MP panoramic WebP photo).
  - `enwik9_diff`: `codecs/libjxl-rs/upstream/libjxl/third_party/brotli/research/img/enwik9_diff.png`
    (3000×1200, 3.60 MP non-photographic graphic for domain-shift testing).
- **In-distribution (ID, seen during PGO training):**
  - `flower` (`2268×1512`) JPEG→WebP `m=4`, JPEG→JPEG progressive, JPEG→AVIF `s=6`,
    and AVIF `dav1d` decode; plus `source3` (`1600×1200`) JPEG→WebP lossless.

## Interleaved benchmark results

### Focused stage medians (`decode_us`, `encode_us`, or multi-threaded `total_us`)

Every row compares the focused CLI report stage median (ms) across all four
builds (`warmups=1`, `reps=7` or `5`). Negative percentages mean faster;
positive percentages mean slower.

| Case | Split | Stage | `default` | `lto` (vs. `default`) | `pgo-default` (vs. `default`) | `pgo-lto` (vs. `default`) | `pgo-lto` vs. `lto` | Exact |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| `ood-jpeg-dec-dog` | OOD | `decode_us` | 49.64 ms | 50.04 ms (+0.81%) | 51.09 ms (+2.90%) | 50.19 ms (+1.10%) | +0.29% | yes |
| `ood-jpeg-enc-base` | OOD | `encode_us` | 59.27 ms | 57.25 ms (−3.41%) | 57.76 ms (−2.54%) | 61.71 ms (+4.13%) | **+7.80%** | yes |
| `ood-jpeg-enc-prog` | OOD | `encode_us` | 144.88 ms | 129.27 ms (−10.78%) | **121.84 ms (−15.90%)** | 125.50 ms (−13.38%) | −2.92% | yes |
| `ood-webp-lossy-dec` | OOD | `decode_us` | 89.08 ms | 87.70 ms (−1.55%) | 90.44 ms (+1.53%) | 98.56 ms (+10.64%) | **+12.38%** | yes |
| `ood-webp-ll-dec` | OOD | `decode_us` | 58.15 ms | 58.33 ms (+0.31%) | **44.44 ms (−23.57%)** | 57.88 ms (−0.48%) | −0.78% | yes |
| `ood-webp-bryce-dec` | OOD | `decode_us` | 266.88 ms | 266.54 ms (−0.13%) | 280.92 ms (+5.26%) | 318.73 ms (+19.43%) | **+19.58%** | yes |
| `ood-webp-lossy-enc-m4` | OOD | `encode_us` | 378.36 ms | 357.82 ms (−5.43%) | **329.29 ms (−12.97%)** | 364.09 ms (−3.77%) | +1.75% | yes |
| `ood-webp-lossy-enc-m6` | OOD | `encode_us` | 291.42 ms | 279.32 ms (−4.15%) | **273.48 ms (−6.16%)** | 283.40 ms (−2.75%) | +1.46% | yes |
| `ood-webp-ll-enc-dog` | OOD | `encode_us` | 608.69 ms | 599.88 ms (−1.45%) | **563.59 ms (−7.41%)** | 611.75 ms (+0.50%) | +1.98% | yes |
| `ood-webp-ll-enc-graphic` | OOD | `encode_us` | 268.54 ms | 265.51 ms (−1.13%) | **249.75 ms (−7.00%)** | 267.43 ms (−0.41%) | +0.72% | yes |
| `ood-jxl-lossy-dec`\* | OOD | `decode_us` | 105.93 ms | 104.73 ms (−1.14%) | 105.96 ms (+0.02%) | 105.26 ms (−0.63%) | +0.51% | yes |
| `ood-jxl-ll-dec`\* | OOD | `decode_us` | 73.86 ms | 74.22 ms (+0.49%) | 74.39 ms (+0.73%) | 74.57 ms (+0.97%) | +0.48% | yes |
| `ood-jxl-lossy-enc`\* | OOD | `encode_us` | 384.92 ms | 384.69 ms (−0.06%) | 381.42 ms (−0.91%) | 386.43 ms (+0.39%) | +0.45% | yes |
| `ood-jxl-ll-enc`\* | OOD | `encode_us` | 101.70 ms | 99.81 ms (−1.86%) | 102.24 ms (+0.53%) | 99.22 ms (−2.44%) | −0.60% | yes |
| `ood-avif-dav1d-dec` | OOD | `decode_us` | 43.75 ms | 43.66 ms (−0.19%) | 42.79 ms (−2.20%) | 43.70 ms (−0.11%) | +0.08% | yes |
| `ood-avif-aom-dec` | OOD | `decode_us` | 74.31 ms | 74.00 ms (−0.42%) | **67.92 ms (−8.59%)** | 68.45 ms (−7.88%) | −7.49% | yes |
| `ood-avif-aom-enc-s6` | OOD | `encode_us` | 454.89 ms | 449.43 ms (−1.20%) | 429.78 ms (−5.52%) | **425.71 ms (−6.42%)** | −5.28% | yes |
| `ood-avif-aom-enc-s8` | OOD | `encode_us` | 350.59 ms | 352.61 ms (+0.58%) | **320.04 ms (−8.71%)** | 325.54 ms (−7.14%) | −7.68% | yes |
| `ood-mt-avif-s6` (4T) | OOD | `total_us` | 311.45 ms | 313.45 ms (+0.64%) | 299.22 ms (−3.93%) | **296.10 ms (−4.93%)** | −5.53% | yes |
| `ood-mt-webp-m4` (4T/2T) | OOD | `total_us` | 390.71 ms | 372.28 ms (−4.72%) | **352.22 ms (−9.85%)** | 377.69 ms (−3.33%) | +1.45% | yes |
| `id-jpeg-to-webp-m4` | ID | `encode_us` | 129.85 ms | 123.34 ms (−5.01%) | **115.08 ms (−11.37%)** | 126.52 ms (−2.57%) | +2.58% | yes |
| `id-jpeg-to-jpeg-prog` | ID | `encode_us` | 50.34 ms | 45.05 ms (−10.52%) | **42.77 ms (−15.05%)** | 43.40 ms (−13.78%) | −3.65% | yes |
| `id-jpeg-to-avif-s6` | ID | `encode_us` | 288.18 ms | 291.45 ms (+1.13%) | **274.38 ms (−4.79%)** | 274.66 ms (−4.69%) | −5.76% | yes |
| `id-avif-dav1d-dec` | ID | `decode_us` | 29.41 ms | 29.53 ms (+0.39%) | 29.11 ms (−1.02%) | 29.61 ms (+0.68%) | +0.29% | yes |
| `id-webp-ll-enc` | ID | `encode_us` | 307.58 ms | 302.28 ms (−1.72%) | **286.75 ms (−6.77%)** | 306.33 ms (−0.41%) | +1.34% | yes |

\* `ferrisma-libjxl` was excluded from `-Cprofile-*` via `RUSTC_WRAPPER` due to
the LLVM compile-time blowup; JXL rows therefore reflect LTO on
`ferrisma-libjxl` plus PGO on the engine and `ferrisma-jxl-{decoder,encoder}`
adapters only.

### Geometric-mean summary

| Subset | `lto` vs. `default` | `pgo-default` vs. `default` | `pgo-lto` vs. `default` | `pgo-lto` vs. `lto` |
| --- | ---: | ---: | ---: | ---: |
| All 20 OOD workloads | −1.78% | **−5.47%** | −1.04% | **+0.75%** |
| 16 non-JXL OOD workloads (PGO-active codecs) | −2.06% | **−6.81%** | −1.19% | **+0.89%** |
| 5 ID workloads (seen during training) | −3.24% | **−7.93%** | −4.30% | −1.09% |

### Engine transform stage (`transform_us`) on 12 MP and 24 MP downscales

| Case | `default` | `lto` (vs. `default`) | `pgo-default` (vs. `default`) | `pgo-lto` (vs. `default`) |
| --- | ---: | ---: | ---: | ---: |
| `ood-jpeg-dec-dog` (12 MP → 1200×1600) | 43.76 ms | 42.98 ms (−1.77%) | 46.42 ms (+6.10%) | 43.41 ms (−0.78%) |
| `ood-jpeg-enc-base` (12 MP → 1920×2560) | 62.35 ms | 60.62 ms (−2.78%) | 62.21 ms (−0.23%) | 61.28 ms (−1.72%) |
| `ood-webp-lossy-enc-m4` (12 MP → 1920×2560) | 61.81 ms | 60.47 ms (−2.16%) | 61.80 ms (−0.01%) | 59.61 ms (−3.56%) |
| `ood-webp-lossy-dec` (12 MP → 1200×1600) | 43.40 ms | 43.25 ms (−0.34%) | 46.45 ms (+7.03%) | 43.55 ms (+0.34%) |
| `ood-webp-bryce-dec` (24 MP → 1920×371) | 59.17 ms | 59.04 ms (−0.22%) | 63.30 ms (+6.97%) | 59.13 ms (−0.06%) |

### End-to-end `total_us` (median, min–max) and peak RSS

Peak RSS stayed close across all four builds—within `<= 1.9 MiB` on 22 of 25
workloads and up to `2.8–3.5 MiB` on the three largest-spread rows
(`ood-jxl-lossy-enc` at `3.5 MiB`, `ood-mt-avif-s6` at `3.0 MiB`, and
`ood-jxl-ll-enc` at `2.8 MiB`)—with no consistent RSS reduction or increase
attributable to PGO.

| Case | `default` ms (min–max) | `lto` ms (min–max) | `pgo-default` ms (min–max) | `pgo-lto` ms (min–max) | Peak RSS def/lto/pgo-def/pgo-lto (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `ood-jpeg-dec-dog` | 138.5 (137.3–139.8) | 136.0 (135.1–139.0) | 139.0 (136.9–139.7) | 137.5 (136.8–138.7) | 53.2 / 52.9 / 52.7 / 53.3 |
| `ood-jpeg-enc-base` | 175.8 (173.9–177.2) | 172.0 (171.5–172.9) | 174.9 (173.3–175.7) | 177.2 (175.8–178.1) | 59.4 / 58.5 / 58.3 / 58.8 |
| `ood-jpeg-enc-prog` | 258.7 (256.9–259.3) | 242.4 (240.7–243.0) | 237.6 (236.4–238.3) | 238.9 (238.2–239.6) | 58.5 / 58.5 / 58.2 / 58.7 |
| `ood-webp-lossy-dec` | 176.1 (175.7–176.8) | 173.7 (173.0–175.1) | 177.0 (176.0–177.9) | 185.0 (184.4–186.1) | 49.5 / 49.4 / 49.3 / 49.4 |
| `ood-webp-ll-dec` | 90.1 (89.6–90.8) | 89.8 (89.0–89.9) | 74.7 (74.6–75.3) | 89.4 (88.2–89.7) | 23.4 / 23.3 / 23.2 / 23.3 |
| `ood-webp-bryce-dec` | 355.6 (354.6–356.9) | 354.8 (354.2–357.2) | 372.2 (370.9–374.2) | 407.3 (406.7–409.0) | 81.2 / 81.1 / 81.1 / 81.1 |
| `ood-webp-lossy-enc-m4` | 493.1 (478.5–500.5) | 471.4 (454.4–474.0) | 444.2 (434.9–448.5) | 475.7 (460.2–479.5) | 70.8 / 70.7 / 70.6 / 70.9 |
| `ood-webp-lossy-enc-m6` | 386.0 (382.9–397.1) | 375.4 (371.3–377.9) | 372.8 (369.4–375.7) | 379.1 (375.6–380.8) | 54.7 / 54.5 / 54.4 / 54.6 |
| `ood-webp-ll-enc-dog` | 703.7 (697.2–706.7) | 695.1 (688.1–702.4) | 664.9 (660.6–672.7) | 709.0 (699.7–721.2) | 117.5 / 117.4 / 117.3 / 117.5 |
| `ood-webp-ll-enc-graphic` | 321.7 (318.9–322.0) | 317.5 (313.4–319.9) | 303.5 (299.8–304.9) | 320.1 (317.2–321.6) | 53.6 / 52.5 / 53.6 / 53.4 |
| `ood-jxl-lossy-dec` | 174.4 (172.4–175.3) | 171.0 (167.3–173.5) | 170.2 (167.2–172.0) | 171.3 (169.8–173.3) | 88.4 / 87.4 / 88.2 / 87.0 |
| `ood-jxl-ll-dec` | 107.5 (106.8–112.7) | 106.7 (106.0–108.9) | 106.3 (103.8–106.9) | 108.2 (106.9–109.6) | 37.0 / 36.7 / 37.1 / 37.4 |
| `ood-jxl-lossy-enc` | 480.5 (466.8–481.6) | 481.8 (475.0–486.4) | 480.6 (477.4–484.5) | 481.9 (477.5–488.5) | 197.6 / 196.9 / 200.1 / 196.6 |
| `ood-jxl-ll-enc` | 197.7 (195.6–201.4) | 197.2 (192.4–200.3) | 201.7 (198.1–203.9) | 196.1 (192.6–197.4) | 140.3 / 141.2 / 143.1 / 142.6 |
| `ood-avif-dav1d-dec` | 111.9 (111.0–112.6) | 110.5 (109.3–112.0) | 107.6 (106.6–108.6) | 110.6 (109.0–111.1) | 38.5 / 38.3 / 38.0 / 38.2 |
| `ood-avif-aom-dec` | 142.2 (140.6–145.2) | 140.8 (139.2–143.5) | 132.3 (129.1–133.8) | 135.9 (132.9–139.0) | 94.6 / 94.1 / 93.8 / 94.2 |
| `ood-avif-aom-enc-s6` | 550.8 (547.4–554.3) | 547.5 (543.3–550.7) | 531.3 (513.6–536.6) | 519.5 (518.2–528.1) | 79.8 / 79.4 / 78.4 / 78.9 |
| `ood-avif-aom-enc-s8` | 464.7 (457.4–467.7) | 465.3 (461.2–472.0) | 434.6 (432.1–438.3) | 439.4 (433.4–443.9) | 97.5 / 96.8 / 95.6 / 95.8 |
| `ood-mt-avif-s6` | 311.5 (307.1–316.3) | 313.5 (312.4–317.6) | 299.2 (292.7–304.2) | 296.1 (288.7–300.5) | 110.7 / 113.0 / 110.1 / 110.0 |
| `ood-mt-webp-m4` | 390.7 (386.1–408.3) | 372.3 (366.7–377.2) | 352.2 (342.7–354.9) | 377.7 (371.7–380.3) | 80.9 / 79.0 / 80.1 / 79.2 |
| `id-jpeg-to-webp-m4` | 157.4 (153.2–163.6) | 150.4 (146.5–152.8) | 142.3 (141.7–144.3) | 153.6 (149.5–154.5) | 15.1 / 15.0 / 14.8 / 15.0 |
| `id-jpeg-to-jpeg-prog` | 78.3 (75.4–78.7) | 72.3 (69.8–73.2) | 70.8 (70.0–72.2) | 70.8 (70.3–71.6) | 10.3 / 10.3 / 10.0 / 10.4 |
| `id-jpeg-to-avif-s6` | 311.4 (309.1–318.3) | 314.7 (311.8–319.4) | 298.6 (296.7–298.8) | 298.2 (290.3–303.0) | 37.8 / 37.5 / 36.7 / 37.0 |
| `id-avif-dav1d-dec` | 66.2 (65.0–68.3) | 66.0 (64.9–68.8) | 65.3 (63.2–65.8) | 66.9 (65.5–67.7) | 27.3 / 26.8 / 26.7 / 27.0 |
| `id-webp-ll-enc` | 328.4 (324.3–330.4) | 323.2 (319.4–326.5) | 308.3 (305.7–312.3) | 326.9 (324.6–328.9) | 60.5 / 60.4 / 60.2 / 60.2 |

## Analysis: why `pgo-default` wins where it does, and why `pgo-lto` regresses

1. **Encoder gains generalize well from training to OOD images—and reveal
   source-fixable codegen gaps.**
   In `pgo-default`, the OOD encoder gains closely track the ID gains: WebP
   lossy `m=4` improved **−12.97%** OOD (`dog`) vs. **−11.37%** ID (`flower`);
   JPEG progressive encode improved **−15.90%** OOD vs. **−15.05%** ID; WebP
   lossless encode improved **−7.41%** OOD photo (`dog`) and **−7.00%** OOD
   non-photographic graphic (`enwik9_diff`) vs. **−6.77%** ID (`source3`); and
   AVIF `libaom` `s=6` improved **−5.52%** OOD vs. **−4.79%** ID. These are
   classic branch-layout, cold-panic-outlining, and hot-inlining wins in large
   Rust state machines (`ferrisma-libwebp`, `ferrisma-jpeg-enc`,
   `ferrisma-libaom`). In `ferrisma-libwebp`, the exact source causes—missing
   `#[inline]` on `add4x4_neon`, repeated per-block slice bounds checks in
   `quantize_block_neon` and `add4x4_neon`, and repeated atomic CPU feature
   queries in `vp8_set_residual_coeffs`—are already documented in
   [webp-arm-profiling-2026-12-29.md](webp-arm-profiling-2026-12-29.md). Fixing
   them in Rust improves every user's build permanently.
2. **SIMD-bound decoders gain little from PGO and sit in low-weight profile
   buckets.**
   `ferrisma-dav1d` (`−2.2%` OOD, `−1.0%` ID) and `ferrisma-libjpeg-turbo`
   (`+2.9%` OOD) spend most of their time inside tight SIMD loops with
   predictable branch structure. In `merged-cgu1.profdata`, the three
   decoder-specific buckets (`jpeg-dec`, `webp-lossy-dec`, and `dav1d`)
   received `4.26%` of total block counts combined, versus `63.69%` across the
   top three buckets (`libaom`, `webp-lossless`, and `webp-lossy-enc`), and
   `2.12%` of blocks (`count >= 21,892`) made up 99% of all recorded counts.
3. **Fat LTO + PGO regressed several lower-weight paths (PGSO/inlining
   hypothesis, not isolated).**
   When `pgo-lto` merged all 29 crates into one fat-LTO module under that
   skewed whole-program profile, the stripped binary shrank by a further `4.3%`
   (`15.89 → 15.21 MiB`), `libaom` (the single largest bucket at `21.99%`) kept
   its gains, and several lower-weight paths regressed sharply relative to
   plain `lto`: `+19.58%` on 24 MP `bryce.webp`, `+12.38%` on 12 MP
   `dog-q75.webp`, and `+7.80%` on JPEG baseline encode. Even WebP encode
   (`m=4`, `m=6`, lossless) lost its `pgo-default` advantage under `pgo-lto`,
   finishing `+0.72%` to `+1.98%` slower than plain `lto`. **Hypothesis:**
   whole-program fat LTO under a skewed global `ProfileSummaryInfo` likely
   triggered Profile-Guided Size Optimization (PGSO) or different whole-program
   inlining and code-layout choices on lower-weight functions; we did not run
   an ablation with `-Cllvm-args=-pgso=false` to isolate PGSO from other
   fat-LTO/PGO interactions. In contrast, plain `lto` (`fat`, `cgu=1`)
   delivered a modest, consistent **−1.78%** OOD geomean speedup with **zero**
   large regressions (worst single OOD row was `+0.81%`, within run-to-run
   noise).

## Verified input and output digests

### Source input SHA-256 digests (repository and pinned submodules)

- `dog_exif_extended_xmp_icc.jpg`: `fc67748b1f04aba4ae38476adae70bd9c6157ee0d86db1e93c05aca5815b42e4` (`3,296,423` B)
- `bryce.webp`: `a0921902341af61a058297ce7851220c26b12eb0a2e8946ebefa6906ebb64e52` (`3,533,828` B)
- `enwik9_diff.png`: `21c59ec8b4d2ba6682d0a18c8f137f5a4dd2697445bb76e97f4dab3b89a050de` (`5,096,698` B)
- `flower.png.im_q85_420.jpg`: `6ad9a79e9f26d2723ef954a0dca774429606655ab7184f8ab400016f228ca2ce` (`546,797` B)
- `source3.jpg`: `6f5c118afdfd1b0084c54e7c84822f1583f2df6f95f1550431d3a05820354c59` (`1,011,376` B)
- `cvo9xd_keong_macan_srgb8.png`: `eb9189de8004dd0e56c5ccd8312567ae325bcef42861e2bfc86b064f4c4861b6` (`368,318` B)
- `tmshre_riaphotographs_alpha.png`: `71139b97f4d1f76a8fa911cd191daa9434c43f9817f18fb2216d2a0b6a598df7` (`374,287` B)
- `u76c0g_bliznaca_srgb8.png`: `3fb0583484fde716ab6b5d406764698fa48f72fcec8ee9014d3c59328a489616` (`367,925` B)
- `paris_icc_exif_xmp.png`: `308bb51c3338ed9519cdaaa79186b934a21d1748d94120ed0348eb4f193d0988` (`153,217` B)
- `splines.png`: `73c11134d599082102a9b8f8b66ec2dd0416b89ea796b496a4e809dd3af1239a` (`434,461` B)

### Benchmark output SHA-256 digests (identical across all 4 builds)

| Case | Output bytes | SHA-256 |
| --- | ---: | --- |
| `ood-jpeg-dec-dog` | 232,754 | `74418155d249ac9870ec2abf980525a44e51efe71925954133f4cf48be80c1b4` |
| `ood-jpeg-enc-base` | 840,386 | `d0b1b865e2bb954475be89a541b7fe87c68c5e792b7d9a136d057df9373172e9` |
| `ood-jpeg-enc-prog` | 809,322 | `ebdfd3b3fe46786877774f978e26c16debe5d268e0c8ab31ed2fd5ca6f573b16` |
| `ood-webp-lossy-dec` | 223,690 | `f9d6e194d0384de89d0135963cf2aa4756512adaa5e5eedd82d6e5fdd3a5803d` |
| `ood-webp-ll-dec` | 126,822 | `551f856a1feb4786f38b2433c09d3acdda3c5d79dd80a91527f4a227491a53a3` |
| `ood-webp-bryce-dec` | 230,804 | `3a98570d8673c3b97a8bb80e40d52ffafe739d384cf900160e1e1f2d4667fccf` |
| `ood-webp-lossy-enc-m4` | 361,558 | `84fc4fc4082c9cb306b1772e7458e69d1666effad5132231c92a2e1c66427ad2` |
| `ood-webp-lossy-enc-m6` | 179,170 | `79cc05147c849ad14306b13fd682fd7d19d04a04390011397262bfcfaaa9e0f2` |
| `ood-webp-ll-enc-dog` | 2,038,954 | `480166adeea97fc8aaaaad2e476d4ae425b13596945dfff4bf289c235e704535` |
| `ood-webp-ll-enc-graphic` | 912,932 | `34b3171b8ef65942451be1d5e0e61524faabce04fff570fa4c232e54cb85aead` |
| `ood-jxl-lossy-dec` | 229,486 | `92cb7d73ebf86453e2781b33188a7157db05e2c130b03eb90a86eb9407b53c32` |
| `ood-jxl-ll-dec` | 126,830 | `4ac75fe3a7a21d5f41a9902b1e733036871d660fdef2c301c01e1b97a1ab1635` |
| `ood-jxl-lossy-enc` | 368,065 | `838243bab271fee4d6058ff63edb90124e850d588c609913fa91c9c31d0f6cab` |
| `ood-jxl-ll-enc` | 2,039,543 | `06f14376ea66b689877fd99d393e625d270508fc5ea9e1ec589cf3ea14667451` |
| `ood-avif-dav1d-dec` | 229,786 | `0fb9a7aa9ea650e11d6217324d2bd89f2171789d9480b1ca13823eda34b974c9` |
| `ood-avif-aom-dec` | 229,786 | `0fb9a7aa9ea650e11d6217324d2bd89f2171789d9480b1ca13823eda34b974c9` |
| `ood-avif-aom-enc-s6` | 173,769 | `0669697428627454f2cbb3685764c0414bff7b48aca00ad3d25844945b9a38ac` |
| `ood-avif-aom-enc-s8` | 369,829 | `e6b2cb8861e5f6661f69ead0b261305b08d54bf8decc1192c75b03800270824e` |
| `ood-mt-avif-s6` | 351,809 | `bf2cd7f60dbde67dfe1bb26ab4ca14379ee4a837ae4a14c48f008bf515c4eeb5` |
| `ood-mt-webp-m4` | 361,558 | `84fc4fc4082c9cb306b1772e7458e69d1666effad5132231c92a2e1c66427ad2` |
| `id-jpeg-to-webp-m4` | 135,030 | `849df9660da34b8e08f805c5b0828a711112130b1fa443081ee50bf80b7f07fa` |
| `id-jpeg-to-jpeg-prog` | 310,255 | `80c75b3c59d0513953ee2a575cd6ae881c6b8a7cff984da3ea1da12b98502e16` |
| `id-jpeg-to-avif-s6` | 84,654 | `d68209fe41a522f69db19b6f865f5896d1d5e2f4f94720281ca1fff6f9d67684` |
| `id-avif-dav1d-dec` | 126,058 | `fed66144219edfade5fe06c4f3458d8f6baabf03f0e476b351787ee6b39233bb` |
| `id-webp-ll-enc` | 1,793,540 | `0887bfcd96c6daaf921455306054b6934d29e6a58dedad1ffba536c5d9bbe139` |

Notice also that `ood-avif-dav1d-dec` and `ood-avif-aom-dec` produced identical
bytes (`0fb9a7aa...`), and 1T `ood-webp-lossy-enc-m4` and 4T/2T
`ood-mt-webp-m4` produced identical bytes (`84fc4fc4...`).

## Reproduce

1. Initialize the required submodules (the corpus reads committed fixtures plus
   `codecs/libwebp-rs/upstream/libwebp-test-data` and
   `codecs/libjxl-rs/upstream/libjxl` with its nested `testdata`,
   `third_party/sjpeg`, and `third_party/brotli` submodules) and verify stable
   Rust (>= 1.99) with matching `llvm-profdata`:

```sh
git submodule update --init --recursive \
  codecs/libwebp-rs/upstream/libwebp-test-data \
  codecs/libjxl-rs/upstream/libjxl

SYSROOT="$(rustup run stable rustc --print sysroot)"
HOST="$(rustup run stable rustc -vV | awk '/host:/{print $2}')"
LLVM_PROFDATA="$SYSROOT/lib/rustlib/$HOST/bin/llvm-profdata"
"$LLVM_PROFDATA" --version
```

2. Build `default` and `lto` binaries in isolated target directories:

```sh
BASE=/tmp/ferrisma-pgo-eval
mkdir -p "$BASE"

LC_ALL=C /usr/bin/time -p env RUSTUP_TOOLCHAIN=stable \
  CARGO_TARGET_DIR="$BASE/target-default" \
  cargo build --release --locked --features cli --bin ferrisma

LC_ALL=C /usr/bin/time -p env RUSTUP_TOOLCHAIN=stable \
  CARGO_TARGET_DIR="$BASE/target-lto" \
  CARGO_PROFILE_RELEASE_LTO=fat \
  CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
  cargo build --release --locked --features cli --bin ferrisma
```

3. Generate the derived training and OOD evaluation inputs using
   `$BASE/target-default/release/ferrisma`:

```sh
BIN="$BASE/target-default/release/ferrisma"
mkdir -p "$BASE/inputs/train" "$BASE/inputs/eval"
FLOWER=codecs/libjxl-rs/tests/data/decode-test/flower.png.im_q85_420.jpg
SOURCE3=codecs/libjxl-rs/upstream/libjxl/third_party/sjpeg/tests/testdata/source3.jpg
DOG=codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg

"$BIN" "$FLOWER"  "$BASE/inputs/train/flower-q75.webp"       2268 1512 --assume-srgb --webp-quality=75 --webp-method=4
"$BIN" "$SOURCE3" "$BASE/inputs/train/source3-lossless.webp" 1600 1200 --use-rendered-icc --webp-lossless --webp-level=4
"$BIN" "$FLOWER"  "$BASE/inputs/train/flower-d1.jxl"         2268 1512 --assume-srgb --jxl-distance=1.0
"$BIN" "$SOURCE3" "$BASE/inputs/train/source3-lossless.jxl"  1600 1200 --use-rendered-icc --jxl-lossless
"$BIN" "$FLOWER"  "$BASE/inputs/train/flower-q60.avif"       2268 1512 --assume-srgb --avif-quality=60 --avif-speed=6 --avif-chroma=420
"$BIN" "$SOURCE3" "$BASE/inputs/train/source3-q60.avif"      1600 1200 --use-rendered-icc --avif-quality=60 --avif-speed=6 --avif-chroma=444

"$BIN" "$DOG" "$BASE/inputs/eval/dog-q75.webp"           3024 4032 --use-rendered-icc --webp-quality=75 --webp-method=4
"$BIN" "$DOG" "$BASE/inputs/eval/dog-lossless-1200.webp" 1200 1600 --use-rendered-icc --webp-lossless --webp-level=4
"$BIN" "$DOG" "$BASE/inputs/eval/dog-d1-1920.jxl"        1920 2560 --use-rendered-icc --jxl-distance=1.0
"$BIN" "$DOG" "$BASE/inputs/eval/dog-lossless-1200.jxl"  1200 1600 --use-rendered-icc --jxl-lossless
"$BIN" "$DOG" "$BASE/inputs/eval/dog-q60-1920.avif"      1920 2560 --use-rendered-icc --avif-quality=60 --avif-speed=6 --avif-chroma=420
```

4. Create the `RUSTC_WRAPPER` (excluding `--crate-name jxl` from
   `-Cprofile-generate=*` / `-Cprofile-use=*`), define the 25-invocation
   training workload, and build both `pgo-default` (`cgu=16`) and CGU-matched
   `pgo-lto` (`cgu=1`, `lto=fat`):

```sh
cat > "$BASE/pgo-wrapper.sh" <<'EOF'
#!/usr/bin/env bash
rustc="$1"; shift
is_jxl=0; prev=""
for arg in "$@"; do
  [[ "$prev" == "--crate-name" && "$arg" == "jxl" ]] && { is_jxl=1; break; }
  prev="$arg"
done
[[ "$is_jxl" -eq 0 ]] && exec "$rustc" "$@"
filtered=()
for arg in "$@"; do
  [[ "$arg" == -Cprofile-generate=* || "$arg" == -Cprofile-use=* ]] && continue
  filtered+=("$arg")
done
exec "$rustc" "${filtered[@]}"
EOF
chmod +x "$BASE/pgo-wrapper.sh"

run_training() {
  local gen_bin="$1" profraw_dir="$2" out_dir="$3"
  local train="$BASE/inputs/train"
  local flower=codecs/libjxl-rs/tests/data/decode-test/flower.png.im_q85_420.jpg
  local source3=codecs/libjxl-rs/upstream/libjxl/third_party/sjpeg/tests/testdata/source3.jpg
  local keong=codecs/libjxl-rs/upstream/libjxl/testdata/external/wesaturate/500px/cvo9xd_keong_macan_srgb8.png
  local ria_alpha=codecs/libjxl-rs/upstream/libjxl/testdata/external/wesaturate/500px/tmshre_riaphotographs_alpha.png
  local bliznaca=codecs/libjxl-rs/upstream/libjxl/testdata/external/wesaturate/500px/u76c0g_bliznaca_srgb8.png
  local paris=codecs/libavif-rs/upstream/libavif/tests/data/paris_icc_exif_xmp.png
  local splines=codecs/libjxl-rs/upstream/libjxl/testdata/jxl/splines.png

  mkdir -p "$out_dir"
  LLVM_PROFILE_FILE="$profraw_dir/run-%p-%m.profraw" bash -euo pipefail -c '
    GEN_BIN="$1"; TRAIN="$2"; OUT="$3"
    FLOWER="$4"; SOURCE3="$5"; KEONG="$6"; RIA_ALPHA="$7"; BLIZNACA="$8"; PARIS="$9"; SPLINES="${10}"
    "$GEN_BIN" "$FLOWER" "$OUT/t1.webp" 1600 1067 --assume-srgb --webp-quality=75 --webp-method=4 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$FLOWER" "$OUT/t2.webp" 1200 800 --assume-srgb --webp-quality=75 --webp-method=6 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$SOURCE3" "$OUT/t3.webp" 1200 900 --use-rendered-icc --webp-quality=80 --webp-method=0 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$SOURCE3" "$OUT/t4.webp" 1200 900 --use-rendered-icc --webp-lossless --webp-level=4 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$FLOWER" "$OUT/t5.jpg" 1600 1067 --assume-srgb --jpeg-quality=85 --jpeg-baseline --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$FLOWER" "$OUT/t6.jpg" 1600 1067 --assume-srgb --jpeg-quality=85 --jpeg-progressive --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$FLOWER" "$OUT/t7.jxl" 1200 800 --assume-srgb --jxl-distance=1.0 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$SOURCE3" "$OUT/t8.jxl" 1000 750 --use-rendered-icc --jxl-lossless --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$FLOWER" "$OUT/t9.avif" 1200 800 --assume-srgb --avif-quality=60 --avif-speed=6 --avif-chroma=420 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$SOURCE3" "$OUT/t10.avif" 1000 750 --use-rendered-icc --avif-quality=60 --avif-speed=8 --avif-chroma=444 --transform-threads=4 --encoder-threads=4 >/dev/null
    "$GEN_BIN" "$TRAIN/flower-q75.webp" "$OUT/t11.webp" 1200 800 --use-rendered-icc --webp-quality=75 --webp-method=4 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$TRAIN/source3-lossless.webp" "$OUT/t12.jpg" 1000 750 --use-rendered-icc --jpeg-quality=85 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$TRAIN/flower-d1.jxl" "$OUT/t13.webp" 1200 800 --webp-quality=75 --webp-method=0 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$TRAIN/source3-lossless.jxl" "$OUT/t14.png" 1000 750 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$TRAIN/flower-q60.avif" "$OUT/t15.webp" 1200 800 --webp-quality=75 --webp-method=0 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$TRAIN/source3-q60.avif" "$OUT/t16.webp" 1000 750 --avif-decoder=libaom --webp-quality=75 --webp-method=0 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$TRAIN/flower-q60.avif" "$OUT/t17.webp" 1600 1067 --webp-quality=75 --webp-method=4 --transform-threads=4 --encoder-threads=2 >/dev/null
    "$GEN_BIN" "$KEONG" "$OUT/t18.webp" 400 400 --use-rendered-icc --webp-quality=75 --webp-method=4 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$RIA_ALPHA" "$OUT/t19.webp" 400 400 --use-rendered-icc --webp-quality=75 --webp-method=4 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$RIA_ALPHA" "$OUT/t20.avif" 400 400 --use-rendered-icc --avif-quality=60 --avif-speed=6 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$RIA_ALPHA" "$OUT/t21.jxl" 400 400 --use-rendered-icc --jxl-distance=1.0 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$BLIZNACA" "$OUT/t22.jpg" 400 400 --use-rendered-icc --jpeg-quality=85 --jpeg-progressive --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$PARIS" "$OUT/t23.webp" 320 240 --use-rendered-icc --webp-lossless --webp-level=4 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$SPLINES" "$OUT/t24.webp" 1024 1024 --assume-srgb --webp-lossless --webp-level=4 --transform-threads=1 --encoder-threads=1 >/dev/null
    "$GEN_BIN" "$SPLINES" "$OUT/t25.jxl" 1024 1024 --assume-srgb --jxl-lossless --transform-threads=1 --encoder-threads=1 >/dev/null
  ' _ "$gen_bin" "$train" "$out_dir" "$flower" "$source3" "$keong" "$ria_alpha" "$bliznaca" "$paris" "$splines"
}

# Pipeline A: cgu=16 (pgo-default)
rm -rf "$BASE/target-pgo-gen" "$BASE/profraw-cgu16" "$BASE/merged-cgu16.profdata" "$BASE/train-out-cgu16"
mkdir -p "$BASE/profraw-cgu16"
LC_ALL=C /usr/bin/time -p env RUSTUP_TOOLCHAIN=stable RUSTC_WRAPPER="$BASE/pgo-wrapper.sh" \
  CARGO_TARGET_DIR="$BASE/target-pgo-gen" \
  RUSTFLAGS="-Cprofile-generate=$BASE/profraw-cgu16" \
  cargo build --release --locked --features cli --bin ferrisma
rm -f "$BASE/profraw-cgu16"/*.profraw  # drop build-script profiles
LC_ALL=C /usr/bin/time -p run_training "$BASE/target-pgo-gen/release/ferrisma" "$BASE/profraw-cgu16" "$BASE/train-out-cgu16"
LC_ALL=C /usr/bin/time -p "$LLVM_PROFDATA" merge -o "$BASE/merged-cgu16.profdata" "$BASE/profraw-cgu16"
LC_ALL=C /usr/bin/time -p env RUSTUP_TOOLCHAIN=stable RUSTC_WRAPPER="$BASE/pgo-wrapper.sh" \
  CARGO_TARGET_DIR="$BASE/target-pgo-default" \
  RUSTFLAGS="-Cprofile-use=$BASE/merged-cgu16.profdata" \
  cargo build --release --locked --features cli --bin ferrisma

# Pipeline B: matched cgu=1 + fat LTO (pgo-lto)
rm -rf "$BASE/target-pgo-gen-cgu1" "$BASE/profraw-cgu1" "$BASE/merged-cgu1.profdata" "$BASE/train-out-cgu1"
mkdir -p "$BASE/profraw-cgu1"
LC_ALL=C /usr/bin/time -p env RUSTUP_TOOLCHAIN=stable RUSTC_WRAPPER="$BASE/pgo-wrapper.sh" \
  CARGO_TARGET_DIR="$BASE/target-pgo-gen-cgu1" \
  CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
  RUSTFLAGS="-Cprofile-generate=$BASE/profraw-cgu1" \
  cargo build --release --locked --features cli --bin ferrisma
rm -f "$BASE/profraw-cgu1"/*.profraw  # drop build-script profiles
LC_ALL=C /usr/bin/time -p run_training "$BASE/target-pgo-gen-cgu1/release/ferrisma" "$BASE/profraw-cgu1" "$BASE/train-out-cgu1"
LC_ALL=C /usr/bin/time -p "$LLVM_PROFDATA" merge -o "$BASE/merged-cgu1.profdata" "$BASE/profraw-cgu1"
LC_ALL=C /usr/bin/time -p env RUSTUP_TOOLCHAIN=stable RUSTC_WRAPPER="$BASE/pgo-wrapper.sh" \
  CARGO_TARGET_DIR="$BASE/target-pgo-lto" \
  CARGO_PROFILE_RELEASE_LTO=fat \
  CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
  RUSTFLAGS="-Cprofile-use=$BASE/merged-cgu1.profdata" \
  cargo build --release --locked --features cli --bin ferrisma
```

5. Generate the 25 interleaved plans (`warmups=1`; 17 cases × `reps=7` and 8
   cases × `reps=5` = 636 timed outputs, 736 including warm-ups), run
   [run_interleaved.py](../../scripts/bench/ci-perf/run_interleaved.py), and
   verify byte-identity across all samples. Because `run_interleaved.py`'s
   `summary` block excludes warm-up samples, warm-up and timed hashes are both
   verified by iterating over each result JSON's `samples` array:

```sh
LC_ALL=C python3 -I - <<'EOF'
import json, os, subprocess
from pathlib import Path

BASE = Path("/tmp/ferrisma-pgo-eval")
EVAL, TRAIN = BASE / "inputs/eval", BASE / "inputs/train"
RES, OUT = BASE / "results", BASE / "bench-out"
RES.mkdir(parents=True, exist_ok=True)
OUT.mkdir(parents=True, exist_ok=True)

BINS = [
    ("default",     str(BASE / "target-default/release/ferrisma")),
    ("lto",         str(BASE / "target-lto/release/ferrisma")),
    ("pgo-default", str(BASE / "target-pgo-default/release/ferrisma")),
    ("pgo-lto",     str(BASE / "target-pgo-lto/release/ferrisma")),
]
DOG = "codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg"
BRYCE = "codecs/libwebp-rs/upstream/libwebp-test-data/bryce.webp"
ENWIK = "codecs/libjxl-rs/upstream/libjxl/third_party/brotli/research/img/enwik9_diff.png"
FLOWER = "codecs/libjxl-rs/tests/data/decode-test/flower.png.im_q85_420.jpg"
SOURCE3 = "codecs/libjxl-rs/upstream/libjxl/third_party/sjpeg/tests/testdata/source3.jpg"

# (case_id, split, focus_stage, reps, ext, pre_out_args, post_out_args)
CASES = [
    ("ood-jpeg-dec-dog",        "OOD", "decode_us", 7, "webp", [DOG], ["1200", "1600", "--use-rendered-icc", "--webp-method=0", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-jpeg-enc-base",       "OOD", "encode_us", 7, "jpg",  [DOG], ["1920", "2560", "--use-rendered-icc", "--jpeg-quality=85", "--jpeg-baseline", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-jpeg-enc-prog",       "OOD", "encode_us", 7, "jpg",  [DOG], ["1920", "2560", "--use-rendered-icc", "--jpeg-quality=85", "--jpeg-progressive", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-webp-lossy-dec",      "OOD", "decode_us", 7, "webp", [str(EVAL / "dog-q75.webp")], ["1200", "1600", "--use-rendered-icc", "--webp-method=0", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-webp-ll-dec",         "OOD", "decode_us", 7, "webp", [str(EVAL / "dog-lossless-1200.webp")], ["800", "1067", "--use-rendered-icc", "--webp-method=0", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-webp-bryce-dec",      "OOD", "decode_us", 7, "webp", [BRYCE], ["1920", "371", "--assume-srgb", "--webp-method=0", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-webp-lossy-enc-m4",   "OOD", "encode_us", 7, "webp", [DOG], ["1920", "2560", "--use-rendered-icc", "--webp-quality=75", "--webp-method=4", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-webp-lossy-enc-m6",   "OOD", "encode_us", 7, "webp", [DOG], ["1200", "1600", "--use-rendered-icc", "--webp-quality=75", "--webp-method=6", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-webp-ll-enc-dog",     "OOD", "encode_us", 5, "webp", [DOG], ["1200", "1600", "--use-rendered-icc", "--webp-lossless", "--webp-level=4", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-webp-ll-enc-graphic", "OOD", "encode_us", 5, "webp", [ENWIK], ["1500", "600", "--assume-srgb", "--webp-lossless", "--webp-level=4", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-jxl-lossy-dec",       "OOD", "decode_us", 7, "webp", [str(EVAL / "dog-d1-1920.jxl")], ["1200", "1600", "--webp-method=0", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-jxl-ll-dec",          "OOD", "decode_us", 7, "webp", [str(EVAL / "dog-lossless-1200.jxl")], ["800", "1067", "--webp-method=0", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-jxl-lossy-enc",       "OOD", "encode_us", 5, "jxl",  [DOG], ["1200", "1600", "--use-rendered-icc", "--jxl-distance=1.0", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-jxl-ll-enc",          "OOD", "encode_us", 7, "jxl",  [DOG], ["1200", "1600", "--use-rendered-icc", "--jxl-lossless", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-avif-dav1d-dec",      "OOD", "decode_us", 7, "webp", [str(EVAL / "dog-q60-1920.avif")], ["1200", "1600", "--webp-method=0", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-avif-aom-dec",        "OOD", "decode_us", 7, "webp", [str(EVAL / "dog-q60-1920.avif")], ["1200", "1600", "--avif-decoder=libaom", "--webp-method=0", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-avif-aom-enc-s6",     "OOD", "encode_us", 5, "avif", [DOG], ["1200", "1600", "--use-rendered-icc", "--avif-quality=60", "--avif-speed=6", "--avif-chroma=420", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-avif-aom-enc-s8",     "OOD", "encode_us", 5, "avif", [DOG], ["1920", "2560", "--use-rendered-icc", "--avif-quality=60", "--avif-speed=8", "--avif-chroma=420", "--transform-threads=1", "--encoder-threads=1"]),
    ("ood-mt-avif-s6",          "OOD", "total_us",  5, "avif", [DOG], ["1920", "2560", "--use-rendered-icc", "--avif-quality=60", "--avif-speed=6", "--avif-chroma=420", "--transform-threads=4", "--encoder-threads=4"]),
    ("ood-mt-webp-m4",          "OOD", "total_us",  7, "webp", [DOG], ["1920", "2560", "--use-rendered-icc", "--webp-quality=75", "--webp-method=4", "--transform-threads=4", "--encoder-threads=2"]),
    ("id-jpeg-to-webp-m4",      "ID",  "encode_us", 7, "webp", [FLOWER], ["1600", "1067", "--assume-srgb", "--webp-quality=75", "--webp-method=4", "--transform-threads=1", "--encoder-threads=1"]),
    ("id-jpeg-to-jpeg-prog",    "ID",  "encode_us", 7, "jpg",  [FLOWER], ["1600", "1067", "--assume-srgb", "--jpeg-quality=85", "--jpeg-progressive", "--transform-threads=1", "--encoder-threads=1"]),
    ("id-jpeg-to-avif-s6",      "ID",  "encode_us", 5, "avif", [FLOWER], ["1200", "800", "--assume-srgb", "--avif-quality=60", "--avif-speed=6", "--avif-chroma=420", "--transform-threads=1", "--encoder-threads=1"]),
    ("id-avif-dav1d-dec",       "ID",  "decode_us", 7, "webp", [str(TRAIN / "flower-q60.avif")], ["1200", "800", "--webp-method=0", "--transform-threads=1", "--encoder-threads=1"]),
    ("id-webp-ll-enc",          "ID",  "encode_us", 5, "webp", [SOURCE3], ["1200", "900", "--use-rendered-icc", "--webp-lossless", "--webp-level=4", "--transform-threads=1", "--encoder-threads=1"]),
]

for cid, split, focus, reps, ext, pre, post in CASES:
    plan_path, res_path = RES / f"plan-{cid}.json", RES / f"result-{cid}.json"
    plan = {
        "reps": reps, "warmups": 1, "group": cid,
        "candidates": [
            {"id": lid, "cmd": [b, *pre, str(OUT / f"{cid}-{lid}.{ext}"), *post],
             "env": {"LC_ALL": "C"}, "output": str(OUT / f"{cid}-{lid}.{ext}"),
             "meta": {"split": split, "focus": focus}}
            for lid, b in BINS
        ],
    }
    plan_path.write_text(json.dumps(plan, indent=2) + "\n")
    subprocess.run(["python3", "-I", "scripts/bench/ci-perf/run_interleaved.py",
                    str(plan_path), str(res_path)],
                   env=dict(os.environ, LC_ALL="C"), check=True)
    rec = json.loads(res_path.read_text())
    # Verify byte identity across every sample (warm-ups and timed runs).
    hashes = {s["output_sha256"] for s in rec["samples"]}
    sizes = {s["output_bytes"] for s in rec["samples"]}
    assert len(hashes) == 1 and len(sizes) == 1, f"Mismatch in {cid}: {hashes} {sizes}"
EOF
```
