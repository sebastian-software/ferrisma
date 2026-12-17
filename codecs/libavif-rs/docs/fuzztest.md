# Running upstream `libavif` FuzzTest against `libavif-rs`

This guide describes how `codecs/libavif-rs/tools/run_fuzztest.py` builds and runs upstream `libavif`'s Google FuzzTest suite against the translated Rust `ferrisma-libavif` static archive (`libavif.a`), without modifying any vendored upstream source files ([issue #155](https://github.com/sebastian-software/ferrisma/issues/155)).

## How it works

1. **Pinned upstream FuzzTest source**
   - `upstream/libavif/cmake/Modules/LocalFuzztest.cmake` pins `AVIF_FUZZTEST_TAG` to `2026-06-29` (commit `704efb341c23011cab2a750efcdd16ad04882c80`).
   - `tools/run_fuzztest.py` clones Google FuzzTest into `codecs/libavif-rs/build/deps/libavif-fuzztest` (separate from `build/deps/fuzztest` used by `tools/build_sharpyuv_consumers.py`, and never inside `upstream/libavif/ext/`), exports a disposable copy into `<build-dir>/fuzztest-source`, and applies the exact four upstream patches from `LocalFuzztest.cmake`:
     - Remove `-fsanitize=address` and `-DADDRESS_SANITIZER` from `cmake/FuzzTestFlagSetup.cmake`
     - Replace `if (IsEnginePlaceholderInput(data))` with `if (data.size() == 0)` in `fuzztest/internal/compatibility_mode.cc`
     - Replace `set(GTEST_HAS_ABSL ON)` with `set(GTEST_HAS_ABSL OFF)` in `cmake/BuildDependencies.cmake`
2. **Rust C-ABI linkage without C fallback**
   - `tools/run_fuzztest.py` builds `ferrisma-libavif` (`libavif.a`, containing Rust `avif`, `aom`, `dav1d`, and `sharpyuv` codegen units) and configures upstream `libavif` with:
     - `-DAVIF_FUZZTEST=LOCAL -DAVIF_BUILD_TESTS=ON -DAVIF_BUILD_APPS=OFF -DAVIF_GTEST=OFF -DBUILD_SHARED_LIBS=OFF`
     - `-DLIBAVIF_RS_AOM_IN_RUST=ON -DLIBAVIF_RS_ARCHIVE=<path/to/libavif.a>`
     - `-DCMAKE_PROJECT_libavif_INCLUDE=<codecs/libavif-rs>/tools/local-dependencies.cmake`
   - `tools/rust-library.cmake` replaces every `avif_obj` source file with the empty `rust_archive_anchor.c`, removes native `dav1d` and `sharpyuv` from link requirements, links the Rust static archive into `avif`, and emits linker maps (`*.map`) for every executable.
   - Before executing any FuzzTest binary, `tools/run_fuzztest.py` verifies:
     - `compile_commands.json` compiles only `rust_archive_anchor.c` into `avif_obj` and compiles zero C sources from `upstream/libavif/src/` or `upstream/libavif/third_party/libyuv/`.
     - `libavif.a` contains Rust codegen units (`*.rcgu.o`) for `avif`, `aom`, `dav1d`, and `sharpyuv`, and no C codec `.c.o` objects.
     - Every built `avif_fuzztest_*` executable's linker map proves all loaded `avif*` library symbols (excluding upstream test-harness helpers and `avif_apps`) plus `aom_*`, `dav1d_*`, and `SharpYuv*` symbols come exclusively from the Rust archive, with zero native codec archives (`libaom.a`, `libdav1d.a`, `libsharpyuv.a`).
     - The dynamic dependency graph (`otool` on macOS, `ldd`/`readelf` on Linux) contains zero `libavif`, `libaom`, `libdav1d`, or `libsharpyuv` shared libraries.
   - `cargo xtask provenance --codec avif` runs before and after to confirm upstream snapshots remain byte-identical.

