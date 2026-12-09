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

All Rust sanitizer and Miri lanes are orchestrated by [`codecs/libjxl-rs/tools/run_sanitizers.py`](../tools/run_sanitizers.py) (unit-tested in [`codecs/libjxl-rs/tools/run_sanitizers_test.py`](../tools/run_sanitizers_test.py)) and executed in CI by [`.github/workflows/jxl-sanitizers.yml`](../../../.github/workflows/jxl-sanitizers.yml).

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

## 3. Decoder C ABI Portability Beyond 64-Bit Linux and macOS

### C ABI Surface Audited (Read-Only)

- **Exported symbols (61 total, always compiled in `rlib`, `staticlib`, and `cdylib`):**
  - 52 `decode.h` functions in [`codecs/libjxl-rs/src/jxl/decode_abi.rs`](../src/jxl/decode_abi.rs) (`#[unsafe(no_mangle)] pub [unsafe] extern "C" fn Jxl...`)
  - 9 runner functions (`thread_parallel_runner.h` + `resizable_parallel_runner.h`) in [`codecs/libjxl-rs/src/threads/abi.rs`](../src/threads/abi.rs)
- **Calling conventions & visibility:**
  - All 61 symbols use `extern "C"`, matching upstream `decode.h` (`JXL_EXPORT` uses the platform default C calling convention on x86 cdecl, Win64, SysV AMD64, and AAPCS64; no `__stdcall`).
  - On Windows (`x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`, `x86_64-pc-windows-gnu`), `cdylib` exports `#[unsafe(no_mangle)] pub extern "C" fn` symbols in the DLL export table + import library; C callers linking the Rust `staticlib` (`jxl.lib` / `libjxl.a`) against upstream headers must define `JXL_STATIC_DEFINE` so `JXL_EXPORT` does not expand to `__declspec(dllimport)`.
- **Integer widths & C types:**
  - `size_t` maps to `usize` across all parameters, returns, and `#[repr(C)]` struct fields (`JxlPixelFormat::align`, `IccProfileSpan::size`, `JxlColorProfile::num_channels`). Correct on all flat-address-space 32-bit ILP32 and 64-bit LP64/LLP64 targets.
  - `c_int` is used for `JXL_BOOL` (`i32` in structs, `c_int` in function parameters) and `events_wanted`. All target ABIs in scope have 32-bit `int`.
  - `c_char` is used only in `JxlDecoderGetExtraChannelName`, `JxlDecoderGetFrameName`, and `JxlDecoderGetBoxType`, where pointers are immediately `.cast()` to `*mut u8` / `*mut JxlBoxType`; behavior is invariant across signed `c_char` (x86/x86-64/macOS) and unsigned `c_char` (Linux ARM/AArch64/RISC-V).
  - `c_long` / `c_ulong` does **not** appear anywhere in the decoder C ABI (`decode_abi.rs`, `threads/abi.rs`, or public `#[repr(C)]` structs). Internal uses (`src/jxl/quantizer.rs:280` matching `std::lround`, `src/jxl/modular/encoding/enc_ma.rs:341` matching `0LU`) explicitly account for 32-bit `long` on Windows LLP64 and 32-bit targets.
  - Public enums use `#[repr(transparent)] pub struct ...(pub u32)`, matching standard 4-byte C `enum` representations (GCC/Clang/MSVC without `-fshort-enums`).
  - `memory_manager.rs` uses `DEFAULT_ALIGNMENT = align_of::<u128>()` (16 bytes on both 32-bit and 64-bit targets in Rust 1.94+), satisfying `malloc` alignment requirements everywhere.

### Cross-Target Compilation & Layout Matrix

Tested locally on macOS ARM64 (`2026-12-09`) using `run_sanitizers.py --skip-sanitizers --check-c-abi-targets` (prebuilt `rust-std` where installed; `-Zbuild-std=std` fallback otherwise) and wired in CI with prebuilt `rustup target add` for all 11 targets:

