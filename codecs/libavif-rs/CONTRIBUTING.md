# Working on the mechanical port

Run commands in this guide from `codecs/libavif-rs` unless stated otherwise.
See the [Ferrisma README](../../README.md), [project status](../../docs/status.md),
and [codec guide](../../docs/codecs.md) for workspace setup and current gates.

Use US English and Conventional Commits. Commit coherent verified steps
separately. Keep results, error codes, and messages identical to the pinned C
source. Record lasting decisions in `docs/adr/`. Open work,
including later redesign and optimization candidates, belongs in a GitHub issue;
do not add planning or status documents to the repository.

Treat `upstream/libavif`, `upstream/libwebp`, `upstream/dav1d`, and `upstream/aom` as immutable.
`cargo xtask provenance --codec avif` checks every file, including tests and fixtures.
Do not replace missing functionality with
stubs or a C fallback.

Normal Rust builds always use the workspace AOM, dav1d, and SharpYUV crates,
with no system implementation as a fallback.

`ferrisma-libavif` is a library for Rust only and has no C interface (ADR 0002).
The package `oracle` builds the original libavif with a C compiler, gives the
same random input to both, and compares everything that comes out:

```sh
cargo test -p ferrisma-libavif-oracle --release
ORACLE_SCALE=12 ORACLE_SEED=7 cargo test -p ferrisma-libavif-oracle --release
```

A failure names its case; `ORACLE_CASE` runs only that one. Add cases there when
you change what the library can do. AddressSanitizer checks the same tests with
`RUSTFLAGS="-Zsanitizer=address --cfg libavif_rs_asan"` and a `--target`.

## Change source

The Rust sources are maintained by hand. They started as a C2Rust translation;
the translator and its helper tools are gone. The one exception are the x86-64
AOM kernels that `tools/x86_c2r` prints from the C intrinsics: change the
printer, not its output, because CI compares the two (ADR 0058).
Prefer ordinary, safe Rust when you touch a unit, and keep its results
identical to the C original (ADR 0059). `src/types.rs` holds the libavif types
and constants that modules share, and libaom and dav1d have `types.rs` files of
their own; do not redeclare them in a module. Each file names the C source that
it comes from.

## Sanitizers

The `--asan` checks of the codec crates below use LLVM 16 native compilers and
the selected nightly's standard ASan v8 runtime. Set `LIBAVIF_RS_LLVM_PREFIX` for
a regular LLVM installation. Extracted Homebrew toolchains must have their native
library paths relocated before use, as a normal Homebrew installation does.
[`docs/sanitizers.md`](docs/sanitizers.md) describes the other sanitizers.

## Standalone SharpYUV crate

The workspace uses the pinned toolchain in `rust-toolchain.toml`. Original C
references explicitly use `-ffp-contract=off`; Rust uses normal arithmetic and
unoptimized development builds. Preserve that contract when supplying custom
compiler flags. Original source hashes and generated license records must match
before building a reference.

```sh
cargo xtask provenance --codec avif
python3 tools/generate_licenses.py --check
python3 tools/build_sharpyuv.py
python3 tools/build_sharpyuv.py --debug
cargo build -p ferrisma-libavif-sharpyuv --locked --release
cargo build -p ferrisma-libavif-sharpyuv --locked
python3 tools/check_sharpyuv.py
python3 tools/check_sharpyuv.py --debug
python3 tools/check_sharpyuv_abi.py
python3 tools/check_sharpyuv_abi.py --debug
python3 tools/check_sharpyuv_alloc.py
python3 tools/check_sharpyuv_cpu.py
python3 tools/check_sharpyuv_linkage.py
python3 tools/diagnose_sharpyuv_numerics.py
```

The macOS-only
`python3 tools/check_sharpyuv_alloc.py --asan` instruments both implementations
and the allocation-failure driver with the matching Rust ASan runtime.

The original twelve WebP integration tests retain their assertions and fixtures:

```sh
export FUZZTEST_PRNG_SEED=OffQXb8u5_vZtH4-7wgVOLu_HNAhPIbLz7CFF13u3nk
python3 tools/build_sharpyuv_consumers.py c --fetch-deps
python3 tools/run_tests.py build/sharpyuv-webp-c
python3 tools/build_sharpyuv_consumers.py rust
python3 tools/run_tests.py build/sharpyuv-webp-rust
python3 tools/compare_results.py \
  --baseline build/sharpyuv-webp-c-results.xml \
  --port build/sharpyuv-webp-rust-results.xml
python3 tools/check_sharpyuv_linkage.py \
  --consumer build/sharpyuv-webp-rust \
  --executable build/sharpyuv-webp-rust/tests/fuzzer/enc_dec_fuzzer
```

Use `SHARPYUV_BUILD_ROOT` and `CARGO_TARGET_DIR` to keep another host's artifacts
separate. Do not share CMake caches between macOS and Linux. See ADR 0022 for
test-build compatibility overlays. The docstrings of `tools/check_sharpyuv.py` and
`tools/check_sharpyuv_alloc.py` and `crates/sharpyuv/README.md` describe the
executed scope and its exclusions.

## Standalone dav1d crate

The selected configuration, the test-only bridges, and the validation limits
are in `crates/dav1d/README.md`. Fetch the pinned external test inputs before
building its two C reference profiles:

```sh
python3 tools/import_dav1d.py --fetch
cargo xtask provenance --codec avif
python3 tools/generate_licenses.py --check
```

Install Meson 1.7.2 in an isolated environment if Meson is unavailable. The
original checkasm framework also needs NASM on GNU Linux x86-64; that assembler
builds test infrastructure only, and codec assembly stays disabled. The static
fault-fuzzer bridge needs GNU objcopy on Linux or LLVM objcopy under
`LIBAVIF_RS_LLVM_PREFIX` on macOS (the task-local LLVM 16 prefix by default).
AddressSanitizer mode uses Clang 16 and the selected Rust nightly's runtime on
macOS ARM64 and GNU Linux x86-64. The `AVIF: Portable dav1d` workflow offers a
`linux-fault-asan` tier for running the Linux check on its own.

```sh
python3 -m venv build/dav1d-tools
build/dav1d-tools/bin/python -m pip install meson==1.7.2
python3 tools/build_dav1d.py --debug
python3 tools/build_dav1d.py
python3 tools/check_dav1d_abi.py
python3 tools/build_dav1d_consumers.py
python3 tools/run_dav1d_tests.py build/dav1d-rust-release --jobs 2
python3 tools/build_dav1d_consumers.py --debug
python3 tools/run_dav1d_tests.py build/dav1d-rust-debug --jobs 2 --timeout-multiplier 4
python3 tools/check_dav1d_dsp.py
python3 tools/check_dav1d_dsp.py --debug
python3 tools/check_dav1d_linkage.py
python3 tools/check_dav1d_linkage.py --debug
python3 tools/check_dav1d_api.py
python3 tools/check_dav1d_api.py --debug
python3 tools/check_dav1d_api.py --asan
python3 tools/check_dav1d_faults.py
python3 tools/check_dav1d_faults.py --debug
python3 tools/check_dav1d_faults.py --asan
```

Run the original C suites separately:

```sh
build/dav1d-tools/bin/meson test -C build/dav1d-reference-debug --no-rebuild --num-processes 2
build/dav1d-tools/bin/meson test -C build/dav1d-reference-release --no-rebuild --num-processes 2
```