## Target inventory

Upstream `upstream/libavif/tests/CMakeLists.txt` defines 9 FuzzTest binaries containing 11 `FUZZ_TEST` entry points:

| Target binary | `FUZZ_TEST` entry points | Seed corpus (`TEST_DATA_DIRS`) | Notes |
| --- | --- | --- | --- |
| `avif_fuzztest_dec` | `ParseAvifTest.Parse`, `DecodeAvifTest.Decode` | Required (`.avif`) | Parses and decodes arbitrary byte streams with upstream AVIF seeds |
| `avif_fuzztest_dec_incr` | `DecodeAvifFuzzTest.DecodeIncr` | Required (`.avif`) | Compares non-incremental and incremental decoding |
| `avif_fuzztest_enc_dec` | `EncodeDecodeAvifFuzzTest.EncodeDecodeValid` | No | Round-trips generated images (including gain maps) |
| `avif_fuzztest_enc_dec_anim` | `EncodeDecodeAvifFuzzTest.EncodeDecodeAnimation` | No | Round-trips generated multi-frame animations |
| `avif_fuzztest_enc_dec_layered` | `LayeredEncodeDecodeAvifFuzzTest.EncodeDecodeDimensionChange`, `LayeredEncodeDecodeAvifFuzzTest.EncodeDecodeDimensionChangeExternal` | No | Returns early when `AVIF_LIBYUV=OFF` (`avifLibYUVVersion() == 0`); pass `--libyuv` when optional external `libyuv` is prepared |
| `avif_fuzztest_enc_dec_incr` | `EncodeDecodeAvifFuzzTest.EncodeDecodeGridValid` | No | Encodes grid images and compares incremental vs non-incremental decoding |
| `avif_fuzztest_properties` | `PropertiesAvifFuzzTest.EncodeDecode` | No | Round-trips custom opaque and UUID item properties |
| `avif_fuzztest_read_image` | `ReadImageFuzzTest.ReadImageFile` | Required (`.jpg`, `.png`, `.y4m`) | Exercises `avifReadImage` across JPEG/PNG/Y4M inputs and downsampling modes (including SharpYUV) |
| `avif_fuzztest_yuvrgb` | `YuvRgbFuzzTest.Convert` | No | Exercises `avifImageYUVToRGB` and `avifImageRGBToYUV` across formats, depths, and resampling modes |

## Local usage

Run from the repository root or `codecs/libavif-rs/`. Prerequisites:
- Supported native host: macOS ARM64 (`aarch64-apple-darwin`) or GNU Linux x86-64 (`x86_64-unknown-linux-gnu`)
- CMake >= 3.25, Ninja, Clang (`clang`/`clang++` on Linux; system AppleClang or Homebrew LLVM 16 on macOS)
- `libpng`, `libjpeg-turbo` (or `libjpeg`), `libxml2`, `pkg-config`

### Unit-test / smoke mode (default)

Runs FuzzTest in unit-test mode (`FUZZTEST_FUZZING_MODE=OFF`) with a deterministic PRNG seed (`FUZZTEST_PRNG_SEED`), isolated per-target `TMPDIR`, and upstream corpus seeds (`TEST_DATA_DIRS=upstream/libavif/tests/data/`):

```sh
python3 codecs/libavif-rs/tools/run_fuzztest.py --fetch-deps --mode unit --jobs 4
```

Reuse already-fetched FetchContent sub-dependencies offline on subsequent runs:

```sh
python3 codecs/libavif-rs/tools/run_fuzztest.py \
  --mode unit \
  --jobs 4 \
  --deps-dir codecs/libavif-rs/build/fuzztest-macos-release-unit/cmake-build/_deps
```

### Coverage-guided fuzzing mode

