# Running upstream `libavif` MP4Box golden tests against `libavif-rs`

This guide describes how `codecs/libavif-rs/tools/run_mp4box_golden.py` builds upstream `libavif`'s CLI apps (`avifenc`, `avifdec`) with `-DAVIF_ENABLE_GOLDEN_TESTS=ON` against the translated Rust `ferrisma-libavif` static archive (`libavif.a`) and executes upstream's optional MP4Box box-dump golden tests without modifying any vendored upstream files ([issue #156](https://github.com/sebastian-software/ferrisma/issues/156)).

## How it works

1. **Pinned GPAC 2.4.0 `MP4Box` and non-destructive staging**
   - `upstream/libavif/ext/mp4box.sh` pins GPAC to commit `5d70253` (`v2.4.0`, full SHA `5d70253ac94e5840be7b86054131dd753af63cc7`) and builds a self-contained static binary via `./configure --static-bin && make -j`. Upstream `tests/CMakeLists.txt` intentionally requires this locally built version because `MP4Box -dxml` output varies across GPAC versions.
   - `upstream/libavif/tests/CMakeLists.txt` checks for `${AVIF_SOURCE_DIR}/ext/gpac/bin/gcc/MP4Box` during CMake configuration. To keep `upstream/libavif/` completely untouched (preserving `cargo xtask provenance --codec avif`), `tools/run_mp4box_golden.py`:
     - clones and builds pinned GPAC `v2.4.0` under `codecs/libavif-rs/build/deps/gpac/` (and pinned `libargparse` under `codecs/libavif-rs/build/deps/libargparse/`),
     - creates a disposable symlinked source view at `<build-dir>/libavif-source` whose `ext/gpac/bin/gcc/MP4Box` points to the resolved `MP4Box` binary,
     - passes `-S <build-dir>/libavif-source` to CMake so upstream's own `AVIF_ENABLE_GOLDEN_TESTS` logic registers the CTest targets unmodified.
2. **Rust C-ABI linkage without C fallback**
   - `tools/run_mp4box_golden.py` builds `ferrisma-libavif` (`libavif.a`) and configures upstream `libavif` with:
     - `-DAVIF_BUILD_APPS=ON -DAVIF_BUILD_TESTS=ON -DAVIF_GTEST=OFF -DAVIF_ENABLE_GOLDEN_TESTS=ON -DBUILD_SHARED_LIBS=OFF`
     - `-DAVIF_LIBXML2=SYSTEM -DAVIF_ZLIBPNG=SYSTEM -DAVIF_JPEG=SYSTEM` (enabling `AVIF_ENABLE_JPEG_GAIN_MAP_CONVERSION`, which unlocks `test_cmd_enc_gainmap_boxes_golden`)
     - `-DLIBAVIF_RS_AOM_IN_RUST=ON -DLIBAVIF_RS_ARCHIVE=<path/to/libavif.a>`
     - `-DCMAKE_PROJECT_libavif_INCLUDE=<codecs/libavif-rs>/tools/local-dependencies.cmake`
   - `tools/rust-library.cmake` replaces every `avif_obj` source file with the empty `rust_archive_anchor.c`, removes native `dav1d` and `sharpyuv` from link requirements, links the Rust static archive into `avif`, and emits linker maps (`avifenc.map`, `avifdec.map`).
   - Before executing any CTest golden target, `tools/run_mp4box_golden.py` verifies:
     - `compile_commands.json` compiles only `rust_archive_anchor.c` into `avif_obj` and compiles zero C sources from `upstream/libavif/src/` or `third_party/libyuv/`.
     - `libavif.a` contains Rust codegen units (`*.rcgu.o`) for all six workspace crates (`avif`, `aom`, `dav1d`, `dav1d_kernels`, `sharpyuv`, `libsharpyuv_core`) and zero C codec `.c.o` objects.
     - Both `avifenc` and `avifdec` linker maps prove all loaded `avif*` library symbols (excluding upstream app helpers in `libavif_apps.a` and `avifenc.c`/`avifdec.c`) plus `aom_*`, `dav1d_*`, and `SharpYuv*` symbols come exclusively from the Rust archive, with all six workspace crates represented and zero native codec archives (`libaom.a`, `libdav1d.a`, `libsharpyuv.a`).
     - The dynamic dependency graph (`otool` on macOS, `ldd`/`readelf` on Linux) contains zero `libavif`, `libaom`, `libdav1d`, or `libsharpyuv` shared libraries.
   - Each CTest target runs with an isolated `TMPDIR` and `HOME` under `<build-dir>/test-tmp/` so `golden_test_common.sh` never collides across suites and `MP4Box` never writes to `~/.gpac`.
   - `cargo xtask provenance --codec avif` runs before and after to confirm all upstream snapshots remain byte-identical.

## Upstream golden test inventory

Inside `if(AVIF_ENABLE_GOLDEN_TESTS AND AVIF_CODEC_AOM_ENCODE)` in `upstream/libavif/tests/CMakeLists.txt`, upstream registers two MP4Box golden CTest targets covering all 13 golden XML files under `upstream/libavif/tests/data/goldens/`:

| CTest target | Gate | Golden XML files (13 total) |
| --- | --- | --- |
| `test_cmd_enc_boxes_golden` | `AVIF_ENABLE_GOLDEN_TESTS` + `AVIF_CODEC_AOM_ENCODE` | `kodim03_yuv420_8bpc.y4m.avif.xml`, `circle-trns-after-plte.png.avif.xml`, `paris_icc_exif_xmp.png.avif.xml`, `dog_exif_extended_xmp_icc.jpg.avif.xml`, `kodim03_23_animation.avif.xml`, `kodim03_23_animation_keyframes.avif.xml` |
| `test_cmd_enc_gainmap_boxes_golden` | Above + `AVIF_ENABLE_JPEG_GAIN_MAP_CONVERSION` (`libxml2` + `libjpeg`) | `paris_exif_xmp_gainmap_bigendian.jpg.avif.xml`, `paris_exif_xmp_icc_gainmap_bigendian.jpg.avif.xml`, `paris_exif_xmp_gainmap_littleendian.jpg.avif.xml`, `apple_gainmap_old.jpg.avif.xml`, `apple_gainmap_new.jpg.avif.xml`, `paris_exif_xmp_gainmap_bigendian_grid.avif.xml`, `paris_exif_xmp_gainmap_bigendian_ignore.jpg.avif.xml` |

Note: Upstream's `if(AVIF_ENABLE_JPEG_GAIN_MAP_CONVERSION)` block inside `AVIF_ENABLE_GOLDEN_TESTS` also registers the companion CLI test `test_cmd_gainmap`, which checks `avifenc` stdout and encoded sizes without invoking `MP4Box` (and uses GNU `stat --printf="%s"`). `tools/run_mp4box_golden.py` verifies `test_cmd_gainmap` is registered in CTest and focuses execution on the two MP4Box box-dump golden suites.

Golden files are **never** refreshed to make tests pass (ADR-0041). Any XML diff indicates a real box-layout or metadata discrepancy between `libavif-rs` and upstream `libavif` (or an unpinned `MP4Box` version) and fails the run with preserved `.xml` / `.xml.diff` artifacts.

## Local usage

Run from the repository root or `codecs/libavif-rs/`. Prerequisites:
- Supported native host: macOS ARM64 (`aarch64-apple-darwin`) or GNU Linux x86-64 (`x86_64-unknown-linux-gnu`)
- CMake >= 3.22, Ninja, C/C++ compiler, `make`, `pkg-config`
- `zlib`, `libpng`, `libjpeg-turbo` (or `libjpeg`), `libxml2`

### First run (fetches and builds pinned GPAC 2.4.0 `MP4Box` and `libargparse`)

```sh
python3 codecs/libavif-rs/tools/run_mp4box_golden.py --fetch-deps --jobs 4
```

### Offline rerun (reuses `build/deps/gpac/bin/gcc/MP4Box` and `build/deps/libargparse`)

```sh
python3 codecs/libavif-rs/tools/run_mp4box_golden.py --jobs 4
```

### Useful options

- `--dry-run`: print planned commands and paths as JSON without executing.
- `--archive target/release/libavif.a`: reuse an already-built Rust `libavif.a` archive.
- `--mp4box /path/to/MP4Box`: point to an explicit `MP4Box` binary.
- `--allow-system-mp4box`: allow falling back to `MP4Box` on `PATH` (or `/opt/homebrew/bin/MP4Box`) if pinned GPAC 2.4.0 is absent.
- `--tests test_cmd_enc_boxes_golden`: run a subset of the golden CTest suites.
- `--exclude test_cmd_enc_gainmap_boxes_golden`: explicitly skip a suite (recorded in `mp4box-golden-summary.json`).
- `--build-only` / `--run-only`: split build + linkage verification from CTest execution.
- `--profile debug`: test unoptimized Rust + Debug CMake build.
- `--mini`, `--extended-pixi`, `--libyuv`: enable matching Cargo and CMake features.

Results, MP4Box provenance, and linkage audits are written to `<build-dir>/mp4box-golden-summary.json`, with per-suite logs under `<build-dir>/logs/`.

## Verified local run (macOS ARM64)

Verified on macOS ARM64 (`aarch64-apple-darwin`, CMake 4.5.1, Ninja 1.13.2, AppleClang 21.0.0, `ferrisma-libavif` release archive, pinned GPAC `2.4-rev0-g5d70253-HEAD`):

- **CTest suites**: **2 / 2** passed (`test_cmd_enc_boxes_golden`: 6/6 goldens in ~1.0s; `test_cmd_enc_gainmap_boxes_golden`: 7/7 goldens in ~0.8s).
- **Golden XML diffs**: **13 / 13** matched upstream goldens with **0** diffs and **0** missing files.
- **Linkage audit (`avifenc` and `avifdec`)**:
  - Rust symbols loaded per binary: `526` `avif`, `6837` `aom`, `1014` `dav1d`, `1473` `dav1d_kernels`, `29` `sharpyuv`, `34` `libsharpyuv_core`.
  - `0` core C `libavif` units compiled (`avif_obj` compiles only `rust_archive_anchor.c`).
  - `0` forbidden native codec archives or dynamic libraries.
- **Upstream integrity**: `cargo xtask provenance --codec avif` verified all 4 upstream snapshots byte-identical before and after the run.

## CI workflow

`.github/workflows/avif-mp4box-golden.yml` runs the Linux x86-64 MP4Box golden suite on `ubuntu-24.04`:
- **Deep tier (`deep.yml` → `nightly.yml` → `nightly-family.yml`, weekly Sunday `17 7 * * 0` UTC and pre-release)**: runs with the `release` profile, covered by D5 failure issue reporting and the release validation gate.
- **Manual `workflow_dispatch`**: selectable `profile` (`release` or `debug`).
- **Path-scoped `pull_request`**: runs when AVIF port sources (`src/**`, `crates/{aom,dav1d,dav1d-kernels,sharpyuv}/**`, `crates/libsharpyuv-core/**`), `run_mp4box_golden.py`, `mp4box_golden_test.py`, `mp4box-golden.md`, CMake Rust overlay files, or the workflow itself change.
- **Live execution**: builds pinned GPAC 2.4.0 (`5d70253`) `MP4Box` and runs both upstream CTest golden suites against the freshly built Rust `ferrisma-libavif` archive.
- **Artifacts**: uploads `mp4box-golden-summary.json`, CTest logs, `CMakeCache.txt`, `compile_commands.json`, and `avifenc.map` / `avifdec.map` for 30 days.
