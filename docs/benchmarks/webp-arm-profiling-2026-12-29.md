# WebP lossy encoder on Apple Silicon (AArch64)

Live AArch64 comparison and CPU profile of Ferrisma's `ferrisma-libwebp` lossy
WebP encoder (with NEON and single-block intra4 flatness from
`3164aeca` / #758) against the pinned upstream C `libwebp` v1.6.0 (`4fa21912`)
on an Apple M1 Ultra. This closes the native ARM64 measurement and oracle gap
left open in [single-block-flatness.md](../../codecs/libwebp-rs/docs/single-block-flatness.md)
and the ARM64 profiling follow-up in issue #744.

- **Bit-exactness:** All 17 tested `(input, quality, method, build, thread)`
  combinations across two committed photographs produced byte-identical WebP
  files between C NEON, C scalar, Rust direct (`cli_bench`), Rust fat LTO, and
  Rust via `ferrisma-libwebp-abi` (`rs_cwebp`). All 20 native AArch64 NEON
  differential tests (`wp10_dsp`, `wp10_encode`, `wp20_enc`, `wp20_cost`)
  passed against the `release-simd` C oracle.
- **Throughput (`q=75, m=4`, 1 thread):** Direct `ferrisma-libwebp`
  (`cli_bench`) takes **1.09×–1.19×** the encode time of C `cwebp` NEON across
  `480×640` through `4032×3024` (**1.10×–1.17×** with fat LTO and
  `codegen-units=1`), while using ~30% less peak RSS (`70.3 MiB` vs.
  `102.8 MiB` at 12 MP). On the 12 MP `dog` photo, the single-threaded ratio
  improved from `1.23×` on [December 4](webp-aarch64-encoder-2026-12-04.md) to
  `1.19×` default (`1.17×` fat LTO).
- **Single-block flatness (`#758`):** On native M1 Ultra, `IsFlat_I4_x256`
  dropped from `1,446.6 ns` (C) to `356.1 ns` (NEON), a **4.06×** kernel
  speedup, and disappeared from the encoder profile (`<5` samples per run).
- **Remaining hot spots:** Rust is already faster than C NEON in
  `GetResidualCost` (`251` vs. `302` samples) and `VP8EmitTokens` (`81` vs.
  `135` samples). The remaining `+17%–19%` gap at `m=4` is concentrated in
  `quantize_block_neon` / `quantize2_blocks` (`326` vs. `111` samples),
  uninlined `add4x4_neon` inside `i_transform` (`231` vs. `136`), per-call
  atomic feature dispatch in `vp8_set_residual_coeffs` (`50` vs. `6`),
  `f_transform_neon` (`228` vs. `180`), and `collect_histogram` (whose NEON
  path is `1.20×` slower than scalar C in `dsp_bench`). At `m=6`,
  `trellis_quantize_block` dominates both encoders (`53.8%` of Rust samples,
  `1,208` vs. `1,016`).
- **Responsive pipeline & ICC overhead:** In end-to-end `ferrisma` CLI renders
  of `dog` (`q=75, m=4`, 1 thread), encode is `13.4%` of wall time at `320×427`
  (`11.8 / 88.0 ms`) and `61.0%` at `1200×1600` (`143.2 / 234.7 ms`). The
  pinned `3,024`-byte `sRGB2014` `ICCP` chunk plus `18`-byte `VP8X` header
  (`3,050` bytes total container overhead) represents `10.64%` of a `320×427`
  `m=4` file, `6.11%` at `480×640`, `1.63%` at `1200×1600`, and `0.45%` at
  `2880×3840`, consistent with [webp-icc-2026-12-28.md](webp-icc-2026-12-28.md).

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

Two Rust encoder harnesses are reported separately because they measure
different boundaries:

- **`cli_bench` (direct Rust):** `codecs/libwebp-rs/examples/cli_bench.rs`
  calls `webp::api::encode::Encoder::encode_to` directly with zero picture copy
  inside the timer, matching how `ferrisma` invokes `ferrisma-libwebp`. Built
  in both Cargo's default release profile and with `CARGO_PROFILE_RELEASE_LTO=fat`
  and `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`. It encodes at quality 75,
  method 4.
- **`rs_cwebp` (C ABI consumer build):** Unmodified upstream `cwebp` linked
  against `ferrisma-libwebp-abi` (`build/oracle/release-simd/probes/wp12/cwebp`,
  default release profile). It runs the exact same CLI flags (`-m 0/4/6`,
  `-q 75/80`, `-mt`) and `-v` timer as C `cwebp`. Per `abi/src/encode.rs`
  deviation 1, `WebPEncode` copies `WebPPicture`'s internal YUV block into Rust
  storage and back on every call, adding `~3.1–3.8 ms/MP` and extra RSS inside
  the `WebPEncode` timer. Both `cli_bench` and `rs_cwebp` are run side by side
  at every width for `q=75, m=4` so the ABI copy cost is directly measured.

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
`6.8%` in Rust `rs_cwebp`. The `ferrisma-libwebp-abi` picture copy added
`37.4 ms` (`+4.4%`) and `+52.5 MiB` peak RSS compared with direct `cli_bench`.

## Responsive widths, methods, and qualities

Inputs: upright responsive renditions of `dog_exif_extended_xmp_icc.jpg`
(`480×640`, `800×1067`, `1200×1600`, `1920×2560`, generated deterministically
via `ferrisma --use-rendered-icc --webp-lossless` and decoded with `dwebp -ppm`),
full `dog` (`4032×3024`), and a second independent committed photograph,
`codecs/libjxl-rs/tests/data/decode-test/flower.png.im_q85_420.jpg` (`2268×1512`,
decoded with `djpeg -ppm`).

### Width sweep at default `q=75, m=4` (1 thread, 7 reps after 1 warm-up)

| Input | MP | C NEON | Rust `cli_bench` (ratio) | Rust fat LTO (ratio) | Rust `rs_cwebp` (ABI Δ) | Output bytes | Byte-identical |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `dog` 480×640 | 0.31 | 23.0 ms | 25.1 ms (1.092×) | 25.5 ms (1.108×) | 26.0 ms (+0.9 ms) | 46,860 | yes |
| `dog` 800×1067 | 0.85 | 59.0 ms | 65.5 ms (1.111×) | 65.3 ms (1.106×) | 68.0 ms (+2.5 ms) | 102,822 | yes |
| `dog` 1200×1600 | 1.92 | 122.0 ms | 139.8 ms (1.146×) | 138.7 ms (1.137×) | 146.0 ms (+6.2 ms) | 184,250 | yes |
| `dog` 1920×2560 | 4.92 | 297.0 ms | 348.1 ms (1.172×) | 344.3 ms (1.159×) | 365.0 ms (+16.9 ms) | 358,508 | yes |
| `flower` 2268×1512 | 3.43 | 201.0 ms | 239.8 ms (1.193×) | 235.6 ms (1.172×) | 253.0 ms (+13.2 ms) | 210,648 | yes |
| `dog` 4032×3024 | 12.19 | 715.0 ms | 849.6 ms (1.188×) | 836.0 ms (1.169×) | 887.0 ms (+37.4 ms) | 762,896 | yes |

Peak RSS stayed substantially lower for direct `cli_bench` across all larger
widths (for example `14.4 MiB` vs. `19.2 MiB` at `1200×1600`, `30.6 MiB` vs.
`43.6 MiB` at `1920×2560`, and `21.8 MiB` vs. `30.4 MiB` on `flower`).

### Method (`m=0/4/6`) and quality (`q=75/80`) sweep (1 thread, `cwebp` vs. `rs_cwebp`)

Seven repetitions after one warm-up (five repetitions for `dog 4032×3024` at
`m=6`). Because `rs_cwebp` includes the `~3.1–3.8 ms/MP` ABI picture copy, the
ABI ratio is an upper bound on direct `ferrisma-libwebp` latency—especially at
`m=0`, where the copy is a larger share of a short encode.

| Input | Quality / Method | C NEON (min–max) | Rust `rs_cwebp` (min–max) | ABI ratio | Output bytes | Byte-identical |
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

Quality 80 behaves closely to quality 75 (`1.17×–1.23×` ABI ratio). Notice that
the direct `ferrisma` CLI `encode_us` at `dog 1200×1600` (which includes
RGB→YUV import and `ICCP` muxing, with no C ABI copy) was `39.4 ms` at `m=0`,
`143.2 ms` at `m=4`, and `285.2 ms` at `m=6`—confirming that direct Rust
`m=6` tracks `~1.17×` C NEON and `m=0` tracks `~1.12×–1.16×` once the ABI copy
is excluded.

## Native ARM64 DSP microbenchmarks (`dsp_bench`)

Median of three runs of `target/release/examples/dsp_bench enc_neon cost_neon`
(each run itself takes the median of 9 measurements of 2,000 calls):

| Module | Kernel | Rust scalar (`_c`) | Rust NEON | Speedup |
| --- | --- | ---: | ---: | ---: |
| `quant` | `IsFlat_I4_x256` (#758) | 1,446.6 ns | 356.1 ns | 4.06× |
| `quant` | `IsFlat` (16 blocks) | 96.5 ns | 18.5 ns | 5.22× |
| `cost` | `VP8SetResidualCoeffs` | 4.0 ns | 3.6 ns | 1.11× |
| `cost` | `VP8GetResidualCost` | 19.7 ns | 15.0 ns | 1.31× |
| `enc` | `VP8ITransform` | 41.7 ns | 13.1 ns | 3.18× |
| `enc` | `VP8FTransform` | 19.6 ns | 7.8 ns | 2.51× |
| `enc` | `VP8FTransformWHT` | 11.9 ns | 7.3 ns | 1.63× |
| `enc` | `VP8EncQuantizeBlock` | 21.1 ns | 5.3 ns | 3.98× |
| `enc` | `VP8EncQuantize2Blocks` | 10.9 ns | 9.2 ns | 1.18× |
| `enc` | `VP8TDisto4x4` | 18.3 ns | 7.2 ns | 2.54× |
| `enc` | `VP8TDisto16x16` | 277.1 ns | 95.2 ns | 2.91× |
| `enc` | `VP8CollectHistogram` | 353.9 ns | 425.9 ns | **0.83×** |

Every NEON encoder kernel beats its scalar Rust counterpart except
`VP8CollectHistogram`, where the NEON translation is `1.20×` slower than scalar
C (`395.8–429.6 ns` vs. `333.1–379.6 ns`).

## Hot-spot profile (`sample` and AArch64 disassembly)

Collected on `dog 4032×3024` (`q=75`) with macOS `/usr/bin/sample` at a 1 ms
interval, summed across repeated runs so each column has 1,500–2,300
top-of-stack samples (`>=5` samples/run threshold, demangled with `rustfilt`).

### Method 4 self-time comparison (3 runs summed per binary)

| Functional area | C NEON (`cwebp`) | Rust NEON (`cli_bench`) | Rust vs. C |
| --- | ---: | ---: | --- |
| `VP8Decimate` + `Reconstruct*` (self) | 301 (20.1%) | 449 (22.6%) | +148 samples |
| `QuantizeBlock` + `Quantize2Blocks` | 111 (7.4%) | 326 (16.4%) | **+215 samples (2.94×)** |
| `GetResidualCost` | 302 (20.2%) | 251 (12.6%) | **−51 samples (Rust faster)** |
| `FTransform` | 180 (12.0%) | 228 (11.5%) | +48 samples |
| `ITransform` (+ `add4x4_neon`) | 136 (9.1%) | 231 (11.6%) | **+95 samples (1.70×)** |
| `Disto4x4` + `Disto16x16` | 126 (8.4%) | 164 (8.3%) | +38 samples |
| `VP8EmitTokens` / `VP8PutBit` + `Flush` | 135 (9.0%) | 81 (4.1%) | **−54 samples (Rust faster)** |
| `VP8RecordCoeffTokens` | 70 (4.7%) | 60 (3.0%) | −10 samples (Rust faster) |
| `CollectHistogram` | 41 (2.7%) | 53 (2.7%) | +12 samples |
| `SetResidualCoeffs` | 6 (0.4%) | 50 (2.5%) | **+44 samples (8.3×)** |
| `IsFlat` (single-block intra4, #758) | <5 | <5 | off profile |
| Total top-of-stack samples (`>=5`/run) | 1,495 | 1,987 | — |

With fat LTO (`cli_bench`, 3 runs, `1,845` total samples), `quantize_block_neon`,
`f_transform_neon`, `i_transform`, and `disto4x4` inline into `vp8_decimate`
(`499` samples) and `reconstruct_intra4` (`397` samples), trimming ~1.6% wall
time while leaving `vp8_get_residual_cost` (`306`), `vp8_collect_histogram`
(`166`, with `f_transform_neon` inlined), and `add4x4_neon` (`78`) visible.

### Method 6 and Method 0 self-time highlights

- **Method 6** (2 runs summed; `1,857` C samples vs. `2,247` Rust `rs_cwebp`
  samples): `TrellisQuantizeBlock` accounts for `1,016` samples (`54.7%`) in C
  and `1,208` samples (`53.8%`) in Rust (`+192` samples, `1.19×`). Secondary
  gaps match method 4: `collect_histogram` (`99` vs. `35`), `i_transform` +
  `add4x4_neon` (`133` vs. `103`), `disto4x4` (`75` vs. `45`), and
  `vp8_set_residual_coeffs` (`24` vs. `<5`).
- **Method 0** (5 runs summed; `325` C samples vs. `445` Rust `rs_cwebp`
  samples): bit emission (`VP8PutBit` + `PutCoeffs` + `VP8PutBitUniform` = `304`
  in C vs. `put_coeffs` = `284` in Rust) is slightly faster in Rust, while
  inclusive `vp8_decimate` is `196` vs. `83` samples (`f_transform_neon` 44,
  `quantize2_blocks` 41, `i_transform` 18, `true_motion` 15, `collect_histogram`
  15).

### Concrete code-level causes (follow-up targets; no codec changes in this PR)

Inspecting the generated AArch64 assembly (`objdump -d`) and Rust sources
explains the four largest ARM64 gaps:

1. **`quantize_block_neon` (`codecs/libwebp-rs/src/dsp/enc_neon.rs:928`):**
   Clang compiles C's `_QuantizeBlock_NEON` into a 45-instruction leaf function
   with paired stores (`stp d0, d1`) and a 6-instruction register-only nonzero
   check (`3 × orr.8b` + `fmov` + `cmp` + `cset`). Rust emits ~88 instructions
   on the hot path, saves/restores `x29/x30`, checks slice lengths 6 separate
   times (`input` at 7 and 15; `out` at 3, 7, 11, and 15), and compiles the
   four `out[..].iter().any(|&v| v != 0)` loops into four `umov.h` NEON→GP
   transfers, three `ext.8b`, three `fmov`, five `ccmp`, and a branch. Hoisting
   `input[..16]` and `out[..16]` and computing nonzero in NEON registers
   (`vorrq_u16` + `vmaxvq_u16`) is the highest-leverage bit-exact target for
   method 4.
2. **`add4x4_neon` (`codecs/libwebp-rs/src/dsp/enc_neon.rs:242`):**
   C declares `Add4x4_NEON` `static WEBP_INLINE`. In Rust it is neither
   `#[inline]` nor length-hoisted, so it stays out of line even under fat LTO
   (`78` samples) and performs 8 separate slice bounds checks (`4` on `ref_`,
   `4` on `dst`) per 4×4 block.
3. **`vp8_set_residual_coeffs` (`codecs/libwebp-rs/src/dsp/cost.rs:384`):**
   Every call executes a 6-register callee-save prologue (`stp x22,x21; x20,x19;
   x29,x30`) and an `ldapr` acquire load plus token check inside
   `cpu::features().query_neon` before branching to a 7-instruction NEON body
   (`3.6 ns`). Caching the dispatch flag per encoder or outlining the cold
   `refresh_features` path removes this overhead from both `vp8_set_residual_coeffs`
   and `vp8_get_residual_cost`.
4. **`collect_histogram_neon` (`codecs/libwebp-rs/src/dsp/enc_neon.rs:757`):**
   Stores the 16 clamped `u16` bins to the stack (`vst1q_s16`) and immediately
   reloads them in a scalar loop (`for &bin in &out { distribution[bin as usize] += 1; }`),
   causing store-to-load forwarding stalls and 16 bounds checks per 4×4 block
   because LLVM does not prove `bin <= 31` across `vminq_u16`. Masking
   `usize::from(bin as u16) & 31` (or avoiding the NEON round-trip) addresses
   the `1.20×` regression vs. scalar C.
5. **`trellis_quantize_block` (`codecs/libwebp-rs/src/enc/quant_enc.rs`):**
   Accounts for over half of `m=6` runtime (`1,208` vs. `1,016` samples); any
   `m=6`-specific tuning starts there.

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

- For thumbnails (`<=480` px wide), single-threaded JPEG decode + resize (`~75 ms`)
  outweighs WebP `m=4` encode (`11.8–24.7 ms`), whereas `ICCP+VP8X` accounts
  for `6.1%–11.3%` of file bytes (matching the `7.11%` 3-photo compact-v4
  savings recorded in [webp-icc-2026-12-28.md](webp-icc-2026-12-28.md), which
  retained `sRGB2014` because compact profiles shifted 2.15% of Display P3
  pixels by 1 code value in LittleCMS).
- From `1200` px upward, WebP encode is `61%–85%` of total single-threaded
  pipeline time at `m=4`. Dropping from `m=4` to `m=0` at `1200×1600` cuts
  encode time by `3.6×` (`143.2 → 39.4 ms`) and total wall time by `44.6%`
  (`234.7 → 130.1 ms`), at a `+24.3%` file-size cost (`187,300 → 232,754` bytes).

## Native ARM64 correctness checks

All native AArch64 NEON tests passed against the pinned `release-simd` oracle:

```sh
cargo test --locked -p ferrisma-libwebp --no-default-features --test wp10_dsp single_block
LIBWEBP_ORACLE_DIR="$PWD/codecs/libwebp-rs/build/oracle/release-simd" \
  LIBWEBP_SIMD_LEVEL=neon \
  cargo test --locked --release -p ferrisma-libwebp --features oracle \
    --test wp10_dsp --test wp10_encode --test wp20_enc --test wp20_cost
```

Results: `1/1` scalar single-block test passed; `2/2` `wp10_dsp`, `7/7`
`wp10_encode`, `10/10` `wp20_enc`, and `1/1` `wp20_cost` release-simd NEON
tests passed (`20/20`).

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

3. Run `dsp_bench`, interleaved encoder comparisons (via
   `LC_ALL=C python3 -I scripts/bench/ci-perf/run_interleaved.py`), and `sample`
   profiles:

```sh
target/release/examples/dsp_bench enc_neon cost_neon
LC_ALL=C codecs/libwebp-rs/build/oracle/release-simd/libwebp/cwebp -v -q 75 -m 4 \
  target/bench-inputs/dog-4032x3024.ppm -o /tmp/c.webp
LC_ALL=C codecs/libwebp-rs/build/oracle/release-simd/probes/wp12/cwebp -v -q 75 -m 4 \
  target/bench-inputs/dog-4032x3024.ppm -o /tmp/rs-abi.webp
target/release/examples/cli_bench encode \
  target/bench-inputs/dog-4032x3024.ppm /tmp/rs-cli.webp lossy
cmp /tmp/c.webp /tmp/rs-abi.webp && cmp /tmp/c.webp /tmp/rs-cli.webp
```