Builds with `-DFUZZTEST_FUZZING_MODE=ON` (`-fsanitize-coverage=inline-8bit-counters -fsanitize-coverage=trace-cmp`) and runs each discovered `FUZZ_TEST` entry point for `--fuzz-for`:

```sh
python3 codecs/libavif-rs/tools/run_fuzztest.py \
  --fetch-deps \
  --mode fuzz \
  --fuzz-for 10s \
  --jobs 4
```

### Useful options

- `--dry-run`: print planned commands and paths as JSON without executing.
- `--build-only` / `--run-only`: split build + linkage verification from test execution.
- `--targets avif_fuzztest_dec,avif_fuzztest_yuvrgb`: run a subset of targets.
- `--exclude avif_fuzztest_enc_dec_layered`: explicitly skip targets (recorded in `fuzztest-summary.json`).
- `--profile debug`: test unoptimized Rust + Debug CMake build.
- `--seed ""`: use a fresh random `FUZZTEST_PRNG_SEED` instead of the default deterministic seed.
- `--llvm-prefix /opt/homebrew/opt/llvm@16`: select a specific LLVM/Clang installation.
- `--mini`, `--extended-pixi`, `--libyuv`: enable matching Cargo and CMake features.

Results and linkage audits are written to `<build-dir>/fuzztest-summary.json`, with per-target logs under `<build-dir>/logs/`.

## Verified local run (macOS ARM64)

Verified on macOS ARM64 (`aarch64-apple-darwin`, CMake 4.5.1, Ninja 1.13.2, AppleClang 21, `ferrisma-libavif` release archive) with deterministic seed `OffQXb8u5_vZtH4-7wgVOLu_HNAhPIbLz7CFF13u3nk`:

- **Unit-test mode (`--mode unit --profile release`)**:
  - **9 / 9** upstream targets built, linkage-verified, and passed (**11 / 11** `FUZZ_TEST` entry points, **0** failed, **0** skipped).
  - Linkage audit per binary: `526` Rust `avif` symbols, `6837` Rust `aom` symbols, `1014` Rust `dav1d` symbols, `29` Rust `sharpyuv` symbols; `0` C `libavif` units compiled; `0` forbidden native codec archives or dynamic libraries.
  - Per-target runtime: ~1.0s to 3.0s each (~5s wall-clock with `--jobs 4`; ~68s including full cold CMake build of FuzzTest + Abseil + RE2 + GoogleTest + ANTLR4).
- **Fuzzing mode (`--mode fuzz --fuzz-for 2s --profile release`)**:
  - **9 / 9** upstream targets built with `-DFUZZTEST_FUZZING_MODE=ON`, linkage-verified, and passed across all **11 / 11** `FUZZ_TEST` entry points (**0** failed, **0** skipped).
  - Per-target runtime: ~2.1s to 6.4s each (2s budget per `FUZZ_TEST` entry point).

## CI workflow

`.github/workflows/avif-fuzztest.yml` runs the Linux x86-64 FuzzTest suite (`ubuntu-24.04` with `clang`/`clang++`):
- **Deep tier (`deep.yml` → `nightly.yml` → `nightly-family.yml`, weekly Sunday `17 7 * * 0` UTC and pre-release)**: runs in unit-test mode with the `release` profile, covered by D5 failure issue reporting and the release validation gate.
- **Manual `workflow_dispatch`**: selectable `mode` (`unit` or `fuzz`), `profile` (`release` or `debug`), `fuzz_for`, and `seed`.
- **Path-scoped `pull_request`**: runs when AVIF port sources (`src/**`, `crates/{aom,dav1d,dav1d-kernels,sharpyuv}/**`, `crates/libsharpyuv-core/**`), `run_fuzztest.py`, `fuzztest_test.py`, CMake Rust overlay files, docs, or the workflow itself change.
- **Artifacts**: uploads `fuzztest-summary.json`, per-target logs, `CMakeCache.txt`, `compile_commands.json`, and linker `.map` files for 30 days.
