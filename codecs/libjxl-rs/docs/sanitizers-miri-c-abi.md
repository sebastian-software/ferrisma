# JPEG XL Port: Fuzzing, Rust Sanitizers, Miri, and Decoder C ABI Portability

This document establishes the evidence, tooling, and CI gates for GitHub issue #94:
1. Direct fuzzing of the Rust JPEG XL decoder (`ferrisma-libjxl`),
2. Rust-side sanitizer (ASan, LSan, TSan, UBSan) and Miri results, and
3. Decoder C ABI portability beyond 64-bit Linux x86-64 and macOS.

## 1. Direct Rust JXL Decoder Fuzzing

`ferrisma-libjxl` now has two complementary libFuzzer targets:

| Target | Crate | Entry point | Scope |
| --- | --- | --- | --- |
| `jxl_decode` | `fuzz/` (root) | [`fuzz/fuzz_targets/jxl_decode.rs`](../../../fuzz/fuzz_targets/jxl_decode.rs) | Direct `ferrisma-libjxl` decoder API (`jxl::jxl::decode`), two-byte option prefix, streaming vs. one-shot input, flush, output buffer vs. image-out callback, preview, extra channels, ICC/encoded color profiles, JPEG reconstruction, box decoding/decompression, scalar vs. SIMD dispatch, and zero-leak tracking `JxlMemoryManager`. |
| `djxl` | `codecs/libjxl-rs/fuzz/` | [`codecs/libjxl-rs/fuzz/fuzz_targets/djxl.rs`](../fuzz/fuzz_targets/djxl.rs) | Mechanical translation of upstream `tools/djxl_fuzzer.cc` and `tracking_memory_manager.cc` over `jxl::jxl::decode` with four trailing flag bytes and multithreaded `JxlThreadParallelRunner` (max 2 worker threads). |

### `jxl_decode` Harness Contract

- **Framing:** Two control bytes (`c0`, `c1`) followed by `1..=512 KiB` of untrusted JPEG XL bytes.
  - `c0` selects pixel data type (`FLOAT`, `UINT8`, `UINT16`, `FLOAT16`), channel layout (RGB/RGBA/Gray/GrayA), streaming chunked feed vs. one-shot input, image-out callback vs. output buffer, `keep_orientation`, and `coalescing`.
  - `c1` selects endianness/16-byte row alignment, `unpremultiply_alpha`, `render_spotcolors`, `decompress_boxes`, `jpeg_to_pixels`, scalar vs. detected SIMD dispatch (`set_decoder_simd_for_test` with RAII restoration), and progressive detail/bit depth.
- **Anti-OOM and anti-hang bounds:**
  - Maximum input size: `512 KiB`
  - Maximum pixels per frame/preview: `2^20` (`1,048,576`); total pixels across frames: `4 * 2^20`
  - Maximum ICC buffer: `4 MiB`; JPEG reconstruction buffer: `4 MiB`; box buffer: `1 MiB`
  - Event-loop cap: `2,048` iterations
  - Tracking `JxlMemoryManager`: `256 MiB` live cap, `512 MiB` cumulative cap; asserts **zero leaked allocations** after `jxl_decoder_destroy` on every exit path.
- **Seed corpus:** [`fuzz/scripts/seed_jxl_decode.py`](../../../fuzz/scripts/seed_jxl_decode.py) collects all tracked `*.jxl` fixtures from `tests/fixtures/` and `codecs/libjxl-rs/tests/data/` and prepends four diverse control prefixes covering all four output data types, streaming/one-shot modes, callback/buffer modes, boxes, and SIMD/scalar dispatch.

### Local Fuzz Smoke Evidence (macOS ARM64, 2026-12-09)

Run via `python3 codecs/libjxl-rs/tools/run_sanitizers.py --skip-sanitizers --fuzz-smoke --mode smoke`:

- **Host / toolchain:** macOS ARM64 (`aarch64-apple-darwin`), `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`, `cargo-fuzz 0.13.2`, `RUSTFLAGS="--cfg libavif_rs_asan"`.
- **Seed generator (`seed_jxl_decode.py`):** 369 tracked `.jxl` seeds written (`1,559,561` bytes total, min `13 B`, max `387,142 B`).
- **Port fuzz driver tests (`codecs/libjxl-rs/fuzz`):** `6 passed; 0 failed` in `2.28s`.
- **Direct `jxl_decode` libFuzzer smoke (ASan + sancov):**
  - `INITED`: `cov: 22564 ft: 59931 corp: 223/517Kb`
  - `DONE`: **500 runs in 1s** (`500 exec/s`), `cov: 22755 ft: 60819 corp: 263/566Kb`, peak RSS `418 MB`
  - **Findings:** 0 crashes, 0 leaks, 0 timeouts, 0 OOMs, 0 sanitizer reports.

