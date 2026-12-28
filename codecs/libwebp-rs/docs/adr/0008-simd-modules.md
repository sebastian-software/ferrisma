# Translate the SIMD variants in unsafe-allowed modules behind runtime selection

- Status: accepted (superseded in part by engine ADR-0041, 2026-11-13)
- Created: 2026-11-09
- Updated: 2026-12-28

> **2026-11-13: superseded in part by engine [ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md).** Parity rule 1 (Rust SIMD against the `_C` translation) no longer admits a variant by itself: the gate is equality with libwebp's own SIMD build on the same target, so the `release-simd` comparison of rule 4 becomes required and runs on AArch64 and x86-64. The ruling under "Upstream's own divergences" changes for valid inputs: where upstream's SIMD differs from its C, the port follows upstream's SIMD and matches its SIMD build. In particular the NEON rescaler export rows (`vqrdmulhq_s32` by `scale >> 1`, #79, #80) are translated and selected as upstream selects them on AArch64, instead of keeping the C translation. Mechanics change in separate work.

## Context

[ADR 0005](0005-toolchain-and-unsafe-policy.md) denies `unsafe` in the
library (when this record was written, outside its C ABI module, which has
been a separate crate since 2026-12-03) and requires a record that names the modules, the operations and
the safety arguments before the SIMD packages start. Wave 4's WP18 (x86
decoder), WP19 (x86 encoder) and WP20 (NEON) translate upstream's `*_sse2.c`,
`*_sse41.c`, `*_avx2.c` and `*_neon.c` files with `common_sse2.h`,
`common_sse41.h`, `neon.h`, `sharpyuv_sse2.c` and `sharpyuv_neon.c`: 15,015
lines of intrinsics. In Rust they are `core::arch` intrinsics. Since Rust 1.87
an intrinsic is safe to call inside a function marked
`#[target_feature(enable = "...")]` for its feature, or anywhere when the
target enables the feature; the loads and stores through pointers
(`_mm_loadu_si128`, `_mm_storeu_si128`, `vld1q_u8`, `vst1q_u8` and their
relatives) stay `unsafe`, and so does calling a `#[target_feature]` function
from a context that does not have the feature. The minimum Rust version 1.95
of ADR 0005 covers both rules.

Upstream selects the variants at run time: each `Init` function
(`VP8DspInit`, `VP8EncDspInit`, `VP8LDspInit`, `WebPInitUpsamplers` and the
others) assigns function pointers once per value of the global query pointer
`VP8GetCPUInfo` (`WEBP_DSP_INIT` re-runs it when the pointer changed), picking
SSE2, then SSE4.1, then AVX2 variants where the query answers `kSSE2`,
`kSSE4_1`, `kAVX2`; the tools set `VP8GetCPUInfo = NULL` for `-noasm`. On
AArch64 upstream compiles the NEON code in unconditionally and omits the C
code it replaces (`WEBP_NEON_OMIT_C_CODE`), so `-noasm` leaves NEON active
there. [ADR 0003](0003-rust-representation.md) turned every dispatch pointer
into a plain function, ready for selection inside, and WP4 translated
`VP8GetCPUInfo` as a query that the C ABI exposes as the pointer upstream's
tools assign ([ADR 0004](0004-c-abi-boundary.md)). The oracle of
[ADR 0002](0002-differential-oracle.md) is built with `WEBP_ENABLE_SIMD=OFF`;
upstream's own `test_cwebp.sh` compares its SIMD and `-noasm` outputs by
checksum, so the SIMD variants are bit-exact with the C code they replace, and
Ferrisma's port plan admits each variant only with exact parity and a reproducible
benchmark.

## Decision

