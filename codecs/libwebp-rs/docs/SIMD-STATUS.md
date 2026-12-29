# SIMD status

Updated: 2026-12-09. The quality gate is decision D4 of the Ferrisma owner
decisions and [ADR 0008](adr/0008-simd-modules.md): the port's scalar build is
bit-identical to libwebp's scalar build (`WEBP_ENABLE_SIMD=OFF`, oracle variant
`release`), and the port's SIMD build is bit-identical to libwebp's SIMD build
(`release-simd`) at the same instruction-set level, per target.
`python3 tools/check.py --oracle` runs both; `--arch x86_64` runs the x86-64
build on an ARM64 Mac under Rosetta 2 with `ROSETTA_ADVERTISE_AVX=1`.

## Gate modes

| Target | Mode | Port | Oracle | `LIBWEBP_SIMD_LEVEL` |
| --- | --- | --- | --- | --- |
| AArch64 | scalar | `--no-default-features` | `release` | — |
| AArch64 | `neon` | default features | `release-simd` (NEON) | `neon` |
| x86-64 | scalar | `--no-default-features` | `release` | — |
| x86-64 | `avx2` | default features | `release-simd` (SSE2, SSE4.1, AVX2) | `avx2` |
| x86-64 | `sse41` | default features | `release-simd` | `sse41` |
| x86-64 | `sse2` | default features | `release-simd` | `sse2` |

`avx2` is what an AVX2 machine selects, including the SSE2 and SSE4.1 kernels
that libwebp falls back to where it has no AVX2 variant; `sse41` and `sse2` are
what machines without AVX2 or without SSE4.1 select. Both sides cap the CPU
query at the level: `tools/oracle/probe_support/simd_level.c` wraps libwebp's
`VP8GetCPUInfo` before `main` in every oracle executable, and the port's x86
query applies the same rule with the `oracle` feature.
`tests/dispatch_features.rs` fails if the host reports less than the mode asks
for.

A kernel counts as proven SIMD-against-SIMD at a level when the differential
suite passes in that mode with the kernel selected; the suite reaches each
module through the tests named below. Per-kernel coverage was not measured:
a kernel that only very wide or very narrow inputs reach can be selected but
not exercised.

## AArch64 (NEON)