## 2. Rust-Side Sanitizers and Miri

All Rust sanitizer and Miri lanes are orchestrated by [`codecs/libjxl-rs/tools/run_sanitizers.py`](../tools/run_sanitizers.py) (unit-tested in [`codecs/libjxl-rs/tools/run_sanitizers_test.py`](../tools/run_sanitizers_test.py)) and executed in CI by [`.github/workflows/jxl-sanitizers.yml`](../../../.github/workflows/jxl-sanitizers.yml) (path-scoped `smoke` on PRs, `full` in the weekly/pre-release deep tier via `deep.yml` → `nightly.yml` → `nightly-family.yml` with D5 issue reporting and release-gate enforcement, and manual `workflow_dispatch`).

### Runner Commands

```sh
# Local macOS ARM64 smoke (runs ASan, TSan, UBSan, Miri; skips Linux-only LSan)
python3 codecs/libjxl-rs/tools/run_sanitizers.py --mode smoke

# Strict Linux x86-64 smoke (runs ASan, LSan, TSan, UBSan, and Miri; fails on any skipped lane)
python3 codecs/libjxl-rs/tools/run_sanitizers.py --mode smoke --strict-platform

# Cross-target Decoder C ABI audit matrix
python3 codecs/libjxl-rs/tools/run_sanitizers.py --skip-sanitizers --check-c-abi-targets

# Direct fuzz smoke
python3 codecs/libjxl-rs/tools/run_sanitizers.py --skip-sanitizers --fuzz-smoke --mode smoke
```

### Lane Matrix and Local macOS ARM64 Results (2026-12-09)

Measured on `aarch64-apple-darwin` with `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)` and `miri 0.1.0 (5a2be9f5f0 2026-09-06)` in `--mode smoke --profile release`:

| Lane | Flags / Environment | Scope (`smoke`) | macOS ARM64 Result | Linux x86-64 CI |
| --- | --- | --- | --- | --- |
| **ASan** (`address`) | `-Zsanitizer=address -Cforce-frame-pointers=yes -Zbuild-std`, `RUST_MIN_STACK=67108864`, `ASAN_OPTIONS=detect_leaks=0:...` (macOS) / `detect_leaks=1:...` (Linux) | 109 unit + integration tests (`--lib`, `base`, `box_content_decoder`, `brotli_memory`, `decoder_api`, `decoder_input`, `decoder_public`, `decoder_state`, `frame_owners`, `retained_frame_owners`, `headers`, `thread_runners`, `dispatch_scope`) + `staticlib` C ABI build | **PASSED** (`109 passed, 0 failed`, `278.95s`) | Enabled (`ubuntu-24.04`, PR + weekly) |
| **LSan** (`leak`) | `-Zsanitizer=leak -Cforce-frame-pointers=yes -Zbuild-std`, `LSAN_OPTIONS=exitcode=23:print_suppressions=0` | Same 109-test smoke suite + `staticlib` C ABI build | **SKIP-PLATFORM** (`rustc -Zsanitizer=leak` rejects `aarch64-apple-darwin`) | Enabled (`ubuntu-24.04`, PR + weekly) |
| **TSan** (`thread`) | `-Zsanitizer=thread -Cforce-frame-pointers=yes -Zbuild-std`, `TSAN_OPTIONS=halt_on_error=1:second_deadlock_stack=1` | Same 109-test smoke suite (including `thread_runners` & multithreaded `decoder_public` callbacks) + `staticlib` C ABI build | **PASSED** (`109 passed, 0 failed`, `137.20s`) | Enabled (`ubuntu-24.04`, PR + weekly) |
| **UBSan** (`undefined`) | `-Zub-checks=yes -Cforce-frame-pointers=yes`, `UBSAN_OPTIONS=halt_on_error=1:print_stacktrace=1:exitcode=25` | Same 109-test smoke suite + `staticlib` C ABI build | **PASSED** (`109 passed, 0 failed`, `115.36s`) | Enabled (`ubuntu-24.04`, PR + weekly) |
| **Miri** (`miri`) | `cargo miri test`, `MIRIFLAGS=-Zmiri-disable-isolation`, `JXL_DECODER_TARGET=scalar` | 75 curated tests across `--lib` (including all 13 `thread_parallel_runner_internal` concurrency tests and `padded_bytes`), `base`, `box_content_decoder`, `brotli_memory`, `decoder_api`, `headers`, `retained_frame_owners`, `decoder_input` (24 raw-pointer/allocator tests), and 4 `decoder_public` end-to-end captures | **PASSED** (`75 passed, 0 failed`, `92.18s`) | Enabled (`ubuntu-24.04`, PR + weekly) |