**Modules.** The SIMD modules are the ones `tools/units.json` assigns to WP18,
WP19 and WP20: `src/dsp/common_sse2.rs`, `common_sse41.rs`, the `*_sse2.rs`,
`*_sse41.rs` and `*_avx2.rs` modules of `src/dsp`, `src/sharpyuv/sharpyuv_sse2.rs`
(x86 and x86-64), and `src/dsp/neon.rs`, the `*_neon.rs` modules of `src/dsp`
and `src/sharpyuv/sharpyuv_neon.rs` (AArch64). Each is compiled only with the
Cargo feature `simd` on its architecture (`all(feature = "simd", <arch>)` in its
`cfg`, written into `tools/units.json` and generated into the `mod.rs` files by
`tools/units.py`), and each carries `#[allow(unsafe_code, reason = "ADR 0008:
...")]` on its `pub mod` line, generated from the `unsafe` field of its
manifest entry; the lines after it deny `clippy::undocumented_unsafe_blocks`
and `clippy::multiple_unsafe_ops_per_block`, as the C ABI crate does
(`abi/src/lib.rs`, [ADR 0004](0004-c-abi-boundary.md)).
`src/lib.rs` keeps `#![deny(unsafe_code)]`; no other module is relaxed.

**Operations.** Inside a SIMD module exactly two kinds of operation may be
`unsafe`, each in its own `unsafe` block with a `// SAFETY:` comment:

1. A vector load or store through a pointer (`_mm_loadu_si128`,
   `_mm_loadl_epi64`, `_mm_storeu_si128`, `_mm_storel_epi64`, `vld1q_u8`,
   `vst1q_u8` and the like) on a slice whose length the code has checked in
   the lines before, with the comment naming that check; the slice, or the
   `chunks_exact` iterator it comes from, is the bound. Unaligned forms only:
   a Rust slice promises no alignment, so upstream's aligned loads become
   unaligned loads, with no effect on the result (a deviation class each
   package records once).
2. The call of a `#[target_feature(enable = "...")]` function from the
   module's entry point, after the selection described below has established
   the feature, with the comment naming the selection. The entry points are
   the only functions a dispatch function calls.

Everything else stays safe: the intrinsics inside `#[target_feature]`
functions, the arithmetic, the shuffles and the casts between vector types
through the cast intrinsics. No raw pointer arithmetic (offsets are slice
indices), no `transmute`, no `static mut`, no `asm!`, no `unsafe impl`. Where
upstream reads or writes a few bytes through a vector load for convenience,
`from_le_bytes`/`to_le_bytes` on a sub-slice is preferred to an `unsafe`
load. The functions keep upstream's names and `_SSE2`, `_SSE41`, `_AVX2`,
`_NEON` suffixes under the naming rule of ADR 0001, and the module translates
the whole upstream file including its `Init` function's body, which becomes
the list of the dispatch functions it serves (documentation, not code).

**Feature flag.** The Cargo feature `simd` is in `default`. With
`--no-default-features` the library is the scalar translation that the
reference oracle corresponds to; every test must pass in both builds
(`tools/check.py --no-simd` runs the test stage that way). The `oracle`
feature of ADR 0002 is unchanged.

**Runtime selection.** `webp::dsp::cpu::features()` returns the `Features`
record (`sse2`, `sse3`, `slow_ssse3`, `sse4_1`, `avx`, `avx2`, `neon`) that
the dispatch functions select by. It is computed from the selected query,
which stands for C's `VP8GetCPUInfo` pointer, as the `Init` functions compute
their choices: the disabled query (C: a `NULL` pointer) answers no x86 feature
(`-noasm`), the translation's own query answers from `cpuid`, and a query a
caller selected answers together with the translation's own, so it can only
restrict (amended 2026-12-03: the selection is safe code in
`webp::dsp::cpu`, set by `disable_cpu_query`, `use_builtin_cpu_query` and
`restrict_cpu_query`; the pointer itself lives in the C ABI crate, which
carries its value into the selection at every exported call,
[ADR 0004](0004-c-abi-boundary.md)); `neon` is true on AArch64 whatever the selection, as upstream
compiles NEON in there, and `query_neon` is what the selected query answers for
`kNEON` (the disabled query answers no), for the one `Init` that selects NEON by the
query alone rather than by `WEBP_NEON_OMIT_C_CODE`, `VP8EncDspCostInit`, so
that `-noasm` returns the residual-cost functions to C as in upstream's NEON
build. With `simd` on AArch64, `vp8_get_cpu_info` answers
`kNEON` as upstream's `armCPUInfo` does in a NEON build, and the C ABI's
pointer is that query rather than `NULL` (WP20 makes both changes; the
reference-configuration answers stay in the scalar build). The record is
cached in one atomic word together with
a token of the selection it was computed for and recomputed when the selection
changed, which is `WEBP_DSP_INIT`'s rule: a change of `VP8GetCPUInfo` takes
effect at the next call, not in the middle of one. The dispatch functions of
the portable modules (`src/dsp/dec.rs`, `enc.rs`, `lossless.rs`,
`lossless_enc.rs`, `upsampling.rs`, `yuv.rs`, `alpha_processing.rs`,
`filters.rs`, `rescaler.rs`, `cost.rs`, `ssim.rs`, `quant.rs`,
`src/sharpyuv/sharpyuv_dsp.rs`) gain, under `cfg(feature = "simd")` and the
architecture, the selection that upstream's `Init` functions establish for
that pointer: the variant of the last `Init` branch that assigns it (AVX2
over SSE4.1 over SSE2 over the C function on x86, in the order
`VP8DspInit` and its siblings run them; NEON over the C function on AArch64),
each consulting `features()` and calling the SIMD module's entry point. A
SIMD package makes these additions in the portable modules without a further
integrator decision; they change no signature and no scalar result. Function
tables (`VP8PredLuma4` and the like) select per entry the same way.

