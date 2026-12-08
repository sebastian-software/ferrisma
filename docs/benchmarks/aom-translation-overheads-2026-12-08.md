# AOM encoder translation overheads on AArch64

Eliminating the two C2Rust translation overheads tracked in issue #121 —
out-of-line `c2rust-bitfields` accessors and redundant zero-initialization of
large stack scratch buffers — lowered paired all-intra AVIF encode times by
**8.6% to 12.3%** across the 8-bit, 10-bit, 4:2:0, 4:4:4, single-threaded, and
multi-threaded corpus cases on Apple M1 Ultra, with 100% bit-identical output on
every benchmark case, all 68 AOM golden cases, and all 152 SIMD + scalar
identity runs against `main`.

## Changes measured

- **Before build:** `main` at `7358f4c2`.
- **After build:** `perf/issue-121-aom-translation-overheads`, which applies:
  1. [`codecs/libavif-rs/tools/optimize_aom_overheads.py`](../../codecs/libavif-rs/tools/optimize_aom_overheads.py)
     (deterministic, idempotent, checked in CI and `cargo xtask codecs`):
     - Replaces all 125 `#[derive(BitfieldStruct)]` definitions across 76
       translated libaom units (`MB_MODE_INFO` and `TokenExtra`, the only two
       bitfield structs in the 166-unit libaom tree) with `#[derive(Copy, Clone)]`
       and `#[inline(always)]` safe getters and setters that preserve exact byte
       layout and two's-complement sign extension.
     - Rewrites 29 audited hot stack buffers across 6 encoder units
       (`tx_search.rs`, `txb_rdopt.rs`, `encodetxb.rs`, `palette.rs`,
       `pickcdef.rs`, and `intra_mode_search.rs`) from zero-initialized arrays
       to `core::mem::MaybeUninit::uninit()` accessed exclusively via raw
       pointers (`as_mut_ptr()`), matching upstream C where those locals are
       uninitialized and initialized by the callee or loop before reading.
  2. Hand-translated NEON inverse-transform scratch buffers in
     [`codecs/libavif-rs/crates/aom/src/simd/av1/common/arm/av1_inv_txfm_neon.rs`](../../codecs/libavif-rs/crates/aom/src/simd/av1/common/arm/av1_inv_txfm_neon.rs)
     (`a`, `b`, up to 16 KiB per call) and
     [`codecs/libavif-rs/crates/aom/src/simd/av1/common/arm/highbd_inv_txfm_neon.rs`](../../codecs/libavif-rs/crates/aom/src/simd/av1/common/arm/highbd_inv_txfm_neon.rs)
     (`buf0`, `buf1`, up to 16 KiB + 1 KiB/row per call) changed from
     `core::mem::zeroed()` to `MaybeUninit::uninit()` with raw-pointer indexing.
  3. Removed the now-unused `#[macro_use] extern crate c2rust_bitfields;` import
     from [`codecs/libavif-rs/crates/aom/src/lib.rs`](../../codecs/libavif-rs/crates/aom/src/lib.rs).

## Sampling profile (`sample`, macOS ARM64)

Captured with macOS `sample` at 1 ms interval on `weld-1368x2048` (`speed=6`,
`quality=56`, `4:2:0`, `threads=1`, NEON RTCD):

| Workload | Symbol group | Before share | After share |
| --- | --- | ---: | ---: |
| 10-bit 4:2:0 | `memset` / `bzero` | 9.86% (361 / 3,663) | 2.76% (106 / 3,846) |
| 10-bit 4:2:0 | `c2rust_bitfields` | 3.08% (113 / 3,663) | 0.00% (0 / 3,846) |
| 8-bit 4:2:0 | `memset` / `bzero` | 9.36% (335 / 3,579) | 0.84% (33 / 3,917) |
| 8-bit 4:2:0 | `c2rust_bitfields` | 2.26% (81 / 3,579) | 0.00% (0 / 3,917) |

The remaining `memset` share in 10-bit comes from explicit C `memset` calls in
upstream libaom (not C2Rust local zero-initialization).

## Paired encode timings (NEON, release)

Interleaved pairs alternated `main` and `after` order in fresh processes after
one warmup pair per case. Timers come from `encode_still`'s `encode_us`
measurement (excluding BMP read and RGB-to-YUV conversion).