**Extended local Miri verification (2026-12-09):** In addition to the 75 smoke tests above, the following heavier suites also ran cleanly under Miri on `aarch64-apple-darwin` with **0 errors**:
- `frame_owners`: 3 passed (`52.92s`)
- `decoder_state`: 2 passed (`70.01s`)
- `gain_map`: 6 passed (`2172.72s`)
- `toc`: 2 passed (`4862.63s`)

### Miri Scope and Honest Exclusions

- **`JXL_DECODER_TARGET=scalar`:** Forces `ferrisma-libjxl`'s pure-Rust scalar path so Miri checks Stacked Borrows, pointer provenance, alignment, uninitialized memory, custom memory-manager callbacks, and `ThreadParallelRunner` atomics/condvars without hitting unsupported platform SIMD intrinsics (`core::arch::aarch64` / `core::arch::x86_64`).
- **`-Zmiri-disable-isolation`:** Needed because `JXL_DECODER_TARGET` reads an environment variable and `decoder_public` / `thread_parallel_runner` inspect host concurrency/environment.
- **Excluded from Miri smoke (not skipped for soundness):**
  - `cpp-oracle` / `cpp-oracle-simd` tests (spawn external C++ subprocesses via FFI/OS exec).
  - `simd_*` tests (exercise platform SIMD intrinsics directly).
  - Multi-minute/multi-hour pure-compute interpreter suites (`gain_map`, `toc`, `bitstream::random_sequence_million_patches`), though `gain_map` and `toc` were separately verified clean locally as recorded above.
- **No UB or soundness findings** were triggered in `ferrisma-libjxl` across ASan, TSan, UBSan, or Miri.

## 3. Cross-Target Compilation & `#[repr(C)]` Layout Portability Beyond 64-Bit Linux and macOS