**Parity (revised 2026-11-13, Ferrisma decision D4).** The quality gate is
per execution kind and per target: the port's scalar build is bit-identical
to upstream's scalar build, and the port's SIMD build is bit-identical to
upstream's SIMD build at the same instruction-set level. `tools/check.py
--oracle` runs both as its test stage:

- the scalar build (`--no-default-features`) against the reference variant
  `release` (`WEBP_ENABLE_SIMD=OFF`);
- the SIMD build (default features) against the variant `release-simd`
  (upstream with `WEBP_ENABLE_SIMD=ON`, no longer a diagnostic), once per
  SIMD mode of the target: `neon` on AArch64; `avx2`, `sse41` and `sse2` on
  x86-64. `avx2` is what an AVX2 machine selects, including the SSE2 and
  SSE4.1 kernels upstream falls back to where it has no AVX2 variant;
  `sse41` and `sse2` are what machines without AVX2 or without SSE4.1
  select.

The level is set by the environment variable `LIBWEBP_SIMD_LEVEL`, on both
sides of the comparison, through each side's own mechanism: every oracle
executable (probes, upstream's tools, the consumer builds) links
`tools/oracle/probe_support/simd_level.c`, which wraps upstream's
`VP8GetCPUInfo` pointer before `main` so that features above the level answer
0 (and the C probes, which link upstream's libsharpyuv, wrap its own
`SharpYuvGetCPUInfo` with `simd_level_sharpyuv.c`); the port's x86 query (`vp8_get_cpu_info`) applies the same cap when the
crate's `oracle` feature is enabled, which no ordinary build enables.
`tests/dispatch_features.rs` fails when the host reports less than the mode
asks for. x86-64 runs on an ARM64 Mac under Rosetta 2 (`tools/check.py
--arch x86_64`, `tools/build_oracle.py --arch x86_64`), where
`ROSETTA_ADVERTISE_AVX=1` makes Rosetta report AVX2.

Beside the gate, a SIMD function keeps:

1. a Rust-against-Rust parity test of the function against the `_C`
   translation it replaces, where upstream's SIMD is bit-exact with its C
   (`tests/wp18_*.rs`, `wp19_*.rs`, `wp20_*.rs`);
2. upstream's test scripts through the Rust-linked tools, which compare the
   default and `-noasm` runs by checksum (the existing baseline), and
   `tools/unit_dependencies.py --check --variant release-simd`, which sees
   the SIMD units' references (a portable unit's `Init` calling a SIMD
   unit's `Init` is the selection above, not a package reference).

Records of the differential tests that the scalar reference compares with the
`_c` translations because upstream's SIMD leaves upstream's C outside the
valid input domain (the VP8 transforms and loop filters of `tests/wp6_dsp.rs`,
the inverse transform and `TDisto` of `tests/wp10_dsp.rs`, the SharpYUV filter
row of `tests/wp5_dsp.rs`, `WebPConvertRGBA32ToUV` of `tests/wp4_yuv.rs`) run
the dispatch functions against `release-simd`. Where upstream's SIMD function
has undefined behavior on such inputs (the C `assert`s of `AddVector_SSE2`,
`AddVector_AVX2` and `ExtraCost_SSE41`), the record draws its inputs, when the
oracle is `release-simd`, from exactly the domain on which the variant upstream
selects at the run's level is defined, a sweep of every such size from the
smallest plus seeded random ones (`tests/wp11_lossless_enc.rs`, updated
2026-11-22: before, only the sizes the encoder passes).

**Upstream's own divergences.** Where upstream's SIMD function does not give
the C function's bytes, the port's SIMD build follows upstream's SIMD build
and its scalar build follows upstream's scalar build (decision D4). Until
2026-11-13 a variant that differed on inputs that valid streams and ordinary
API calls produce was not selected; that rule is replaced. Its one case, the
NEON rescaler export rows, which multiply with `vqrdmulhq_s32` by `scale >> 1`
(issues #79 and #80), is now selected on AArch64 as upstream selects it
(`src/dsp/rescaler_neon.rs`): scaled decoding and `WebPPictureRescale` on
AArch64 give upstream's NEON bytes, which differ from the scalar build's in a
few bytes by one. On inputs that only corrupt streams or
probes outside the valid domain produce (the VP8 transform and `NeedsFilter`
kernels in 16-bit lanes beyond coefficients of ±2048 and thresholds above
255), the variant is selected as upstream selects it: the port then matches
upstream's SIMD build, verified against `release-simd`, and the comparisons
with the reference oracle run the scalar path for exactly those cases, with
`VP8GetCPUInfo = NULL` on x86 and, on AArch64 where NEON is unconditional,
the DSP probe calling the `_c` function and the decode comparison skipping
its mutated streams with `simd` on while the scalar build keeps them; each
such test change is its own commit with the reason, and the SIMD module
records the functions and ranges under `# Checks not applicable`. The
valid-domain evidence is parity rule 2 with the 131 vectors, the encoder
matrix and the Rust-linked scripts.

