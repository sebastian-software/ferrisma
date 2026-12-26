# Extended Sanitizer Matrix (`TSan`, `LSan`, `UBSan`, `MSan`, and Native `VMAF`)

This guide documents `codecs/libavif-rs/tools/run_sanitizers.py` and `.github/workflows/avif-sanitizers.yml`, which extend AddressSanitizer parity ([ADR 0009](adr/0009-address-sanitizer-parity.md), [ADR 0052](adr/0052-compare-separately-instrumented-native-root-consumers.md)) with ThreadSanitizer (`thread`), LeakSanitizer (`leak`), UndefinedBehaviorSanitizer (`undefined`), MemorySanitizer (`memory`), and native `libvmaf` instrumentation planning across `ferrisma-libaom`, `ferrisma-dav1d`, and `ferrisma-libavif-sharpyuv` ([issue #149](https://github.com/sebastian-software/ferrisma/issues/149)).

## Sanitizer and Platform Matrix

All sanitizer runs use the pinned nightly toolchain in `rust-toolchain.toml` (`nightly-2026-09-07`, LLVM 23.1.1) and build inside separate `codecs/libavif-rs/build/sanitizers-<host>-<profile>/` trees so ordinary Release/Debug artifacts are never overwritten.

| Sanitizer | CLI flag | macOS ARM64 (`aarch64-apple-darwin`) | Linux x86-64 (`x86_64-unknown-linux-gnu`) | Rust flags (`CARGO_ENCODED_RUSTFLAGS`) | Cargo `-Zbuild-std` | C/C++ Clang flags & runtime |
| --- | --- | --- | --- | --- | --- | --- |
| **ASan** (existing) | Covered by `tools/aom_sanitizer.py`, `tools/check_dav1d_api.py --asan`, `tools/check_dav1d_faults.py --asan`, and `tools/check_sharpyuv_alloc.py --asan`. The nightly `oracle` job for libavif (`nightly-avif.yml`) uses only `-Zsanitizer=address` and does not instrument the original | Supported (`librustc-nightly_rt.asan.dylib`, ADR 0009 / ADR 0052) | Supported (`librustc-nightly_rt.asan.a`, ADR 0052) | `-Zsanitizer=address`, `-Zexternal-clangrt`, `-Cforce-frame-pointers=yes` | Not required for parity scripts | `-fsanitize=address -fno-omit-frame-pointer` linked against Rust nightly's ASan runtime |
| **TSan** | `--sanitizer thread` | **Supported** (native) | **Supported** (CI PR + weekly) | `-Zsanitizer=thread`, `-Cforce-frame-pointers=yes` | **Required** (`rust-src` component; enforces sanitizer ABI match and instruments `std` synchronization) | Compile: `-fsanitize=thread -fno-omit-frame-pointer`; Link: `-fno-sanitize=thread` + nightly `librustc-nightly_rt.tsan.{dylib,a}` |
| **UBSan** | `--sanitizer undefined` | **Supported** (native) | **Supported** (CI PR + weekly) | `-Zub-checks=yes`, `-Cforce-frame-pointers=yes` (preserves workspace `Cargo.toml` C2Rust `overflow-checks = false` contract) | Not required | Compile & link: `-fsanitize=undefined -fno-sanitize-recover=undefined -fno-omit-frame-pointer` (Clang UBSan runtime) |
| **LSan** | `--sanitizer leak` | **Unsupported** (`rustc -Zsanitizer=leak` rejects `aarch64-apple-darwin`); cleanly recorded `skipped-platform` with Linux command | **Supported** (CI PR + weekly) | `-Zsanitizer=leak`, `-Cforce-frame-pointers=yes` | **Required** (`rust-src` component; sanitizer ABI match on nightly) | Compile: `-fno-omit-frame-pointer`; Link: `-fno-sanitize=leak` + nightly `-Wl,--whole-archive librustc-nightly_rt.lsan.a -Wl,--no-whole-archive` |
| **MSan** | `--sanitizer memory` | **Unsupported** (`rustc -Zsanitizer=memory` rejects `aarch64-apple-darwin`); cleanly recorded `skipped-platform` with Linux command | **Supported** (CI weekly / manual deep) | `-Zsanitizer=memory`, `-Zsanitizer-memory-track-origins=2`, `-Cforce-frame-pointers=yes`, `-Cdebuginfo=1` | **Required** (`rust-src` component; instruments `std` to prevent uninitialized-shadow false positives) | Compile: `-fsanitize=memory -fsanitize-memory-track-origins=2 -fno-omit-frame-pointer`; Link: `-fno-sanitize=memory` + nightly `-Wl,--whole-archive librustc-nightly_rt.msan.a -Wl,--no-whole-archive` |
| **Native VMAF** | `--vmaf` (`--vmaf-source <dir>`) | Planned only (`skipped-disabled` by ADR 0057 / `skipped-platform` if `--vmaf-source` supplied) | Planned by default (`skipped-disabled` by ADR 0057); executes Meson `-Db_sanitize=...` when `--vmaf-source <dir>` is provided | N/A (`ferrisma-libaom` compiles with `CONFIG_TUNE_VMAF=0`) | N/A | Meson `setup ... -Ddefault_library=static -Denable_asm=false -Db_sanitize={thread,leak,memory,undefined}` with Clang `CC`/`CXX` |

### Why `-Zbuild-std` is required for `thread`, `leak`, and `memory`

The pinned Rust nightly (`nightly-2026-09-07`) rejects mixing a crate compiled with `-Zsanitizer=...` against a precompiled standard library built without that sanitizer (`error: mixing -Zsanitizer will cause an ABI mismatch`), and TSan/MSan also require instrumented `std` synchronization and memory-shadow tracking to avoid false positives. Install the source component once before running `thread`, `leak`, or `memory`:

```sh
rustup component add rust-src
```

Every Cargo invocation passes `--target <target-triple>` explicitly so host build scripts and proc-macros are built for the host without target sanitizer flags. Static archives for C-ABI harnesses are built via `cargo rustc --lib --crate-type staticlib` so no unused `cdylib` is linked with conflicting sanitizer runtimes.

### Runtime Linkage Verification

Before executing any C-ABI harness binary, `tools/run_sanitizers.py` inspects the executable with `nm` and `otool` (macOS) or `readelf`/`ldd` (Linux), and writes a linker map (`*.map`):

- **Mach-O (`thread`)**: requires `___tsan_init` as an undefined import (`U`) and verifies every `tsan` `LC_LOAD_DYLIB` entry resolves via `LC_RPATH` to the exact Rust nightly `librustc-nightly_rt.tsan.dylib` (preventing mixed AppleClang/Rust runtimes).
- **ELF (`thread`, `leak`, `memory`)**: requires `__tsan_init`, `__lsan_init`, or `__msan_init` to be defined (`T`/`t`/`W`/`w`) from the nightly static runtime archive and verifies zero conflicting dynamic `libtsan`/`liblsan`/`libmsan` shared libraries appear in `DT_NEEDED`.
- **UBSan (`undefined`)**: requires `__ubsan_handle_*` / `___ubsan_handle_*` symbols in every C-ABI harness executable.

## Crate Coverage

| Crate selector | Workspace crate(s) | Rust test suites | Clang C-ABI harness |
| --- | --- | --- | --- |
| `aom` | `ferrisma-libaom` | `--lib` (`jump` unit tests), `fault_sweeps` (multi-threaded worker creation/sync fault sweeps, allocation overflow checks, VMAF-disabled rejection, multi-threaded tiled tuning roundtrips), `feature_configs`, `dispatch_scope` (+ `dsp_golden` in `--mode full`) | `tests/ports/aom_roundtrip.c` linked against `libaom.a` (`g_threads = 2`; 8/10/12-bit 420/444/mono in `smoke`, all 12 depth/chroma/mono combinations in `full`) |
| `dav1d` | `ferrisma-dav1d`, `ferrisma-dav1d-kernels`, `ferrisma-libavif` | `ferrisma-libavif --test safe_api` (+ `aom_feature_configs` in `--mode full`) exercising `CodecChoice::Dav1d` across 8/10/12-bit, alpha, multi-frame, custom IO, and panic boundaries | `tests/ports/dav1d_api.c` linked against `libdav1d.a` covering `invalid`, `logging`, and multi-threaded 3-frame IVF decodes (`n_threads=1,2,4`, `max_frame_delay=1,2`, `apply_grain=0,1`, custom allocator callbacks, and allocation-failure injection) extracted offline from tracked upstream 8-bit (`colors_sdr_srgb.avif`), 10-bit (`colors_hdr_p3.avif`), and 12-bit (`weld_sato_12B_8B_q0.avif`) AVIF fixtures, verifying identical pixel hashes across thread counts and zero leaked callbacks (`live == [0, 0, 0]`) |
| `sharpyuv` | `ferrisma-libavif-sharpyuv`, `ferrisma-sharpyuv` | `ferrisma-libavif-sharpyuv --lib --tests` (`cross_port` + `cross_port_cold_threads` 8-thread cold-start barrier) | `tests/sharpyuv/extraction_boundaries.c` linked against `libsharpyuv.a` (all 16 signed-layout / negative-stride / guard-byte hash checks) |

## Native VMAF Status (ADR 0057)

Per [ADR 0057](adr/0057-translate-libaom-without-vmaf-tuning.md), `ferrisma-libaom` is compiled with `-DCONFIG_TUNE_VMAF=0` and does not vendor or link native `libvmaf` (and `crates/aom/tests/fault_sweeps.rs` verifies upstream's `CONFIG_TUNE_VMAF=0` rejection paths under every sanitizer).

Passing `--vmaf` to `tools/run_sanitizers.py` records the ADR 0057 status (`config_tune_vmaf: 0`, `status: "skipped-disabled"`) together with exact Meson sanitizer setup/compile/test commands (`-Db_sanitize={thread,leak,memory,undefined}`, `-Ddefault_library=static`, `-Denable_asm=false`, `-Dc_args`/`-Dcpp_args`) in `sanitizer-summary.json`. If a future consumer re-enables `CONFIG_TUNE_VMAF=1` with a native `libvmaf` checkout on GNU Linux x86-64, pass `--vmaf-source /path/to/vmaf` to configure, build, and test instrumented `libvmaf` directly.

## Local Usage

Run from the repository root:

```sh
# Dry-run: print full platform capability matrix, commands, and VMAF plan
python3 codecs/libavif-rs/tools/run_sanitizers.py --sanitizer all --crate all --vmaf --dry-run

# Run host-supported sanitizers (macOS ARM64: TSan + UBSan; Linux x86-64: all four)
python3 codecs/libavif-rs/tools/run_sanitizers.py --sanitizer all --crate all --vmaf --mode smoke

# Targeted single sanitizer / single crate
python3 codecs/libavif-rs/tools/run_sanitizers.py --sanitizer thread --crate dav1d --mode full
python3 codecs/libavif-rs/tools/run_sanitizers.py --sanitizer undefined --crate aom,sharpyuv

# Use Homebrew LLVM 16 on macOS ARM64
python3 codecs/libavif-rs/tools/run_sanitizers.py \
  --sanitizer thread,undefined \
  --llvm-prefix /opt/homebrew/opt/llvm@16

# Linux x86-64 LSan and MSan (strict platform enforcement)
python3 codecs/libavif-rs/tools/run_sanitizers.py --sanitizer leak --crate all --strict-platform
python3 codecs/libavif-rs/tools/run_sanitizers.py --sanitizer memory --crate all --vmaf --strict-platform

# Optional Linux x86-64 native libvmaf instrumentation when CONFIG_TUNE_VMAF=1 is restored
python3 codecs/libavif-rs/tools/run_sanitizers.py \
  --sanitizer thread,undefined \
  --vmaf-source /path/to/vmaf \
  --strict-platform
```

Results are written to `codecs/libavif-rs/build/sanitizers-<host>-<profile>/sanitizer-summary.json`, with per-crate logs under `<build-dir>/<sanitizer>/logs/` and linker maps under `<build-dir>/<sanitizer>/c-harness/*.map`.

## Verified Local Results (macOS ARM64)

Verified on 2026-12-09 on macOS ARM64 (`aarch64-apple-darwin`, `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`, `Apple clang version 21.0.0`, `rust-src` installed) via:

```sh
python3 codecs/libavif-rs/tools/run_sanitizers.py --sanitizer all --crate all --vmaf --mode smoke --jobs 4
```

- **ThreadSanitizer (`thread`)**: **PASSED** (0 data races, 0 suppressions, 466.1s including cold `-Zbuild-std` + release instrumentation):
  - `aom` (`ferrisma-libaom`): **19 / 19** Rust tests passed; **3 / 3** `aom_roundtrip.c` multi-threaded (`g_threads=2`) C-ABI cases passed; Mach-O runtime verified (`___tsan_init` -> nightly `librustc-nightly_rt.tsan.dylib`).
  - `dav1d` (`ferrisma-dav1d`): **13 / 13** `ferrisma-libavif` `safe_api` Rust tests passed; **11 / 11** `dav1d_api.c` C-ABI cases passed (8/10/12-bit, `n_threads=1,2,4`, `max_frame_delay=1,2`, custom allocator + allocation failure, `live == [0, 0, 0]`); Mach-O runtime verified.
  - `sharpyuv` (`ferrisma-libavif-sharpyuv`): **4 / 4** Rust tests passed (including 8-thread cold-start barrier); **1 / 1** `extraction_boundaries.c` (16 signed-layout cases) passed; Mach-O runtime verified.
- **UndefinedBehaviorSanitizer (`undefined`)**: **PASSED** (0 UB findings, 0 suppressions, 186.7s):
  - `aom`: **19 / 19** Rust tests (`-Zub-checks=yes`) + **3 / 3** Clang UBSan C-ABI cases passed (`3` `__ubsan_handle_*` symbols verified).
  - `dav1d`: **13 / 13** Rust tests + **11 / 11** Clang UBSan C-ABI cases passed (`7` `__ubsan_handle_*` symbols verified).
  - `sharpyuv`: **4 / 4** Rust tests + **1 / 1** Clang UBSan C-ABI harness passed (`2` `__ubsan_handle_*` symbols verified).
- **LeakSanitizer (`leak`) & MemorySanitizer (`memory`)**: cleanly reported `skipped-platform` on macOS ARM64 with exact Linux x86-64 invocation commands.
- **Native VMAF (`--vmaf`)**: cleanly reported `skipped-disabled` per ADR 0057 (`CONFIG_TUNE_VMAF=0`) with Meson plans for all four sanitizers.
- **Totals**: **72 / 72** Rust tests passed, **30 / 30** C-ABI harness cases passed, **0** failed.
- **Homebrew LLVM 16 spot check**: verified `libsharpyuv.a` + `extraction_boundaries.c` also link and pass cleanly under `/opt/homebrew/opt/llvm@16/bin/clang` for both TSan (single Rust nightly dylib) and UBSan.

## CI Workflow (`.github/workflows/avif-sanitizers.yml`)

- **Pull requests (path-scoped)**: runs `unit-tests` (`sanitizers_test.py` + Linux dry-run plan) followed by parallel `ubuntu-24.04` jobs for `undefined`, `thread`, and `leak` in `smoke` mode across `aom`, `dav1d`, and `sharpyuv` (`--strict-platform --vmaf`) when AVIF port sources (`src/**`, `crates/{aom,dav1d,dav1d-kernels,sharpyuv}/**`, `crates/libsharpyuv-core/**`), sanitizer harnesses/tests, docs, or the workflow change. `linux-msan-deep` stays off PRs.
- **Deep tier (`deep.yml` → `nightly.yml` → `nightly-family.yml`, weekly Sunday `17 7 * * 0` UTC and pre-release)**: runs `undefined`, `thread`, and `leak` in `full` mode plus `linux-msan-deep` (`--sanitizer memory --mode full --vmaf --strict-platform`), covered by D5 failure issue reporting and the release validation gate.
- **Manual `workflow_dispatch`**: selectable `sanitizer` (`all`, `thread`, `leak`, `memory`, `undefined`), `crate` (`all`, `aom`, `dav1d`, `sharpyuv`), `mode` (`smoke`, `full`), and `include_vmaf`.
- **Artifacts**: uploads `sanitizer-summary.json`, per-crate logs, and linker `.map` files for 30 days.