> **Update (2026-12-29, issue #743):** The temporary unpublished C ABI test crate
> `ferrisma-libjxl-abi` (`codecs/libjxl-rs/abi/`, which exported 114 C symbols
> for the `jxl_abi_rust` C harness) has been retired. `ferrisma-libjxl` remains
> a Rust-only `rlib` with zero unmangled C exports (enforced by
> `tests/no_c_abi_exports.rs`). All 18 `#[repr(C)]` struct layout assertions
> and 4 encoder/stats enum assertions moved into `src/jxl/decode.rs` and
> `src/jxl/encode.rs` (alongside `src/jxl/gain_map.rs`), the smoke roundtrip
> moved to `tests/public_api_smoke.rs` (covered by ASan/LSan/TSan/UBSan and
> Miri), and `--check-c-abi-targets` now verifies `ferrisma-libjxl` directly
> across all 11 targets below.

### Historical C ABI Surface Audited (2026-12-10, retired 2026-12-29)

- **Exported symbols (historical, 114 total in the retired `ferrisma-libjxl-abi` crate; 0 in `ferrisma-libjxl` since #496):**
  - 52 `decode.h` functions (formerly `codecs/libjxl-rs/abi/src/decode.rs`)
  - 49 `encode.h` + 4 `stats.h` functions (formerly `codecs/libjxl-rs/abi/src/encode.rs`)
  - 9 runner functions (`thread_parallel_runner.h` + `resizable_parallel_runner.h`, formerly `codecs/libjxl-rs/abi/src/threads.rs`)
- **Calling conventions & visibility:**
  - All 114 symbols use `extern "C"`, matching upstream `decode.h`, `encode.h`, `stats.h`, and runner headers (`JXL_EXPORT` uses the platform default C calling convention on x86 cdecl, Win64, SysV AMD64, and AAPCS64; no `__stdcall`).
  - On Windows (`x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`, `x86_64-pc-windows-gnu`), `cdylib` exports `#[unsafe(no_mangle)] pub extern "C" fn` symbols in the DLL export table + import library; C callers linking the Rust C ABI `staticlib` (`jxl_abi.lib` / `libjxl_abi.a`) against upstream headers must define `JXL_STATIC_DEFINE` so `JXL_EXPORT` does not expand to `__declspec(dllimport)`.
- **Integer widths & C types:**
  - `size_t` maps to `usize` across all parameters, returns, and `#[repr(C)]` struct fields (`JxlPixelFormat::align`, `IccProfileSpan::size`, `JxlColorProfile::num_channels`, `JxlEncoderOutputProcessor` / `JxlChunkedFrameInputSource` callbacks). Correct on all flat-address-space 32-bit ILP32 and 64-bit LP64/LLP64 targets.
  - `c_int` is used for `JXL_BOOL` (`i32` in structs, `c_int` in function parameters) and `events_wanted`. All target ABIs in scope have 32-bit `int`.
  - `c_char` is used only in `JxlDecoderGetExtraChannelName`, `JxlDecoderGetFrameName`, `JxlDecoderGetBoxType`, `JxlEncoderSetExtraChannelName`, `JxlEncoderSetFrameName`, `JxlEncoderAddBox`, and `JxlEncoderSetDebugImageCallback` labels, where pointers are immediately `.cast()` to `*const u8` / `*mut u8` / `*mut JxlBoxType`; behavior is invariant across signed `c_char` (x86/x86-64/macOS) and unsigned `c_char` (Linux ARM/AArch64/RISC-V).
  - `c_long` / `c_ulong` does **not** appear anywhere in the decoder or encoder C ABI (`abi/src/decode.rs`, `abi/src/encode.rs`, `abi/src/threads.rs`, or public `#[repr(C)]` structs). Internal uses (`src/jxl/quantizer.rs:280` matching `std::lround`, `src/jxl/modular/encoding/enc_ma.rs:341` matching `0LU`) explicitly account for 32-bit `long` on Windows LLP64 and 32-bit targets.
  - Public enums use `#[repr(transparent)] pub struct ...(pub u32)` (or `#[repr(u32)]` / `#[repr(i32)]` with `assert_c_layout!` verifying size 4, align 4), matching standard 4-byte C `enum` representations (GCC/Clang/MSVC without `-fshort-enums`).
  - `memory_manager.rs` uses `DEFAULT_ALIGNMENT = align_of::<u128>()` (16 bytes on both 32-bit and 64-bit targets in Rust 1.94+), satisfying `malloc` alignment requirements everywhere.

### Cross-Target Compilation & Layout Matrix

Tested locally on macOS ARM64 (`2026-12-10`) using `run_sanitizers.py --skip-sanitizers --check-c-abi-targets --no-build-std-fallback --strict-targets` with prebuilt `rust-std` for all 11 targets (matching `.github/workflows/jxl-sanitizers.yml`), covering all 18 `#[repr(C)]` structs (16 decoder/common/gain-map + `JxlEncoderOutputProcessor` and `JxlChunkedFrameInputSource`) and all 4 encoder/stats enums (`JxlEncoderStatus`, `JxlEncoderError`, `JxlEncoderFrameSettingId`, `JxlEncoderStatsKey`):

| Target Triple | Data Model / ABI | Local Result (2026-12-10) | CI (`ubuntu-24.04`) | Struct Layout Assertions | Notes |
| --- | --- | --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | 64-bit LP64, LE | **PASS** (0 crate warnings) | Prebuilt `std` check (enforced) | All 18 `#[repr(C)]` structs + 4 encoder/stats enums verified at compile time | Baseline Linux 64-bit reference |
| `aarch64-apple-darwin` | 64-bit LP64, LE | **PASS** (0 crate warnings) | Prebuilt `std` check (enforced) | All 18 structs + 4 enums verified | Baseline macOS ARM64 reference |
| `x86_64-apple-darwin` | 64-bit LP64, LE | **PASS** (0 crate warnings) | Prebuilt `std` check (enforced) | All 18 structs + 4 enums verified | macOS x86-64 |
| `aarch64-unknown-linux-gnu` | 64-bit LP64, LE | **PASS** (0 crate warnings) | Prebuilt `std` check (enforced) | All 18 structs + 4 enums verified | Unsigned `c_char`, NEON SIMD |
| `x86_64-pc-windows-msvc` | 64-bit LLP64, LE | **PASS** (0 crate warnings) | Prebuilt `std` check (enforced) | All 18 structs + 4 enums verified | 32-bit `c_long`, 64-bit `size_t`, AVX2 SIMD |
| `x86_64-pc-windows-gnu` | 64-bit LLP64, LE | **PASS** (0 crate warnings) | Prebuilt `std` check (enforced) | All 18 structs + 4 enums verified | MinGW 64-bit |
| `aarch64-pc-windows-msvc` | 64-bit LLP64, LE | **PASS** (0 crate warnings) | Prebuilt `std` check (enforced) | All 18 structs + 4 enums verified | Windows ARM64, NEON SIMD |
| `riscv64gc-unknown-linux-gnu` | 64-bit LP64, LE | **PASS** (0 crate warnings) | Prebuilt `std` check (enforced) | All 18 structs + 4 enums verified | Scalar-only, unsigned `c_char` |
| `i686-unknown-linux-gnu` | 32-bit ILP32 (SysV i386), LE | **PASS** (0 crate warnings) | Prebuilt `std` check (enforced) | All 18 structs + 4 enums verified (`align_of::<f64>() == 4`) | `JxlColorEncoding` 92/4, `JxlColorProfile` 104/4, `JxlGainMapBundle` 120/4, `JxlEncoderOutputProcessor` 20/4, `JxlChunkedFrameInputSource` 24/4 |
| `armv7-unknown-linux-gnueabihf` | 32-bit ILP32 (ARM EABI), LE | **PASS** (0 crate warnings) | Prebuilt `std` check (enforced) | All 18 structs + 4 enums verified (`align_of::<f64>() == 8`) | `JxlColorEncoding` 104/8, `JxlColorProfile` 120/8, `JxlGainMapBundle` 136/8, `JxlEncoderOutputProcessor` 20/4, `JxlChunkedFrameInputSource` 24/4 |
| `wasm32-unknown-unknown` | 32-bit wasm32, LE | **PASS** (0 crate warnings) | Prebuilt `std` check (enforced) | All 18 structs + 4 enums verified (`align_of::<f64>() == 8`) | 32-bit WebAssembly, scalar-only |

### 32-Bit Portability Resolutions (#453) and Encoder C ABI (#105)

1. **Fixed 32-bit constant overflow (`codecs/libjxl-rs/src/jxl/encode_internal.rs`):**
   - `LARGE_BOX_CONTENT_SIZE_THRESHOLD` now evaluates `0x1_0000_0000_u64 - SMALL_BOX_HEADER_SIZE as u64` in `u64` before converting to `usize` (`0xFFFF_FFF8`), matching upstream `encode_internal.h` (`static constexpr size_t kLargeBoxContentSizeThreshold = 0x100000000ull - kSmallBoxHeaderSize;`) with a compile-time non-truncation assertion.
2. **Added 32-bit ILP32 / wasm32 `#[repr(C)]` layout assertions (`decode_abi.rs`, `encode_abi.rs`, `gain_map.rs`):**
   - Pointer-width-invariant structs and enums are asserted unconditionally across all targets.
   - `#[cfg(target_pointer_width = "32")]` asserts exact sizes, alignments, and field offsets for all pointer-sized structs (`JxlPixelFormat`: 16/4; `JxlMemoryManager`: 12/4; `JxlCmsInterface`: 32/4; `JxlEncoderOutputProcessor`: 20/4; `JxlChunkedFrameInputSource`: 24/4) and splits `u64`/`f64`-containing structs on `align_of::<f64>()` (`4` on System V i386 `i686-unknown-linux-gnu` vs. `8` on ARM EABI `armv7-unknown-linux-gnueabihf`, `wasm32`, and Windows 32-bit MSVC). All 18 struct layouts and 4 encoder/stats enums were cross-checked with Clang `_Static_assert` against the pinned upstream `lib/include/jxl/*.h` headers.
3. **Eliminated non-`x86_64`/non-`aarch64` uninhabited `hwy::Target` warnings:**
   - Gated SIMD-only imports/helpers in `enc_fast_lossless.rs` and `enc_fast_lossless_simd.rs` and silenced uninhabited-`Target` warnings in `hwy/mod.rs` and the three SIMD render pipeline stages, bringing all 11 targets (including `riscv64gc`, `i686`, `armv7`, and `wasm32`) to **0 crate warnings**.
4. **Runtime C-ABI execution beyond 64-bit Linux/macOS:**
   - Compilation and compile-time `assert_c_layout!` verification now prove full C ABI layout and signature compatibility across all **11/11 targets** (64-bit Linux x86-64/ARM64/RISC-V64, macOS ARM64/x86-64, Windows x86-64 MSVC/GNU and ARM64 MSVC, plus 32-bit Linux i686/ARMv7 and wasm32).
   - Runtime execution of a C caller linked against `jxl.dll`/`jxl.lib` on a Windows runner or a 32-bit C harness remains an optional follow-up if those platforms are promoted to a runtime release tier.