**Benchmark.** `examples/dsp_bench` is the harness: no dependency, seeded
inputs, a fixed number of calls per measurement and the median of repeated
measurements, printing nanoseconds per call for the C translation and each
SIMD level the host has. Each package registers its module's cases there and
records the table (host, CPU, `rustc` version) in its pull request
description; the x86 variants, which have no x86 host here, are measured by
a non-gating job of the `Checks` workflow on the Linux runner. A variant
slower than the C translation is recorded, not removed or tuned: this is the
mechanical port; optimization is Ferrisma's later phase.

**Owner decision of 2026-11-15 (O7 of engine
[ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md)).**
The gate arrangement above is accepted: the `release` oracle gates the
scalar build only, the narrowed domains of the `release-simd` comparison,
the `oracle` feature reading `LIBWEBP_SIMD_LEVEL` in the CPU query, and the
full x86-64 gate of three levels by three profiles. Two conditions come
with it:

1. **The single exception to "never narrow a test domain."** A test domain
   may be narrowed only for the comparison with `release-simd`, only where
   upstream itself is undefined for the excluded inputs (its own C
   `assert`s, as in `AddVector_SSE2`, `AddVector_AVX2` and
   `ExtraCost_SSE41`, or undefined behavior), and only with that reason
   written in the test code next to the narrowed domain. The comparison of
   the scalar build with the `release` oracle keeps the full domain. This is
   the one exception ADR-0041 section 2 allows; it is not a general
   permission, and a difference, a run time or a defect of the port never
   justifies a narrower domain. The narrowed domains in the tree today
   (wp11 sizes, gradient unfilter with `prev == out`, the x86 rescaler with
   two or three channels) are accepted under this condition; whether each
   one carries its reason in the code was not re-checked with this
   amendment.