The owned dav1d units live in one portable Rust tree (`crates/dav1d/src/`)
shared across Debug and Release profiles (ADR 0059, issue #627). They take
their C-ABI types from `types.rs`, `b8/types.rs`, and `b16/types.rs`. The candidate
consumers keep the exact original Meson test definitions with only the
executable location replaced.

## Standalone AOM crate

`crates/aom` contains the owned Rust port of portable libaom 3.15.2
(166 C units, built without VMAF tuning, ADR 0057). [ADR 0063](docs/adr/0063-translate-libaom-once-into-one-owned-source.md)
records how its one source tree was made.
The docstrings of `tools/build_aom.py` and `tools/build_aom_consumers.py`
describe the reference boundary, original test inventories, and consumer
bridge. ADR 0048 sets the acceptance policy. Build and verify the reference
with the following commands.

```sh
python3 tools/import_aom.py --fetch
cargo xtask provenance --codec avif
python3 tools/generate_licenses.py --check
python3 tools/build_aom.py --debug
python3 tools/build_aom.py
python3 tools/fetch_aom_test_data.py
cargo xtask codecs --codec avif --stage static
python3 tools/build_aom_consumers.py --debug
python3 tools/build_aom_consumers.py
python3 tools/check_aom_linkage.py --debug
python3 tools/check_aom_linkage.py
python3 tools/check_aom_inlines.py --debug
python3 tools/check_aom_inlines.py
python3 tools/check_aom_macros.py --debug
python3 tools/check_aom_macros.py
python3 tools/check_aom_oracles.py --debug
python3 tools/check_aom_oracles.py
python3 tools/check_aom_oracles.py --debug --suite softmax
python3 tools/check_aom_oracles.py --suite softmax
python3 tools/check_aom_oracles.py --debug --suite intrabc
python3 tools/check_aom_oracles.py --suite intrabc
python3 tools/check_aom_oracles.py --debug --suite kmeans
python3 tools/check_aom_oracles.py --suite kmeans
python3 tools/check_aom_oracles.py --debug --suite nn-predict
python3 tools/check_aom_oracles.py --suite nn-predict
python3 tools/check_aom_abi.py
python3 tools/check_aom_abi.py --release
python3 tools/check_aom_cli.py --debug
python3 tools/check_aom_cli.py
python3 tools/check_aom_roundtrip.py --debug
python3 tools/check_aom_roundtrip.py
python3 tools/check_aom_faults.py --debug
python3 tools/check_aom_faults.py
python3 tools/check_aom_faults.py --debug --thread-failures
python3 tools/check_aom_faults.py --thread-failures
python3 tools/check_aom_roundtrip.py --asan
python3 tools/check_aom_faults.py --asan
python3 tools/check_aom_faults.py --asan --thread-failures
python3 tools/check_aom_focused_debug.py
python3 tools/run_aom_tests.py
python3 tools/run_aom_tests.py --rust
```

Native build evidence goes to `build/aom-native-{debug,release}`. Cache the test
corpus in `build/deps/aom-test-data` and set `LIBAOM_TEST_DATA_PATH` to that
absolute directory when running original tests. Downloaded fixtures and
disposable builds are not source modifications. The SIMD layers (ADR 0056 on
Arm, ADR 0058 on x86-64) and the golden outputs (ADR 0059) have their own
checks; the last two run in the pull-request tier:

```sh
cargo test --release -p ferrisma-libaom --test simd
python3 tools/check_aom_simd_identity.py
python3 tools/check_aom_golden.py
```

Work in a dedicated linked worktree and keep the primary checkout clean on the
remote default branch; tracked changes and commits belong to the task worktree.
Limit local execution to two CPU-intensive processes at a time across all
commands. The shard runner defaults to one worker so a C and a Rust run can share
that budget, and further verification or build work waits for a slot. Keep the
original encoder and decoder thread parameters: one multithreaded codec test can
use several cores inside a single process. The scheduling limit is separate from
the test cases, assertions, numerical references, and preprocessing profiles.
`tools/run_aom_paired_shard.py` runs one unchanged GoogleTest shard with the C
binary and then with the Rust consumer; pass `--reference-build` to the consumer
builder, the symbol audit, and the runner so that a task worktree reuses native
reference sources, objects, and executables. Download the fixtures once and
select them with the runner's `--fixtures` option.

## Continuous integration

The shared [PR workflow](../../.github/workflows/ci.yml) selects affected
components and runs the bounded Rust, provenance, license, SharpYUV cross-port,
and C-confirmed AOM golden checks, and the oracle of libavif. The
[nightly AVIF run](../../.github/workflows/nightly-avif.yml) runs the oracle with
more and new cases on Linux and macOS, also under AddressSanitizer, and the codec
crates against their originals. The central nightly and manual deep runs retain
broader reference coverage; some exhaustive AOM original-consumer and recovery
workflows remain manual. See
[Ferrisma ADR-0027](../../docs/adr/0027-tiered-validation-and-rust-test-orchestration.md).
A workflow status alone does not establish complete target or release acceptance:
review the reports for the exact revision and configuration.

## Hosted macOS checks during development

PR codec checks use supported Linux runners. Record applicable native macOS
results for changes that affect macOS, and obtain the relevant hosted or local
native evidence for release or platform acceptance. Historical runs do not
validate a later revision.