All NEON translations of libwebp v1.6.0 are selected as libwebp selects them,
including, since 2026-11-13, `RescalerExportRowExpand_NEON` and
`RescalerExportRowShrink_NEON` (issues #79, #80), which differ from libwebp's
C by one in a few bytes and now match libwebp's NEON build. Modules:
`alpha_processing_neon`, `cost_neon`, `dec_neon`, `enc_neon`, `filters_neon`,
`lossless_neon`, `lossless_enc_neon`, `rescaler_neon`, `upsampling_neon`,
`yuv_neon`, `sharpyuv_neon`.

Proven on AArch64 (native, my run of `python3 tools/check.py --stage test
--oracle` on 2026-11-13, after the #252 probe fix): the `neon` mode 411 tests
passed, 0 failed, and the scalar mode 368 passed, 0 failed, in each of the
dev, release and checked profiles (2,337 in all).

## x86-64

| Module | libwebp file | Level | Status |
| --- | --- | --- | --- |
| `dec_sse2`, `dec_sse41` | `dec_sse2.c`, `dec_sse41.c` | SSE2, SSE4.1 | translated (WP18), gated |
| `lossless_sse2`, `lossless_sse41`, `lossless_avx2` | `lossless_*.c` | SSE2, SSE4.1, AVX2 | translated (WP18), gated |
| `upsampling_sse2`, `upsampling_sse41` | `upsampling_*.c` | SSE2, SSE4.1 | translated (WP18), gated |
| `yuv_sse2`, `yuv_sse41` | `yuv_*.c` | SSE2, SSE4.1 | translated (WP18), gated |
| `alpha_processing_sse2`, `alpha_processing_sse41` | `alpha_processing_*.c` | SSE2, SSE4.1 | translated (WP18), gated |
| `filters_sse2` | `filters_sse2.c` | SSE2 | translated (WP18), gated |
| `rescaler_sse2` | `rescaler_sse2.c` | SSE2 | translated (WP18), gated |
| `lossless_enc_sse2`, `lossless_enc_sse41`, `lossless_enc_avx2` | `lossless_enc_*.c` | SSE2, SSE4.1, AVX2 | translated 2026-11-13 (#89), gated |
| `enc_sse2`, `enc_sse41` | `enc_sse2.c`, `enc_sse41.c` | SSE2, SSE4.1 | translated 2026-11-13 (#89), gated |
| `cost_sse2` | `cost_sse2.c` | SSE2 | translated 2026-11-13 (#89), gated |
| `ssim_sse2` | `ssim_sse2.c` | SSE2 | translated 2026-11-13 (#89), gated |
| `sharpyuv_sse2` | `sharpyuv/sharpyuv_sse2.c` | SSE2 | translated 2026-11-13 (#89), gated |

No x86 SIMD file of libwebp v1.6.0 remains untranslated; libwebp has no
AVX-512 code. The encoder variants also have the Rust-against-Rust parity test
`tests/wp19_parity.rs`.

Proven under Rosetta 2, as reported in #89 on 2026-11-13 for `54a0c458`:
the scalar, `avx2`, `sse41` and `sse2` modes pass in the dev, release and
checked profiles, 4,488 tests passed, 0 failed. This replaces the earlier
partial record (interrupted scalar mode, `wp5_cpu` failures before
`simd_level_sharpyuv.c`). Rosetta 2 does not fault on misaligned SSE loads,
so this result could not show #252 (below). On `9fcc9d16` (branch `v1/webp-hotspots`, 2026-11-15, after the
#226 and #77 changes) the complete gate under Rosetta 2 passed again:
scalar 1,107 and `avx2`, `sse41` and `sse2` 1,131 each, 4,500 passed,
0 failed; the SIMD counts per level equal the hosted run's below.

Native Linux x86-64: hosted run
[43471093624](https://github.com/sebastian-software/ferrisma/actions/runs/43471093624)
(`WEBP: Checks`, branch `v1/webp` at `690ad251`, whose `codecs/libwebp-rs`
tree is identical to `main`'s at `5004f34e`), job `WEBP: Oracle
(ubuntu-latest)`, passed the `release-simd` gate at `avx2`, `sse41` and
`sse2`, 1,131 tests each, 0 failed; every job of the run passed. It was the
first native run of `sse41` and `sse2`. The run before it (nightly
43401560676 on `dbf7b095`, Clang 21.1.8, #252) had failed at `avx2` because
the `wp10/dsp` probe crashed (SIGSEGV): it handed libwebp's SSE2 luma
predictors left and top rows at arbitrary byte offsets, which `enc_sse2.c`
reads with `_mm_load_si128` (`movdqa`), while libwebp's encoder always passes
32-byte aligned rows. The cause was the probe, not libwebp or the port; the
probe now copies the same bytes into aligned rows (2026-11-13).

## Whole-pipeline gate

The [AArch64 WebP encode measurement](../../../docs/benchmarks/webp-aarch64-encoder-2026-12-04.md)
records the remaining encoder helper change from #226. Both measured photos
encode faster and produce identical bytes to the before build and pinned C.
The [lossy encoder measurement of 2026-12-24](../../../docs/benchmarks/webp-lossy-encoder-2026-12-24.md)
compares the port with libwebp's SIMD build after the bit writer, the residual
cost and the RGB import were rewritten; all outputs are identical.

`tests/wp13_conformance.rs` (replacing the retired `abi/tests/wp13_tools.rs`,
2026-12-29, issue #743) runs in every gate mode, so in each `release-simd` mode
it compares the port's SIMD encoder directly against libwebp's SIMD `cwebp` at
the same capped level: the three `test_cwebp.sh` option sets, by default and
with `-noasm`, and the 38-entry option matrix.
`build_features_follow_the_oracle_variant` fails if a SIMD gate mode runs
without the `simd` feature or without a SIMD oracle. Earlier local run, `neon`
mode (2026-11-13, via `wp13_tools`): 140 inputs,
280 identical outputs in each of the three `test_cwebp.sh` sets and 405
identical matrix runs; no difference from libwebp's SIMD build. The x86-64
modes ran this test under Rosetta in the 4,488 above, and natively as part of
the test stage of run 43471093624.

## Not covered

- Native x86-64 runs on one hosted Linux machine type (run 43471093624);
  Rosetta 2, the local x86-64 check, emulates AVX2 and ignores SSE alignment
  faults, so only the hosted runs can show an alignment defect.
- Issue #89 (WP19) and issue #77 (x86 SIMD rows slower than C): complete. The
  full native Linux x86-64 157-row (109 decoder + 48 encoder) `dsp_bench`
  before-vs-after measurement on `AMD EPYC 7763` (runs `48349507923` and
  `48358776194`, plus `AMD EPYC 9V74` cross-check `48357675177`), the
  whole-decode/whole-encode parity verification (`examples/cli_bench.rs`), and
  the per-row decisions and `VP8LPredictors[5..=10]` deviation are recorded in
  [x86-simd-benchmark-2026-12-09.md](x86-simd-benchmark-2026-12-09.md) and the
  2026-12-09 amendment of [ADR 0008](adr/0008-simd-modules.md).
- On the x86-64 cross build on macOS the oracle's tools read no PNG, JPEG, TIFF
  or GIF (the host's libraries are ARM64 only); the tool tests pick their
  inputs by what the oracle's `cwebp` reads.