2. **Where the full gate runs.** The three x86-64 levels by three profiles
   run hosted on real x86-64 in the nightly: `nightly.yml` calls
   `webp-check.yml`, whose `oracle` job runs `tools/check.py --stage test
   --oracle-variant release-simd` on `ubuntu-latest` (`avx2`, `sse41`,
   `sse2` from `SIMD_MODES`, each in the dev, release and checked profiles
   from `PROFILES`) and on `macos-latest` (`neon`); read from the workflows
   on 2026-11-15, no run result checked. Locally under Rosetta 2 a change
   runs only what it affects.

## Consequences

The SIMD build on AArch64 and the scalar build no longer agree byte for byte
on scaled output; each agrees with the corresponding upstream build. The test
stage of `tools/check.py --oracle` runs one scalar and one (AArch64) or three
(x86-64) SIMD passes.

The library keeps `#![deny(unsafe_code)]` and a plain `cargo build`; the SIMD
modules add `unsafe` of two kinds only, each argued locally, and
`--no-default-features` builds the proven scalar translation. Callers see no
new API besides `features()`, the three functions that set the selection
and the feature flag; the C ABI's `-noasm`
contract holds through the pointer, which the C ABI crate carries into the
selection. CI grows by the scalar test passes. The
SIMD packages touch the portable modules' dispatch functions, so WP18 and WP20
can conflict there; the second to merge rebases, and the integrator checks
the merged tree as for every pair.

## Review triggers

Revisit when a SIMD function cannot be expressed with the two operations
above, when Rust stabilizes a portable SIMD type that could replace the
per-architecture modules, when the minimum Rust version is raised, or when
Ferrisma's measurements ask for tuning beyond the mechanical port.

## Amendment log

- 2026-11-15 — Owner decision on O7: the gate arrangement is accepted with
  the two conditions under "Upstream's own divergences" (the single
  exception for narrowed domains; the full x86-64 gate hosted in the
  nightly). Earlier changes are recorded in the header notes and the
  revised sections, dated in place.
- 2026-11-22 — The `release-simd` record of `tests/wp11_lossless_enc.rs`
  widened from the encoder's sizes to every size upstream's selected
  variant is defined for, per level and architecture (O7, condition 1).
- 2026-11-22 — Owner decision on the gradient unfilter with the previous
  row as the output row (`prev == out`) in `tests/wp4_filters.rs`:
  "Unerreichbarkeit beweisen" (prove it unreachable). C defines that form
  (`WebPUnfilterFunc` has no `restrict`; `src/dsp/dsp.h` warns that the
  pointers may alias), upstream's `GradientUnfilter_SSE2` gives other bytes
  there than `GradientUnfilter_C`, and upstream's callers never pass it, so
  condition 1 (upstream undefined) does not cover the exclusion and no
  exception to O7 is granted. Instead the form is proven unreachable through
  the port's API: the `compile_fail` doctest of `webp_unfilters` (a shared
  `prev` and an exclusive `out` cannot be one row in safe Rust) and
  `tests/wp4_unfilter_aliasing.rs` (the alpha decoder in
  `src/dec/alpha_dec.rs` and `src/dec/vp8l_dec.rs` is the only caller and
  takes both rows from the halves of one `split_at_mut`; source guards on
  the callers, the dispatch to the SIMD entry points and their `unsafe`;
  decodes through both callers with a debug assertion in `webp_unfilters`
  that the rows do not overlap). The exclusion stays only in the
  `release-simd` comparison on x86, with that reason in the test code; the
  scalar comparison with `release` and the AArch64 `release-simd`
  comparison (upstream keeps the C gradient unfilter there) keep the full
  domain. This settles the `prev == out` item of the narrowed domains listed
  under condition 1.
