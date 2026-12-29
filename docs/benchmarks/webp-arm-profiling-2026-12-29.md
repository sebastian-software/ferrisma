# WebP lossy encoder on Apple Silicon (AArch64)

Live AArch64 comparison and CPU profile of Ferrisma's `ferrisma-libwebp` lossy
WebP encoder (with NEON and single-block intra4 flatness from
`3164aeca` / #758) against the pinned upstream C `libwebp` v1.6.0 (`4fa21912`)
on an Apple M1 Ultra. This closes the native ARM64 measurement and oracle gap
left open in [single-block-flatness.md](../../codecs/libwebp-rs/docs/single-block-flatness.md)
and the ARM64 profiling follow-up in issue #744.

- **Bit-exactness:** Across 17 `(input, quality, method)` settings covering
  49 `(setting, build, thread)` lane configurations on two committed
  photographs (339 timed outputs, 388 including warm-ups), every tested build
  and thread mode produced byte-identical WebP files within each setting. In
  the release test pass on native AArch64 NEON, all 8 tests that invoke the
  external `release-simd` C oracle (`wp10_dsp` and `wp10_encode`) and all 12
  Rust NEON-versus-portable parity tests (`wp10_dsp`, `wp20_enc`, `wp20_cost`)
  passed, along with the scalar `--no-default-features` single-block test.
- **Throughput (`q=75, m=4`, 1 thread):** Direct `ferrisma-libwebp`
  (`cli_bench`) takes **1.09×–1.19×** the encode time of C `cwebp` NEON across
  `480×640` through `4032×3024` (**1.10×–1.17×** with fat LTO and
  `codegen-units=1`), while using ~30% less peak RSS (`70.3 MiB` vs.
  `102.8 MiB` at 12 MP). On the 12 MP `dog` photo, the single-threaded ratio
  improved from `1.23×` on [December 4](webp-aarch64-encoder-2026-12-04.md) to
  `1.19×` default (`1.17×` fat LTO).
- **Single-block flatness (`#758`):** In `dsp_bench` on native M1 Ultra,
  Rust NEON `IsFlat_I4_x256` runs in `356.1 ns` vs. `1,446.6 ns` for Rust's
  portable scalar (`_c`) implementation (**4.06×** faster). Because
  `enc_neon::is_flat` is `#[inline]`, `cli_bench` has no standalone
  single-block `is_flat` symbol; its time is folded into its callers.
- **Profiled hot spots:** In `sample` runs on 12 MP `dog` (`m=4`), Rust
  spends fewer samples than C NEON in `GetResidualCost` (`251` vs. `302`) and
  in token/bit emission (`81` in `vp8_emit_tokens` vs. `135` in `VP8PutBit` +
  `Flush`), while spending substantially more samples in
  `quantize_block_neon` / `quantize2_blocks` (`326` vs. `111`), `i_transform`
  + out-of-line `add4x4_neon` (`231` vs. `136`), `vp8_set_residual_coeffs`
  (`50` vs. `6`), and `f_transform_neon` (`228` vs. `180`). Separately,
  `dsp_bench` shows Rust NEON `VP8CollectHistogram` is `1.20×` slower than
  the Rust `_c` entry-point baseline `collect_histogram_c` (`425.9 ns` vs.
  `353.9 ns`; in the default NEON build both call `f_transform_neon`). At
  `m=6`, `trellis_quantize_block` accounts for `53.8%` of Rust top-of-stack
  samples (`1,208` vs. `1,016` in C).
- **Responsive pipeline & ICC overhead:** In end-to-end `ferrisma` CLI renders
  of `dog` (`q=75, m=4`, 1 thread), encode is `13.4%` of wall time at `320×427`
  (`11.8 / 88.0 ms`) and `61.0%` at `1200×1600` (`143.2 / 234.7 ms`). The
  pinned `3,024`-byte `sRGB2014` `ICCP` chunk plus `18`-byte `VP8X` header
  (`3,050` bytes total container overhead) represents `5.26%–11.30%` of
  thumbnail (`<=480` px wide) file bytes across methods `0/4/6`
  (`6.11%–10.64%` at method 4), dropping to `1.63%` at `1200×1600` and `0.45%`
  at `2880×3840`.

## Environment and method

| Item | Value |
| --- | --- |
| Ferrisma revision | `bb7aa831` (includes `3164aeca` / #758) |
| Pinned `libwebp` | v1.6.0 (`4fa21912338357f89e4fd51cf2368325b59e9bd9`) |
| Host | Apple M1 Ultra (20 cores: 16 P + 4 E, 64 GiB RAM), macOS 27.3.1 (`arm64`) |
| C toolchain | Apple Clang 21.0.0 (`clang-2100.5.3.3`), CMake 4.5.2, `-O3 -DNDEBUG -ffp-contract=off` |
| Rust toolchain | `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`, LLVM 23.1.1 |
| PPM decoder | `djpeg` from libjpeg-turbo 3.2.2 (`build 20261215`) |
| Runner | [run_interleaved.py](../../scripts/bench/ci-perf/run_interleaved.py), fresh process per sample, alternating forward/reverse order, `LC_ALL=C` |
| Host load | 1-minute load average `4.4–8.2` across the 20 cores during the benchmark runs |

Two Rust encoder harnesses are reported separately because they exercise
different API boundaries:

- **`cli_bench` (direct Rust):** `codecs/libwebp-rs/examples/cli_bench.rs`
  calls `webp::api::encode::Encoder::encode_to` directly, matching how
  `ferrisma` invokes `ferrisma-libwebp`. Built in both Cargo's default release
  profile and with `CARGO_PROFILE_RELEASE_LTO=fat` and
  `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`. It encodes at quality 75, method 4.
- **`rs_cwebp` (C ABI consumer build):** Unmodified upstream `cwebp` linked
  against `ferrisma-libwebp-abi` (`build/oracle/release-simd/probes/wp12/cwebp`,
  default release profile). It accepts the same CLI flags (`-m 0/4/6`,
  `-q 75/80`, `-mt`) and uses the same `-v` timer as C `cwebp`. Comparing
  `rs_cwebp` with `cli_bench` measures the total C-ABI-harness versus
  direct-Rust difference—including `abi/src/encode.rs` deviation 1 (copying
  `WebPPicture`'s internal YUV block into Rust storage and back per call), C
  writer callbacks, and harness differences—rather than isolating picture-copy
  cost alone. Both `cli_bench` and `rs_cwebp` are run side by side at every
  width for `q=75, m=4` so the observed harness delta is explicit.

All encoder timers exclude PPM disk read and RGB→YUV import (`cwebp -v`
"Time to encode picture", 1 ms resolution; `cli_bench` `Instant` around
`encode_to` + flush). Peak RSS is `/usr/bin/time -l` `maximum resident set size`
for the whole process.

## Full 12 MP reference (`dog`, 4032×3024, `q=75, m=4`)

Input: committed `dog_exif_extended_xmp_icc.jpg` decoded with `djpeg -ppm`
(SHA-256 `35061de922fa21565b3f21d7d7ba413a2d9fb8e00b780fcc3da63e4b9a2b9aa7`,
same input as [webp-aarch64-encoder-2026-12-04.md](webp-aarch64-encoder-2026-12-04.md)).
One warm-up and seven interleaved repetitions across all seven lanes.

| Lane | Threads | Median encode | Min–Max | Ratio vs. C NEON 1T | Peak RSS |
| --- | ---: | ---: | ---: | ---: | ---: |
| Pinned C, scalar (`WEBP_ENABLE_SIMD=OFF`) | 1 | 1,218.0 ms | 1,203–1,240 ms | 1.703× | 102.8 MiB |
| Pinned C, NEON | 1 | 715.0 ms | 703–739 ms | 1.000× | 102.8 MiB |
| Pinned C, NEON (`-mt`) | 2 | 676.0 ms | 671–681 ms | 0.945× | 102.7 MiB |
| Rust `cli_bench`, NEON (default release) | 1 | 849.6 ms | 841.5–854.0 ms | 1.188× | 70.3 MiB |
| Rust `cli_bench`, NEON (fat LTO, `cgu=1`) | 1 | 836.0 ms | 831.6–840.5 ms | 1.169× | 70.1 MiB |
| Rust `rs_cwebp`, NEON (C ABI) | 1 | 887.0 ms | 865–895 ms | 1.241× | 122.8 MiB |
| Rust `rs_cwebp`, NEON (C ABI, `-mt`) | 2 | 827.0 ms | 820–834 ms | 1.157× | 123.0 MiB |

All 49 timed outputs (7 lanes × 7 reps) were byte-identical: `762,896` bytes,
SHA-256 `ff5f2d22f158f5eab25c1dd5da475279bbea08677df467a9751eaf1877f02c11`.
Relative to the December 4 run on the same M1 Ultra (`836.7 / 679 ms = 1.232×`),
the interleaved Rust/C NEON ratio tightened from `1.232×` to `1.188×` default
(`1.169×` fat LTO). Fat LTO saved `1.6%` here; `-mt` saved `5.5%` in C and
`6.8%` in Rust `rs_cwebp`. Relative to direct `cli_bench`, the `rs_cwebp`
C-ABI harness was `37.4 ms` (`+4.4%`) slower and `+52.5 MiB` higher in peak
RSS.

## Responsive widths, methods, and qualities

Inputs: upright responsive renditions of `dog_exif_extended_xmp_icc.jpg`
(`480×640`, `800×1067`, `1200×1600`, `1920×2560`, generated deterministically
via `ferrisma --use-rendered-icc --webp-lossless` and decoded with `dwebp -ppm`),
full `dog` (`4032×3024`), and a second independent committed photograph,
`codecs/libjxl-rs/tests/data/decode-test/flower.png.im_q85_420.jpg` (`2268×1512`,
decoded with `djpeg -ppm`).

### Width sweep at default `q=75, m=4` (1 thread, 7 reps after 1 warm-up)

| Input | MP | C NEON | Rust `cli_bench` (ratio) | Rust fat LTO (ratio) | Rust `rs_cwebp` (vs. `cli_bench`) | Output bytes | Byte-identical |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `dog` 480×640 | 0.31 | 23.0 ms | 25.1 ms (1.092×) | 25.5 ms (1.108×) | 26.0 ms (+0.9 ms) | 46,860 | yes |
| `dog` 800×1067 | 0.85 | 59.0 ms | 65.5 ms (1.111×) | 65.3 ms (1.106×) | 68.0 ms (+2.5 ms) | 102,822 | yes |
| `dog` 1200×1600 | 1.92 | 122.0 ms | 139.8 ms (1.146×) | 138.7 ms (1.137×) | 146.0 ms (+6.2 ms) | 184,250 | yes |
| `dog` 1920×2560 | 4.92 | 297.0 ms | 348.1 ms (1.172×) | 344.3 ms (1.159×) | 365.0 ms (+16.9 ms) | 358,508 | yes |
| `flower` 2268×1512 | 3.43 | 201.0 ms | 239.8 ms (1.193×) | 235.6 ms (1.172×) | 253.0 ms (+13.2 ms) | 210,648 | yes |
| `dog` 4032×3024 | 12.19 | 715.0 ms | 849.6 ms (1.188×) | 836.0 ms (1.169×) | 887.0 ms (+37.4 ms) | 762,896 | yes |

Peak RSS stayed lower for direct `cli_bench` across all larger widths (for
example `14.4 MiB` vs. `19.2 MiB` at `1200×1600`, `30.6 MiB` vs. `43.6 MiB` at
`1920×2560`, and `21.8 MiB` vs. `30.4 MiB` on `flower`). Across these six
inputs at `q=75, m=4`, `rs_cwebp` ran `+0.9` to `+37.4 ms` (`+3.5%` to `+5.5%`)
longer than direct `cli_bench`.

### Method (`m=0/4/6`) and quality (`q=75/80`) sweep (1 thread, `cwebp` vs. `rs_cwebp`)

Seven repetitions after one warm-up (five repetitions for `dog 4032×3024` at
`m=6`). All rows below compare C `cwebp` against the `rs_cwebp` C-ABI consumer
build; direct `cli_bench` only supports `q=75, m=4`, so non-default method and
quality ratios are reported for the `rs_cwebp` harness only and are not
extrapolated to direct `ferrisma-libwebp`.

| Input | Quality / Method | C NEON (min–max) | Rust `rs_cwebp` (min–max) | `rs_cwebp` / C | Output bytes | Byte-identical |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| `dog` 480×640 | `q=75, m=0` | 7.0 ms (7–7) | 8.0 ms (8–8) | 1.143× | 54,982 | yes |
| `dog` 480×640 | `q=75, m=4` | 23.0 ms (23–24) | 26.0 ms (26–27) | 1.130× | 46,860 | yes |
| `dog` 480×640 | `q=75, m=6` | 50.0 ms (50–50) | 59.0 ms (59–59) | 1.180× | 44,026 | yes |
| `dog` 1200×1600 | `q=75, m=0` | 32.0 ms (32–33) | 39.0 ms (39–39) | 1.219× | 229,704 | yes |
| `dog` 1200×1600 | `q=75, m=4` | 122.0 ms (122–125) | 146.0 ms (146–148) | 1.197× | 184,250 | yes |
| `dog` 1200×1600 | `q=80, m=4` | 130.0 ms (130–132) | 152.0 ms (152–155) | 1.169× | 226,530 | yes |
| `dog` 1200×1600 | `q=75, m=6` | 241.0 ms (239–241) | 287.0 ms (286–288) | 1.191× | 176,120 | yes |
| `flower` 2268×1512 | `q=75, m=0` | 47.0 ms (47–48) | 61.0 ms (59–61) | 1.298× | 282,788 | yes |
| `flower` 2268×1512 | `q=75, m=4` | 201.0 ms (196–202) | 253.0 ms (246–254) | 1.259× | 210,648 | yes |
| `flower` 2268×1512 | `q=80, m=4` | 207.0 ms (207–208) | 255.0 ms (255–255) | 1.232× | 257,026 | yes |
| `flower` 2268×1512 | `q=75, m=6` | 322.0 ms (321–330) | 386.0 ms (385–395) | 1.199× | 205,328 | yes |
| `dog` 4032×3024 | `q=75, m=0` | 163.0 ms (162–189) | 207.0 ms (198–254) | 1.270× | 960,518 | yes |
| `dog` 4032×3024 | `q=80, m=4` | 771.0 ms (758–780) | 932.0 ms (912–949) | 1.209× | 1,023,214 | yes |
| `dog` 4032×3024 | `q=75, m=6` | 1,195.0 ms (1,187–1,200) | 1,436.0 ms (1,434–1,442) | 1.202× | 667,232 | yes |

Quality 80 tracked quality 75 closely (`1.17×–1.23×` in `rs_cwebp`). For
end-to-end Rust timings at `m=0/4/6`, see the `ferrisma` CLI table below (whose
`encode_us` includes RGB→YUV import and `ICCP` muxing and therefore is not
directly comparable to `cwebp -v`'s encode-only timer).

## Native ARM64 DSP microbenchmarks (`dsp_bench`)

`dsp_bench` compares Rust's `_c` entry-point translations against Rust NEON
inside the same default-features (`simd`) binary, not against the upstream C
library. Ten of the twelve `_c` baselines below are pure scalar Rust
implementations (including `IsFlat_I4_x256` and `IsFlat`). Two `_c`
entry-point baselines—marked with `*`—still dispatch to NEON helpers in a
default `simd` build: `quantize2_blocks_c` calls `vp8_enc_quantize_block`
(`quantize_block_neon`) twice, and `collect_histogram_c` calls
`vp8f_transform` (`f_transform_neon`) before its scalar histogram loop. Values
are the median of three runs of `target/release/examples/dsp_bench enc_neon cost_neon`
(each run itself takes the median of 9 measurements of 2,000 calls):

| Module | Kernel | Rust `_c` baseline | Rust NEON | NEON vs. Rust `_c` |
| --- | --- | ---: | ---: | ---: |
| `quant` | `IsFlat_I4_x256` (#758) | 1,446.6 ns | 356.1 ns | 4.06× faster |
| `quant` | `IsFlat` (16 blocks) | 96.5 ns | 18.5 ns | 5.22× faster |
| `cost` | `VP8SetResidualCoeffs` | 4.0 ns | 3.6 ns | 1.11× faster |
| `cost` | `VP8GetResidualCost` | 19.7 ns | 15.0 ns | 1.31× faster |
| `enc` | `VP8ITransform` | 41.7 ns | 13.1 ns | 3.18× faster |
| `enc` | `VP8FTransform` | 19.6 ns | 7.8 ns | 2.51× faster |
| `enc` | `VP8FTransformWHT` | 11.9 ns | 7.3 ns | 1.63× faster |
| `enc` | `VP8EncQuantizeBlock` | 21.1 ns | 5.3 ns | 3.98× faster |
| `enc` | `VP8EncQuantize2Blocks`\* | 10.9 ns | 9.2 ns | 1.18× faster |
| `enc` | `VP8TDisto4x4` | 18.3 ns | 7.2 ns | 2.54× faster |
| `enc` | `VP8TDisto16x16` | 277.1 ns | 95.2 ns | 2.91× faster |
| `enc` | `VP8CollectHistogram`\* | 353.9 ns | 425.9 ns | **1.20× slower** |

\* In a default `simd` build, `quantize2_blocks_c` dispatches to
`quantize_block_neon` and `collect_histogram_c` dispatches to
`f_transform_neon`, so those two `_c` rows are not pure scalar baselines.

Every measured Rust NEON encoder kernel beats its Rust `_c` entry-point
baseline except `VP8CollectHistogram`, where `collect_histogram_neon`
(`395.8–429.6 ns`) is `1.20×` slower than `collect_histogram_c`
(`333.1–379.6 ns`) even though both call `f_transform_neon`.

## Hot-spot profile (`sample` and AArch64 disassembly)

Collected on `dog 4032×3024` (`q=75`) with macOS `/usr/bin/sample` at a 1 ms
interval, summed across repeated runs and demangled with `rustfilt`.

Two caveats apply when reading top-of-stack counts across C and Rust binaries:

1. `sample`'s `Sort by top of stack` section omits symbols with fewer than 5
   samples in an individual run, so low-count functions drop out of the summed
   totals.
2. Inlining shifts self-time between callees and callers across compilers and
   LTO settings. In particular, Clang inlines `Add4x4_NEON` into
   `ITransform_NEON` and `ReconstructIntra4` into `VP8Decimate`, and in Rust's
   `cli_bench`, `enc_neon::is_flat` is `#[inline]` so `nm` shows no standalone
   single-block `is_flat` symbol (only `webp::dsp::quant::is_flat_source16`).
   Sample counts below therefore show where CPU time concentrates rather than
   isolated per-function speedups.

### Method 4 self-time comparison (3 runs summed per binary)

| Functional area | C NEON (`cwebp`) | Rust NEON (`cli_bench`) | Sample delta |
| --- | ---: | ---: | --- |
| `VP8Decimate` + `Reconstruct*` (self) | 301 (20.1%) | 449 (22.6%) | +148 |
| `QuantizeBlock` + `Quantize2Blocks` | 111 (7.4%) | 326 (16.4%) | +215 |
| `GetResidualCost` | 302 (20.2%) | 251 (12.6%) | −51 |
| `FTransform` | 180 (12.0%) | 228 (11.5%) | +48 |
| `ITransform` (+ `add4x4_neon`) | 136 (9.1%) | 231 (11.6%) | +95 |
| `Disto4x4` + `Disto16x16` | 126 (8.4%) | 164 (8.3%) | +38 |
| `VP8EmitTokens` / `VP8PutBit` + `Flush` | 135 (9.0%) | 81 (4.1%) | −54 |
| `VP8RecordCoeffTokens` | 70 (4.7%) | 60 (3.0%) | −10 |
| `CollectHistogram` | 41 (2.7%) | 53 (2.7%) | +12 |
| `SetResidualCoeffs` | 6 (0.4%) | 50 (2.5%) | +44 |
| Summed top-of-stack samples (`>=5`/run) | 1,495 | 1,987 | — |

With fat LTO (`cli_bench`, 3 runs, `1,845` total samples), `quantize_block_neon`,
`f_transform_neon`, `i_transform`, and `disto4x4` inline into `vp8_decimate`
(`499` samples) and `reconstruct_intra4` (`397` samples), trimming ~1.6% wall
time while leaving `vp8_get_residual_cost` (`306`), `vp8_collect_histogram`
(`166`, with `f_transform_neon` inlined), and `add4x4_neon` (`78`) visible.

### Method 6 and Method 0 self-time highlights

- **Method 6** (2 runs summed; `1,857` C samples vs. `2,247` Rust `rs_cwebp`
  samples): `TrellisQuantizeBlock` accounts for `1,016` samples (`54.7%`) in C
  and `1,208` samples (`53.8%`) in Rust (`+192` samples). Secondary gaps match
  method 4: `collect_histogram` (`99` vs. `35`), `i_transform` + `add4x4_neon`
  (`133` vs. `103`), `disto4x4` (`75` vs. `45`), and `vp8_set_residual_coeffs`
  (`24` vs. below the 5-sample reporting threshold in both runs).
- **Method 0** (5 runs summed; `325` C samples vs. `445` Rust `rs_cwebp`
  samples): bit emission counts (`VP8PutBit` + `PutCoeffs` + `VP8PutBitUniform`
  = `304` in C vs. `put_coeffs` = `284` in Rust, which inlines `vp8_put_bit`)
  are slightly lower in Rust, while inclusive `vp8_decimate` samples are `196`
  vs. `83` (`f_transform_neon` 44, `quantize2_blocks` 41, `i_transform` 18,
  `true_motion` 15, `collect_histogram` 15).

### Concrete code-level causes (follow-up targets; no codec changes in this PR)

Inspecting the generated AArch64 disassembly (`objdump -d`) and Rust sources
identifies five concrete follow-up targets:

1. **`quantize_block_neon` (`codecs/libwebp-rs/src/dsp/enc_neon.rs:955`):**
   Clang compiles C's `_QuantizeBlock_NEON` into a 53-instruction leaf function
   with paired `stp d0, d1` stores and a 6-instruction register-only nonzero
   check (`3 × orr.8b` + `fmov` + `cmp` + `cset`). Rust emits 87–91
   instructions on the non-panicking return paths (93 instructions before the
   cold panic blocks), saves/restores `x29/x30`, checks slice lengths 6
   separate times (`input` at 7 and 15; `out` at 3, 7, 11, and 15), and lowers
   the four `out[..].iter().any(|&v| v != 0)` loops into four `umov.h`
   NEON→GP transfers, three `ext.8b`, three `fmov`, five `ccmp`, and a branch.
   Hoisting `input[..16]` and `out[..16]` and computing nonzero in NEON
   registers (`vorrq_u16` + `vmaxvq_u16`) is the highest-leverage bit-exact
   target for method 4.
2. **`add4x4_neon` (`codecs/libwebp-rs/src/dsp/enc_neon.rs:242`):**
   C declares `Add4x4_NEON` `static WEBP_INLINE`. In Rust it is neither
   `#[inline]` nor length-hoisted, so it stays out of line even under fat LTO
   (`78` samples) and performs 12 slice bounds checks per 4×4 block inside its
   46-instruction hot body: 5 checks on `ref_` (`#3`, `#63`, `#67`, `#95`,
   `#99`) and 7 checks on `dst` (`#3`, `#31`, `#35`, `#63`, `#67`, `#95`,
   `#99`). Marking it `#[inline]` and hoisting a single slice check per buffer
   removes both the call overhead and the redundant checks.
3. **`vp8_set_residual_coeffs` (`codecs/libwebp-rs/src/dsp/cost.rs:380`, and
   `vp8_get_residual_cost` at `cost.rs:359`):**
   Although `cpu::refresh_features` (`codecs/libwebp-rs/src/dsp/cpu.rs:495–497`)
   is already `#[cold]` and `#[inline(never)]`, every call to
   `vp8_set_residual_coeffs` still executes a 6-register callee-save prologue
   (`stp x22,x21; x20,x19; x29,x30`) and an `ldapr` acquire load plus token
   check inside `cpu::features().query_neon` before branching to a
   7-instruction NEON body (`3.6 ns` in `dsp_bench`). Caching the selected
   dispatch choice per encoder (instead of re-querying atomics per 4×4 block)
   removes this overhead from both `vp8_set_residual_coeffs` and
   `vp8_get_residual_cost`.
4. **`collect_histogram_neon` (`codecs/libwebp-rs/src/dsp/enc_neon.rs:757`):**
   LLVM eliminates both the intermediate `[i16; 16]` stack array and any
   per-bin bounds checks on `distribution`, so the disassembly contains no
   intermediate stack round-trip or histogram bounds checks. Instead, each
   4×4 block performs 4 slice length checks on `ref_` and `pred` (plus a scan
   index check), runs the inlined `f_transform_neon`, and executes 16
   sequential `umov.h` NEON→GP lane extractions interleaved with scalar
   `ldr / add #1 / str` histogram increments on the stack. In `dsp_bench`,
   this NEON path is `1.20×` slower than the Rust `_c` entry-point baseline
   `collect_histogram_c` (`425.9 ns` vs. `353.9 ns`, where both call
   `f_transform_neon`), and in `sample` it takes `53` vs. `41` samples at
   `m=4` (`99` vs. `35` at `m=6`).
5. **`trellis_quantize_block` (`codecs/libwebp-rs/src/enc/quant_enc.rs`):**
   Accounts for over half of `m=6` top-of-stack samples (`1,208` vs. `1,016`
   in C); any `m=6`-specific tuning starts there.

## End-to-end responsive pipeline and small-output ICC overhead

Measured with `target/release/ferrisma` (`--use-rendered-icc --webp-quality=75
--transform-threads=1 --encoder-threads=1`) on `dog_exif_extended_xmp_icc.jpg`
(median of 5 runs after 1 warm-up per setting). Every output carries Ferrisma's
pinned `3,024`-byte `sRGB2014` `ICCP` chunk (`3,032` bytes framed) plus the
`18`-byte `VP8X` chunk (`3,050` bytes of extended-header + profile overhead).

| Output size | Method | Decode | Transform | Encode | Total | File bytes | `VP8 ` chunk | `ICCP+VP8X` share | Savings vs. 480 B v4 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 320×427 | 0 | 45.9 ms | 27.9 ms | 3.9 ms | 79.4 ms | 32,266 | 29,204 | 9.45% | 7.88% |
| 320×427 | 4 | 46.8 ms | 28.3 ms | 11.8 ms | 88.0 ms | 28,678 | 25,616 | 10.64% | 8.87% |
| 320×427 | 6 | 50.2 ms | 29.8 ms | 30.5 ms | 112.4 ms | 26,990 | 23,928 | 11.30% | 9.43% |
| 480×640 | 0 | 46.0 ms | 28.9 ms | 7.7 ms | 84.3 ms | 58,032 | 54,970 | 5.26% | 4.38% |
| 480×640 | 4 | 45.8 ms | 29.0 ms | 24.7 ms | 101.4 ms | 49,910 | 46,848 | 6.11% | 5.10% |
| 480×640 | 6 | 50.4 ms | 30.7 ms | 60.6 ms | 143.4 ms | 47,076 | 44,014 | 6.48% | 5.40% |
| 800×1067 | 4 | 48.1 ms | 34.9 ms | 67.8 ms | 151.7 ms | 105,872 | 102,810 | 2.88% | 2.40% |
| 1200×1600 | 0 | 46.6 ms | 42.7 ms | 39.4 ms | 130.1 ms | 232,754 | 229,692 | 1.31% | 1.09% |
| 1200×1600 | 4 | 47.3 ms | 42.4 ms | 143.2 ms | 234.7 ms | 187,300 | 184,238 | 1.63% | 1.36% |
| 1200×1600 | 6 | 48.7 ms | 43.1 ms | 285.2 ms | 380.5 ms | 179,170 | 176,108 | 1.70% | 1.42% |
| 1920×2560 | 4 | 47.8 ms | 59.6 ms | 347.8 ms | 457.2 ms | 361,558 | 358,496 | 0.84% | 0.70% |
| 2880×3840 | 4 | 47.7 ms | 89.2 ms | 763.9 ms | 902.8 ms | 674,778 | 671,716 | 0.45% | 0.38% |

Two practical takeaways for responsive delivery (#744):

- For thumbnails (`<=480` px wide), single-threaded JPEG decode + resize
  (`~75 ms`) outweighs WebP `m=4` encode (`11.8–24.7 ms`), whereas total
  `ICCP+VP8X` container overhead (`3,050` bytes) is `5.26%–11.30%` of file
  bytes across methods `0/4/6` (`6.11%–10.64%` for method 4 alone). Replacing
  the `3,024`-byte `sRGB2014` payload with the `480`-byte compact sRGB v4
  fixture (`2,544` bytes saved) would trim `5.10%` on `dog 480×640` at `m=4`
  (a separate metric from total `ICCP+VP8X` share; [webp-icc-2026-12-28.md](webp-icc-2026-12-28.md)
  measured `7.11%` aggregate compact-v4 savings across three 480-px-wide
  photos and retained `sRGB2014` because compact profiles shifted 2.15% of
  Display P3 pixels by 1 code value in LittleCMS).
- From `1200` px upward, WebP encode is `61%–85%` of total single-threaded
  pipeline time at `m=4`. Dropping from `m=4` to `m=0` at `1200×1600` cuts
  encode time by `3.6×` (`143.2 → 39.4 ms`) and total wall time by `44.6%`
  (`234.7 → 130.1 ms`), at a `+24.3%` file-size cost (`187,300 → 232,754`
  bytes).

## Native ARM64 correctness checks

All native AArch64 tests passed:

```sh
cargo test --locked -p ferrisma-libwebp --no-default-features --test wp10_dsp single_block
LIBWEBP_ORACLE_DIR="$PWD/codecs/libwebp-rs/build/oracle/release-simd" \
  LIBWEBP_SIMD_LEVEL=neon \
  cargo test --locked --release -p ferrisma-libwebp --features oracle \
    --test wp10_dsp --test wp10_encode --test wp20_enc --test wp20_cost
```

Breakdown of the 20 release tests:

- **8 external C oracle tests (`release-simd`, `LIBWEBP_SIMD_LEVEL=neon`):**
  `1/1` `wp10_dsp::encoder_dsp_matches_the_c_functions` and `7/7`
  `wp10_encode` tests passed.
- **12 Rust NEON-versus-portable parity tests:** `1/1`
  `wp10_dsp::single_block_flatness_matches_scalar`, `10/10` `wp20_enc`, and
  `1/1` `wp20_cost` tests passed.
- **1 scalar single-block test (`--no-default-features`):** `1/1`
  `wp10_dsp::single_block_flatness_matches_scalar` passed.

## Reproduce

1. Build the C oracle (`release-simd` with `rs_cwebp`), C scalar `cwebp`, and
   Rust binaries from the repository root:

```sh
python3 codecs/libwebp-rs/tools/build_oracle.py --variant release-simd --rust-lib
cmake -S codecs/libwebp-rs/upstream/libwebp -B target/bench-c-scalar \
  -DCMAKE_BUILD_TYPE=Release -DWEBP_ENABLE_SIMD=OFF -DWEBP_USE_THREAD=ON \
  -DWEBP_BUILD_CWEBP=ON -DWEBP_BUILD_DWEBP=ON -DWEBP_BUILD_ANIM_UTILS=OFF \
  -DWEBP_BUILD_GIF2WEBP=OFF -DWEBP_BUILD_IMG2WEBP=OFF -DWEBP_BUILD_VWEBP=OFF \
  -DWEBP_BUILD_WEBPINFO=OFF -DWEBP_BUILD_WEBPMUX=OFF -DWEBP_BUILD_EXTRAS=OFF \
  -DCMAKE_C_FLAGS=-ffp-contract=off
cmake --build target/bench-c-scalar --parallel --target cwebp dwebp
cargo build --release --locked -p ferrisma-libwebp --example cli_bench --example dsp_bench
CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
  CARGO_TARGET_DIR=target/bench-lto \
  cargo build --release --locked -p ferrisma-libwebp --example cli_bench
cargo build --release --locked -p ferrisma --features cli --bin ferrisma
```

2. Generate the deterministic PPM inputs from committed fixtures:

```sh
mkdir -p target/bench-inputs
djpeg -ppm -outfile target/bench-inputs/dog-4032x3024.ppm \
  codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg
djpeg -ppm -outfile target/bench-inputs/flower.ppm \
  codecs/libjxl-rs/tests/data/decode-test/flower.png.im_q85_420.jpg
for pair in 480:640 800:1067 1200:1600 1920:2560; do
  w=${pair%:*}; h=${pair#*:}
  target/release/ferrisma \
    codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg \
    "target/bench-inputs/dog-${w}x${h}-lossless.webp" "$w" "$h" \
    --use-rendered-icc --webp-lossless
  codecs/libwebp-rs/build/oracle/release-simd/libwebp/dwebp -quiet -ppm \
    "target/bench-inputs/dog-${w}x${h}-lossless.webp" \
    -o "target/bench-inputs/dog-${w}x${h}.ppm"
done
shasum -a 256 target/bench-inputs/*.ppm
```

Input PPM SHA-256 digests:

- `dog-480x640.ppm`: `2f0de126d6b33d6b264191040961692fd56e327ae65b49af3dbc70e4132fe7ea`
- `dog-800x1067.ppm`: `6d943755734d0233d4dbc23c13c8d175d3ffb4f2f76ec7c0edaf08148aa6a485`
- `dog-1200x1600.ppm`: `f52fe1aa785d7db0d1fcedf3bfde226256c34997f2281169b11d4060ce7f42b0`
- `dog-1920x2560.ppm`: `4f5b923be0785917194b7b7d95d86c3d67dedb0eb2eeaf1d967492ec09b6e384`
- `dog-4032x3024.ppm`: `35061de922fa21565b3f21d7d7ba413a2d9fb8e00b780fcc3da63e4b9a2b9aa7`
- `flower.ppm`: `cda5c6be7c8ea0251c6ea2bcf540d663b71f60d2a49af9b6c53ca61c5d51c4cc`

3. Run `dsp_bench` (three runs; take the per-row median):

```sh
for i in 1 2 3; do
  target/release/examples/dsp_bench enc_neon cost_neon
done
```

4. Run interleaved encoder comparisons with [run_interleaved.py](../../scripts/bench/ci-perf/run_interleaved.py).
   Because `cwebp -v` writes `"Time to encode picture:"` to stderr while
   `run_interleaved.py` parses `elapsed_ms=` from stdout, wrap `cwebp` and
   `rs_cwebp` with the same `exec` + `awk` adapter used in
   [codec_webp.sh](../../scripts/bench/ci-perf/codec_webp.sh#L165) (and set
   `LC_ALL=C` so `awk` formats decimal points under non-English locales):

```sh
mkdir -p /tmp/webp-arm-bench
cat >/tmp/webp-arm-bench/plan-dog-full.json <<'EOF'
{
  "reps": 7,
  "warmups": 1,
  "group": "dog-4032x3024-q75-m4",
  "candidates": [
    {
      "id": "c-scalar:t1",
      "cmd": [
        "bash", "-c",
        "exec \"$0\" \"$@\" -v 2> >(awk '/^Time to (de|en)code picture:/ { t = $5; sub(/s$/, \"\", t); printf \"elapsed_ms=%.3f\\n\", t * 1000; next } { print > \"/dev/stderr\" }')",
        "target/bench-c-scalar/cwebp", "-q", "75", "-m", "4",
        "target/bench-inputs/dog-4032x3024.ppm", "-o", "/tmp/webp-arm-bench/c-scalar.webp"
      ],
      "env": {"LC_ALL": "C"},
      "output": "/tmp/webp-arm-bench/c-scalar.webp"
    },
    {
      "id": "c-neon:t1",
      "cmd": [
        "bash", "-c",
        "exec \"$0\" \"$@\" -v 2> >(awk '/^Time to (de|en)code picture:/ { t = $5; sub(/s$/, \"\", t); printf \"elapsed_ms=%.3f\\n\", t * 1000; next } { print > \"/dev/stderr\" }')",
        "codecs/libwebp-rs/build/oracle/release-simd/libwebp/cwebp", "-q", "75", "-m", "4",
        "target/bench-inputs/dog-4032x3024.ppm", "-o", "/tmp/webp-arm-bench/c-neon.webp"
      ],
      "env": {"LC_ALL": "C"},
      "output": "/tmp/webp-arm-bench/c-neon.webp"
    },
    {
      "id": "c-neon:t2",
      "cmd": [
        "bash", "-c",
        "exec \"$0\" \"$@\" -v 2> >(awk '/^Time to (de|en)code picture:/ { t = $5; sub(/s$/, \"\", t); printf \"elapsed_ms=%.3f\\n\", t * 1000; next } { print > \"/dev/stderr\" }')",
        "codecs/libwebp-rs/build/oracle/release-simd/libwebp/cwebp", "-q", "75", "-m", "4", "-mt",
        "target/bench-inputs/dog-4032x3024.ppm", "-o", "/tmp/webp-arm-bench/c-neon-mt.webp"
      ],
      "env": {"LC_ALL": "C"},
      "output": "/tmp/webp-arm-bench/c-neon-mt.webp"
    },
    {
      "id": "rust-cli:t1",
      "cmd": [
        "target/release/examples/cli_bench", "encode",
        "target/bench-inputs/dog-4032x3024.ppm", "/tmp/webp-arm-bench/rust-cli.webp", "lossy"
      ],
      "env": {"LC_ALL": "C"},
      "output": "/tmp/webp-arm-bench/rust-cli.webp"
    },
    {
      "id": "rust-cli-lto:t1",
      "cmd": [
        "target/bench-lto/release/examples/cli_bench", "encode",
        "target/bench-inputs/dog-4032x3024.ppm", "/tmp/webp-arm-bench/rust-cli-lto.webp", "lossy"
      ],
      "env": {"LC_ALL": "C"},
      "output": "/tmp/webp-arm-bench/rust-cli-lto.webp"
    },
    {
      "id": "rust-abi:t1",
      "cmd": [
        "bash", "-c",
        "exec \"$0\" \"$@\" -v 2> >(awk '/^Time to (de|en)code picture:/ { t = $5; sub(/s$/, \"\", t); printf \"elapsed_ms=%.3f\\n\", t * 1000; next } { print > \"/dev/stderr\" }')",
        "codecs/libwebp-rs/build/oracle/release-simd/probes/wp12/cwebp", "-q", "75", "-m", "4",
        "target/bench-inputs/dog-4032x3024.ppm", "-o", "/tmp/webp-arm-bench/rust-abi.webp"
      ],
      "env": {"LC_ALL": "C"},
      "output": "/tmp/webp-arm-bench/rust-abi.webp"
    },
    {
      "id": "rust-abi:t2",
      "cmd": [
        "bash", "-c",
        "exec \"$0\" \"$@\" -v 2> >(awk '/^Time to (de|en)code picture:/ { t = $5; sub(/s$/, \"\", t); printf \"elapsed_ms=%.3f\\n\", t * 1000; next } { print > \"/dev/stderr\" }')",
        "codecs/libwebp-rs/build/oracle/release-simd/probes/wp12/cwebp", "-q", "75", "-m", "4", "-mt",
        "target/bench-inputs/dog-4032x3024.ppm", "-o", "/tmp/webp-arm-bench/rust-abi-mt.webp"
      ],
      "env": {"LC_ALL": "C"},
      "output": "/tmp/webp-arm-bench/rust-abi-mt.webp"
    }
  ]
}
EOF
LC_ALL=C python3 -I scripts/bench/ci-perf/run_interleaved.py \
  /tmp/webp-arm-bench/plan-dog-full.json \
  /tmp/webp-arm-bench/result-dog-full.json
```

Use the same plan structure for the other 16 `(input, quality, method)`
settings (2-lane `c-neon:t1` + `rust-abi:t1` for `m=0`, `m=6`, and `q=80`;
4-lane adding `rust-cli:t1` and `rust-cli-lto:t1` for `q=75, m=4`; `reps=5` for
`dog-4032x3024` at `m=6`). `run_interleaved.py` records each lane's output
SHA-256 and byte length in the result JSON.

5. Collect and aggregate macOS `sample` profiles (1 ms interval, `rustfilt`
   demangling, summing `Sort by top of stack` lines and inclusive call-graph
   `VP8Decimate`/`vp8_decimate` counts across repeated runs: 3 runs for `m=4`,
   2 runs for `m=6`, 5 runs for `m=0`):

```sh
profile_runs() { # name runs cmd...
  local name=$1 runs=$2; shift 2
  for ((i = 0; i < runs; i++)); do
    "$@" >/dev/null 2>&1 &
    local pid=$!
    sample "$pid" 15 1 -mayDie -file "/tmp/webp-arm-bench/${name}-${i}-raw.txt" >/dev/null 2>&1 || true
    wait "$pid"
    rustfilt < "/tmp/webp-arm-bench/${name}-${i}-raw.txt" > "/tmp/webp-arm-bench/${name}-${i}.txt"
  done
  echo "=== $name: top of stack ==="
  awk '
    /^Sort by top of stack/ { f = 1; next }
    /^Binary Images:/ || /^$/ { f = 0 }
    f && /\(in / {
      n = $NF; sub(/[[:space:]]+\(in [^)]+\)[[:space:]]+[0-9]+[[:space:]]*$/, ""); sub(/^[[:space:]]+/, "");
      cnt[$0] += n
    }
    END { for (k in cnt) printf "%5d  %s\n", cnt[k], k }
  ' /tmp/webp-arm-bench/${name}-[0-9].txt | sort -rn | head -n 25
  echo "=== $name: inclusive VP8Decimate / vp8_decimate ==="
  awk '
    /^Total number in stack/ { nextfile }
    /\(in / && (/(^|[^[:alnum:]_])VP8Decimate[[:space:]]+\(in / || /::vp8_decimate[[:space:]]+\(in /) {
      for (i = 1; i <= NF; i++) if ($i ~ /^[0-9]+$/) { sum += $i; break }
    }
    END { print sum + 0 }
  ' /tmp/webp-arm-bench/${name}-[0-9].txt
}

profile_runs c-neon-m4 3 codecs/libwebp-rs/build/oracle/release-simd/libwebp/cwebp \
  -q 75 -m 4 target/bench-inputs/dog-4032x3024.ppm -o /tmp/webp-arm-bench/p.webp
profile_runs rust-cli-m4 3 target/release/examples/cli_bench \
  encode target/bench-inputs/dog-4032x3024.ppm /tmp/webp-arm-bench/p.webp lossy
profile_runs rust-cli-lto-m4 3 target/bench-lto/release/examples/cli_bench \
  encode target/bench-inputs/dog-4032x3024.ppm /tmp/webp-arm-bench/p.webp lossy
profile_runs c-neon-m6 2 codecs/libwebp-rs/build/oracle/release-simd/libwebp/cwebp \
  -q 75 -m 6 target/bench-inputs/dog-4032x3024.ppm -o /tmp/webp-arm-bench/p.webp
profile_runs rust-abi-m6 2 codecs/libwebp-rs/build/oracle/release-simd/probes/wp12/cwebp \
  -q 75 -m 6 target/bench-inputs/dog-4032x3024.ppm -o /tmp/webp-arm-bench/p.webp
profile_runs c-neon-m0 5 codecs/libwebp-rs/build/oracle/release-simd/libwebp/cwebp \
  -q 75 -m 0 target/bench-inputs/dog-4032x3024.ppm -o /tmp/webp-arm-bench/p.webp
profile_runs rust-abi-m0 5 codecs/libwebp-rs/build/oracle/release-simd/probes/wp12/cwebp \
  -q 75 -m 0 target/bench-inputs/dog-4032x3024.ppm -o /tmp/webp-arm-bench/p.webp
```

6. Reproduce the `ferrisma` CLI responsive stage timings (1 warm-up + 5 timed
   runs per `(width, method)`) and RIFF/VP8X/ICCP chunk byte breakdown:

```sh
python3 - <<'EOF'
import statistics, struct, subprocess
from pathlib import Path

dog = "codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg"
out_dir = Path("/tmp/webp-arm-bench/responsive")
out_dir.mkdir(parents=True, exist_ok=True)
sizes = [(320, 427), (480, 640), (800, 1067), (1200, 1600), (1920, 2560), (2880, 3840)]

for method in (0, 4, 6):
    for w, h in sizes:
        if method != 4 and w not in (320, 480, 1200):
            continue
        out = out_dir / f"dog-{w}x{h}-m{method}.webp"
        cmd = [
            "target/release/ferrisma", dog, str(out), str(w), str(h),
            "--use-rendered-icc", "--webp-quality=75", f"--webp-method={method}",
            "--transform-threads=1", "--encoder-threads=1",
        ]
        reports = []
        for rep in range(-1, 5):  # 1 warm-up + 5 timed runs
            res = subprocess.run(cmd, stdout=subprocess.PIPE, text=True, check=True)
            if rep >= 0:
                line = next(l for l in res.stdout.splitlines() if l.startswith("report:"))
                reports.append({k: int(v) for t in line.split()[1:] for k, _, v in [t.partition("=")] if v.isdigit()})
        data = out.read_bytes()
        pos, chunks = 12, {}
        while pos < len(data):
            cc = data[pos:pos + 4].decode("ascii")
            sz = struct.unpack_from("<I", data, pos + 4)[0]
            chunks[cc] = (sz, 8 + sz + (sz % 2))
            pos += 8 + sz + (sz % 2)
        med = lambda k: statistics.median(r[k] for r in reports) / 1000.0
        overhead = chunks["VP8X"][1] + chunks["ICCP"][1]
        print(
            f"{w}x{h} m={method} decode={med('decode_us'):.1f}ms xform={med('transform_us'):.1f}ms "
            f"encode={med('encode_us'):.1f}ms total={med('total_us'):.1f}ms "
            f"bytes={len(data)} VP8={chunks['VP8 '][1]} ICCP={chunks['ICCP'][0]}B "
            f"ICCP+VP8X={100 * overhead / len(data):.2f}%"
        )
EOF
```