| Case | Pairs | Before median (ms) | After median (ms) | Median reduction | Before min (ms) | After min (ms) | Min reduction | Bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `weld-1368x2048` s6 d8 420 q56 t1 | 7 | 1418.47 | 1251.53 | **-11.77%** | 1356.95 | 1191.64 | -12.18% | 141,355 |
| `weld-1368x2048` s6 d10 420 q56 t1 | 7 | 1468.27 | 1298.61 | **-11.56%** | 1454.96 | 1290.38 | -11.31% | 140,867 |
| `weld-1368x2048` s6 d10 444 q56 t1 | 7 | 2194.24 | 1973.14 | **-10.08%** | 2146.60 | 1927.75 | -10.20% | 163,127 |
| `weld-1368x2048` s9 d10 420 q56 t1 | 7 | 76.12 | 67.33 | **-11.55%** | 75.10 | 66.28 | -11.74% | 165,590 |
| `weld-1368x2048` s6 d10 420 q56 t4 | 7 | 396.76 | 356.80 | **-10.07%** | 396.13 | 355.34 | -10.30% | 143,107 |
| `weld-1024x684` s4 d10 420 q56 t1 | 5 | 2300.76 | 2102.42 | **-8.62%** | 2290.87 | 2083.06 | -9.07% | 33,989 |
| `weld-1024x684` s6 d8 420 q56 t1 | 7 | 360.55 | 316.14 | **-12.32%** | 357.78 | 312.71 | -12.60% | 35,720 |
| `weld-1024x684` s6 d10 420 q56 t1 | 7 | 395.27 | 350.45 | **-11.34%** | 394.18 | 347.90 | -11.74% | 35,458 |
| `kodim03-768x512` s6 d10 420 q56 t1 | 7 | 110.04 | 97.89 | **-11.04%** | 109.69 | 97.06 | -11.51% | 18,886 |
| `weld-4096x2736` s6 d12 444 q60 t1* | 5 | 11578.94 | 8637.95 | -25.40%* | 9320.70 | 8439.96 | **-9.45%** | 706,789 |

\* On the 11.2 MP `weld-4096x2736` single-threaded run, macOS occasionally
scheduled long runs onto a slower core cluster (~11.6–13.8 s vs ~8.4–9.4 s),
inflating the 5-pair median difference; the uncontended `min` reduction
(`9320.70 ms` → `8439.96 ms`, **-9.45%**) and a back-to-back `/usr/bin/time`
check (`9570.4 ms` → `8725.4 ms`, **-8.83%**) align with the rest of the table.

Every pair produced byte-identical AVIF output between `main` and `after` (same
byte length and SHA-256 across all repetitions).

## Correctness and safety checks

- `python3 codecs/libavif-rs/tools/check_aom_golden.py`: **68 / 68** golden
  outputs matched bit-for-bit (all 68 C-confirmed); `release.json` untouched.
- SIMD + scalar identity corpus (`check_aom_simd_identity.py` cases compared
  against `main`): **152 / 152** bit-identical outputs (`76` SIMD + `76` scalar,
  `0` mismatches against `main`).
- `cargo xtask codecs --codec avif --stage static`: passed, including
  `tools/optimize_aom_overheads.py --check`, `tools/enable_aom_dispatch.py`
  (macOS 631 functions and Linux 420 functions), and `tools/check_translation.py`.
- `cargo xtask aom-unsafe --base main`: passed — safe share rose from `0.06%`
  (`316` lines) to `0.38%` (`1,978` lines) because the generated bitfield
  accessors are safe Rust; `unsafe` region count remained unchanged at `10,842`.
- `cargo xtask assembly`: passed (`0` assembly sites).
- `cargo test -p ferrisma-libaom -p ferrisma-libavif --release --locked`:
  `170` tests passed (`0` failed).
- `cargo test --features cli --locked`: passed.

## Reproduce

1. Generate the golden BMP corpus once via
   `python3 codecs/libavif-rs/tools/check_aom_golden.py`.
2. Build `encode_still` from `main` (`7358f4c2`) and from this branch with:
   ```sh
   cargo build --release --locked --manifest-path codecs/libavif-rs/Cargo.toml --example encode_still
   ```
3. Run interleaved pairs on each BMP in `codecs/libavif-rs/build/aom-golden/`
   using `encode_still <input.bmp> <output.avif> --speed=... --depth=... --quality=... --threads=... --repeat=1 --report-rtcd`
   (adding `--yuv444` for 4:4:4 cases) and compare `encode_us` and SHA-256.

Host: Apple M1 Ultra, macOS 27.2.1 (`26B131`),
`rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`.