- 2026-12-09 — Resolution of issue #77 ("SIMD variants slower than the
  vectorized C translation (31 of 109 x86 rows)"), recorded in
  [x86-simd-benchmark-2026-12-09.md](../x86-simd-benchmark-2026-12-09.md)
  (native Linux x86-64 `AMD EPYC 7763` baseline run `48349507923` vs final
  run `48358776194`, plus `AMD EPYC 9V74` Zen 4 cross-check `48357675177`):
  - **Recorded dispatch deviation (`VP8LPredictors[5..=10]`):** on x86,
    `VP8L_PREDICTORS_SSE2` (`src/dsp/lossless.rs`) keeps single-pixel
    `Average2`/`Average3`/`Average4` modes `5..=10` on the bit-identical
    32-bit SWAR C functions (`vp8l_predictor5_c`..`vp8l_predictor10_c`) to
    avoid GP↔XMM domain-crossing overhead, while modes `11..=13` stay on
    `lossless_sse2`. The unused `Predictor5..10_SSE2` helpers were removed
    from `src/dsp/lossless_sse2.rs`.
  - **Bit-exact intrinsic rewrites:** direct 32-bit SSE2/SSE4.1 converters
    without planar byte-unpack transposes (`lossless_sse2.rs`, `yuv_sse2.rs`,
    `yuv_sse41.rs`; `vp8l32b_to_planar_sse2` removed from `common_sse2.rs`),
    packed GP-register histogram indexing without stack store-to-load
    forwarding stalls (`lossless_enc_sse2.rs`, `lossless_enc_sse41.rs`,
    `lossless_enc_avx2.rs`, `enc_sse2.rs`, `enc_sse41.rs`), off-critical-path
    chunk broadcast in `PredictorAdd1_AVX2`, `_mm_blendv_epi8` in
    `PredictorAdd11_AVX2`, 3-op unsigned saturating byte deltas in
    `PredictorAdd12_AVX2`, and static `VP8_PRED_*_SSE2` table dispatch in
    `dec.rs`. All remain 100% bit-identical to upstream `libwebp` v1.6.0 at
    every SIMD level and use zero inline assembly (engine ADR-0044).
  - **Kept upstream selection (`VP8LCombinedShannonEntropy`):** SSE2 and AVX2
    dispatch is retained with SIMD zero-chunk skipping (`bits == 0`), an
    all-`<256` `S_LOG2_TABLE` fast path, and branchless `<65536` non-zero
    evaluation (`fast_s_log2_u16_branchless`); AVX2 is within 4.4% of C on
    `dsp_bench`'s dense synthetic input while preserving the zero-chunk skip
    advantage on sparse real-world lossless histograms.
- 2026-12-24 — Encoder tuning beyond the mechanical port, the last review
  trigger above. The outputs stay identical; every change is a listed
  deviation of its module:
  - **`GetResidualCost` (NEON, SSE2):** the variants compute the 16 positions
    in the cost table in vectors and add the entries
    (`residual_cost_at`, `src/dsp/cost.rs`), instead of following a row
    pointer that depends on the previous level. They assume
    the row mapping of `VP8CalculateLevelCosts`, so callers outside the crate
    can no longer write `remapped_costs`.
  - **`VP8PutBit` in `VP8EmitTokens`:** `BitRun`
    (`src/utils/bit_writer_utils.rs`) holds the coder state in locals and
    selects the interval without a branch.
  - **`AccumulateRGB`:** slices and one lookup of the lazily built gamma tables
    per row pair.
  - **Alternative:** keep the mechanical form. It took as long as C on a
    hosted AArch64 runner and 1.23 times as long on x86-64; see the
    [measurement](../../../../docs/benchmarks/webp-lossy-encoder-2026-12-24.md).
  - **Re-evaluation trigger:** a libwebp update that changes one of the three
    functions, or a hosted measurement in which the port is slower than C again.
- 2026-12-28 — Specialize the single-block `IsFlat` test of the intra4
  encoder search (#751). On x86 with `features().sse2`, signed saturation
  preserves which levels are zero. Mask off DC and sum fifteen byte flags
  with SSE2. On AArch64, sum the signed NEON comparison masks directly.
  The sum fits in a signed halfword for one block. The scalar implementation,
  disabled x86 dispatch and multi-block paths stay as before. Both variants
  use the existing bounded loads. The alternative of keeping a branch per
  AC level on x86 is slower in the [seeded mixed-block
  benchmark](../single-block-flatness.md). Revisit this deviation if the
  score ceases to be a count, upstream changes the block layout, or a
  representative native benchmark shows a regression.