| Target Triple | Data Model / ABI | Local Result (2026-12-09) | CI (`ubuntu-24.04`) | Struct Layout Assertions | Notes |
| --- | --- | --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | 64-bit LP64, LE | **PASS** (`18.0s`, 0 crate warnings) | Prebuilt `std` check | All 16 `#[repr(C)]` structs verified at compile time | Baseline Linux 64-bit reference |
| `aarch64-apple-darwin` | 64-bit LP64, LE | **PASS** (`4.9s`, 0 crate warnings) | Prebuilt `std` check | All 16 structs verified | Baseline macOS ARM64 reference |
| `x86_64-apple-darwin` | 64-bit LP64, LE | **PASS** (`5.0s`, 0 crate warnings) | Prebuilt `std` check | All 16 structs verified | macOS x86-64 |
| `aarch64-unknown-linux-gnu` | 64-bit LP64, LE | **PASS** (`17.9s`, 0 crate warnings) | Prebuilt `std` check | All 16 structs verified | Unsigned `c_char`, NEON SIMD |
| `x86_64-pc-windows-msvc` | 64-bit LLP64, LE | **PASS** (`16.1s`, 0 crate warnings) | Prebuilt `std` check | All 16 structs verified | 32-bit `c_long`, 64-bit `size_t`, AVX2 SIMD |
| `x86_64-pc-windows-gnu` | 64-bit LLP64, LE | Skipped locally (`-Zbuild-std` needs `x86_64-w64-mingw32-dlltool`) | Prebuilt `std` check (enforced) | All 16 structs verified in CI | MinGW 64-bit |
| `aarch64-pc-windows-msvc` | 64-bit LLP64, LE | **PASS** (`16.8s`, 0 crate warnings) | Prebuilt `std` check | All 16 structs verified | Windows ARM64, NEON SIMD |
| `riscv64gc-unknown-linux-gnu` | 64-bit LP64, LE | **PASS** (`16.7s`, 7 crate warnings) | Prebuilt `std` check | All 16 structs verified | Scalar-only; uninhabited `hwy::Target` warnings |
| `i686-unknown-linux-gnu` | 32-bit ILP32 (SysV i386), LE | **KNOWN-BLOCKER** (`E0080`) | Enforced blocker tracking | **Skipped** (`#[cfg(target_pointer_width = "64")]`) | Blocked at `encode_internal.rs:767`; `alignof(double) == 4` |
| `armv7-unknown-linux-gnueabihf` | 32-bit ILP32 (ARM EABI), LE | **KNOWN-BLOCKER** (`E0080`) | Enforced blocker tracking | **Skipped** (`#[cfg(target_pointer_width = "64")]`) | Blocked at `encode_internal.rs:767`; `alignof(double) == 8` |
| `wasm32-unknown-unknown` | 32-bit wasm32, LE | Skipped locally (offline `-Zbuild-std` needs `dlmalloc`) | Prebuilt `std` check (`known-blocker` tracked) | **Skipped** (`#[cfg(target_pointer_width = "64")]`) | Blocked at `encode_internal.rs:767`; `alignof(double) == 8` |

### Exact Findings Blocking 32-Bit Targets (Actionable Follow-Up)

1. **Compile error `E0080` on every 32-bit target (`codecs/libjxl-rs/src/jxl/encode_internal.rs:767`):**
   ```rust
   pub const SMALL_BOX_HEADER_SIZE: usize = 8;
   pub const LARGE_BOX_CONTENT_SIZE_THRESHOLD: usize = 0x1_0000_0000 - SMALL_BOX_HEADER_SIZE;
   ```
   On 32-bit `usize`, `0x1_0000_0000` wraps to `0_usize` and subtracting `8` fails constant evaluation (`error[E0080]: attempt to compute 0_usize - 8_usize, which would overflow`). Even though this constant belongs to the encoder container writer, `ferrisma-libjxl` compiles encoder and decoder in one crate, blocking the decoder C ABI on `i686`, `armv7`, and `wasm32`.
   - **Minimal fix:** Change `LARGE_BOX_CONTENT_SIZE_THRESHOLD` to `u64` (`0x1_0000_0000_u64 - SMALL_BOX_HEADER_SIZE as u64`) and compare `(size as u64) >= LARGE_BOX_CONTENT_SIZE_THRESHOLD`.
2. **Missing 32-bit `#[repr(C)]` layout assertions (`decode_abi.rs:65`, `gain_map.rs:100`):**
   - Both `decode_abi::layouts` and `gain_map`'s `JxlGainMapBundle` checks are gated on `#[cfg(target_pointer_width = "64")]`.
   - On 32-bit targets, pointer/size structs shrink (`JxlPixelFormat`: 16 bytes align 4; `JxlMemoryManager`: 12 bytes align 4; `JxlCmsInterface`: 32 bytes align 4).
   - **Critical 32-bit `f64`/`u64` alignment split:** System V i386 (`i686-unknown-linux-gnu`) aligns `double` and `uint64_t` to **4 bytes**, whereas Windows 32-bit MSVC (`i686-pc-windows-msvc`), ARM EABI (`armv7-unknown-linux-gnueabihf`), and `wasm32` align them to **8 bytes**. This changes padding and total size for `JxlColorEncoding`, `JxlHeaderExtensions`, `JxlColorProfile`, and `JxlGainMapBundle`. Any 32-bit layout assertion module must key on `align_of::<f64>()` (or target ABI) and be validated against `tools/oracle/decoder_abi_layout.c` compiled with the target's C compiler.
3. **Uninhabited `hwy::Target` warnings on non-`x86_64`/non-`aarch64` targets:**
   - `codecs/libjxl-rs/src/jxl/hwy/mod.rs` defines `Target` with only `aarch64` and `x86_64` variants, emitting 7 warnings (`unreachable_code`, `unused_imports`, `dead_code`) on `riscv64`, `i686`, and `armv7`.
4. **Runtime C-ABI execution beyond 64-bit Linux/macOS:**
   - Compilation and compile-time `assert_c_layout!` verification now prove full C ABI layout and signature compatibility on **64-bit Windows (x86-64 MSVC/GNU, ARM64 MSVC)** and **64-bit Linux ARM64/RISC-V64**.
   - Runtime execution of a C caller linked against `jxl.dll`/`jxl.lib` on a Windows runner (running `decoder_abi_layout.c` + `decoder_public_driver.h`) remains a straightforward follow-up if Windows C-ABI runtime gating is promoted to a release tier.
