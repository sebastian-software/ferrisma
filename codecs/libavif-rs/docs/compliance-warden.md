# Running upstream `libavif` ComplianceWarden against `libavif-rs`

This guide describes how `codecs/libavif-rs/tools/run_compliance_warden.py` enables upstream `libavif`'s ComplianceWarden C++ bitstream-compliance bridge (`upstream/libavif/src/compliance.cc`, validating AVIF, MIAF, HEIF, ISOBMFF, and AV1-HDR10+ conformance) against the translated Rust `ferrisma-libavif` static archive (`libavif.a`), without modifying any vendored upstream source files ([issue #154](https://github.com/sebastian-software/ferrisma/issues/154)).

## How it works

1. **Pinned upstream ComplianceWarden source**
   - `upstream/libavif/ext/compliance_warden.sh` pins `https://github.com/gpac/ComplianceWarden.git` to commit `e26973641f747cf3282004dcfb0747881207e748` (`v33-HEAD-rev5-ge269736`) and appends five `globalSpec*` registration exports (`globalSpecAvif`, `globalSpecAv1Hdr10plus`, `globalSpecHeif`, `globalSpecIsobmff`, `globalSpecMiaf`).
   - `tools/run_compliance_warden.py` clones ComplianceWarden into `codecs/libavif-rs/build/deps/compliance-warden` (plus pinned `googletest` and `libargparse` into `build/deps/`), exports a disposable copy into `<build-dir>/compliance-warden-source`, generates `src/cw_version.cpp`, and applies the exact five upstream `globalSpec*` exports. `upstream/` is never modified and is verified byte-identical before and after every run via `cargo xtask provenance --codec avif`.
2. **Rust C-ABI linkage with `src/compliance.cc` as the sole C++ bridge**
   - `tools/run_compliance_warden.py` builds `ferrisma-libavif` (`libavif.a`, containing Rust `avif`, `aom`, `dav1d`, and `sharpyuv` codegen units) and configures upstream `libavif` with:
     - `-DAVIF_BUILD_TESTS=ON -DAVIF_BUILD_APPS=ON -DAVIF_GTEST=LOCAL -DBUILD_SHARED_LIBS=OFF -DAVIF_ENABLE_COMPLIANCE_WARDEN=OFF`
     - `-DLIBAVIF_RS_AOM_IN_RUST=ON -DLIBAVIF_RS_ARCHIVE=<path/to/libavif.a>`
     - `-DCMAKE_PROJECT_libavif_INCLUDE=<codecs/libavif-rs>/tools/compliance-warden.cmake`
   - `tools/compliance-warden.cmake` first includes `tools/local-dependencies.cmake` (and `tools/rust-library.cmake`), replacing every core C `libavif` source in `avif_obj` with the empty `rust_archive_anchor.c` and linking Rust `libavif.a` into `avif`. Its deferred hook then:
     - Attaches `upstream/libavif/src/compliance.cc` (defining `extern "C" avifResult avifIsCompliant(const uint8_t * data, size_t size)`) directly to `avif_obj` with `-DAVIF_ENABLE_COMPLIANCE_WARDEN`.
     - Compiles the 23 ComplianceWarden library `.cpp` translation units from `<build-dir>/compliance-warden-source` (matching `upstream/libavif/CMakeLists.txt` minus `src/app/cw.cpp`, whose standalone CLI `main()` is replaced by `src/compliance.cc`) into static library `compliance_warden` and links it into `avif`.
     - Builds two ComplianceWarden verifier executables (`avif_compliance_warden_test` and `avif_compliance_warden_check`) alongside upstream `avifenc`, `avifdec`, and upstream GoogleTest binaries, with linker `.map` generation on every binary.
3. **Strict compilation and linkage audits**
   - Before executing any binary, `tools/run_compliance_warden.py` verifies:
     - `compile_commands.json` compiles strictly `rust_archive_anchor.c` and `upstream/libavif/src/compliance.cc` into `avif_obj`, compiles all 23 ComplianceWarden `.cpp` units from `build/`, and compiles **0** core C sources from `upstream/libavif/src/`, `upstream/libavif/third_party/libyuv/`, or `upstream/libavif/ext/ComplianceWarden/`.
     - `libavif.a` contains Rust codegen units (`*.rcgu.o`) for `avif`, `aom`, `dav1d`, and `sharpyuv`, and zero C codec `.c.o` members.
     - Linker `.map` files prove every `avif*` library symbol (outside allowed test-harness helpers, `avif_apps`, and `avifIsCompliant`) plus every `aom_*`, `dav1d_*`, and `SharpYuv*` symbol comes exclusively from Rust `libavif.a`.
     - For `avif_compliance_warden_test` and `avif_compliance_warden_check`, `avifIsCompliant` is explicitly verified as loaded from `compliance.cc.o` together with `libcompliance_warden.a` symbols.
     - Dynamic dependency closures (`otool` on macOS, `ldd`/`readelf` on Linux) contain zero `libavif`, `libaom`, `libdav1d`, or `libsharpyuv` shared libraries.

## Validation coverage

### 1. GoogleTest compliance suite (`avif_compliance_warden_test`)

Encodes real AVIF bitstreams via Rust `ferrisma-libavif`, verifies bitstream compliance through `src/compliance.cc`'s `avifIsCompliant()`, and decodes them back through Rust `avifDecoder` (`dav1d` and `aom`):

- **Still formats and bit depths**: 8-bit YUV444/YUV422/YUV420/YUV400, 8-bit/10-bit YUV420+Alpha, 12-bit YUV444, odd dimensions (`13x17`), and `1x1` minimum dimensions.
- **Premultiplied alpha and AOM decode**: premultiplied alpha encoded with Rust AOM and decoded with `AVIF_CODEC_CHOICE_AOM`.
- **Lossless and SharpYUV**: lossless identity-matrix YUV444 and `AVIF_CHROMA_DOWNSAMPLING_SHARP_YUV` RGBA-to-YUV420+Alpha conversion.
- **Color signaling, CLLI, ICC, and transforms**: HDR BT.2020 PQ (`nclx`) + `clli` + `clap`/`irot`/`imir` transforms, plus real `sRGB2014.icc` profile embedding.
- **Upstream fixture round-trips**: real PNG, JPEG, and Y4M inputs from `upstream/libavif/tests/data/` (`abc.png`, `paris_icc_exif_xmp.png`, `kodim03_grayscale_cicp.png`, `weld_16bit.png`, `paris_exif_orientation_5.jpg`, `kodim03_yuv420_8bpc_384x256.y4m`).
- **Negative and corrupted stream rejection**: mutated `ftyp` major/compatible brands, mutated `av1C` `seq_profile`/`seq_level_idx_0`, missing `pixi` property, `ftyp`-only stream missing `meta`/`mdat` (returning `AVIF_RESULT_BMFF_PARSE_FAILED`), plus death-test verification of truncated streams and oversized box headers (`BitReader::sub(): overflow`, `exit(1)`).
- **Documented upstream ComplianceWarden v33 (`e269736`) diagnostics**:
  - `2x2` color+alpha grid: verifies Rust encode/decode and zero errors in `[avif]`, `[heif]`, and `[isobmff]`; documents v33's `miaf` Rule #5 false positive (`construction_method=-1` when `iloc` version 0 omits the field).
  - Exif + XMP metadata items: verifies Rust encode/decode and zero errors in `[avif]`, `[heif]`, and `[isobmff]`; documents v33's `miaf` Rule #26 false positive (counting `Exif`/`mime` `infe` items as displayable images requiring `pixi`).
  - Multi-frame animations and progressive layered AVIFs: verifies Rust encode/decode and zero errors across all four specs (`[avif] 0 error(s), 2 warning(s)`, `[miaf]`/`[heif]`/`[isobmff]` `No errors`), where v33 `checkComplianceStd()` returns non-zero on `still_picture` warnings.

### 2. CLI `avifenc` -> `avif_compliance_warden_check` -> `avifdec` pipeline

Exercises upstream `avifenc` and `avifdec` linked against Rust `libavif.a` across 9 positive encoding scenarios (sRGB PNG, ICC profile PNG, grayscale CICP PNG, 16-bit PNG to 10-bit AVIF, lossless PNG, `--sharpyuv` YUV420 PNG, EXIF-orientation JPEG, YUV420 Y4M, and HDR PQ `--cicp 9/16/9` Y4M) plus 2 negative CLI checks (corrupted `ftyp` brands and truncated AVIF rejection).

### 3. Upstream GoogleTest regression binaries

Builds, linkage-audits, and runs 7 upstream `libavif` GoogleTest suites (`avifbasictest`, `avifencodetest`, `avifgridapitest`, `avifcicptest`, `avifcllitest`, `aviflosslesstest`, `avifmetadatatest`) linked against the same ComplianceWarden-enabled `avif` library.

## Local usage

Run from the repository root or `codecs/libavif-rs/`. Prerequisites:
- Supported native host: macOS ARM64 (`aarch64-apple-darwin`) or GNU Linux x86-64 (`x86_64-unknown-linux-gnu`)
- CMake >= 3.22, Ninja, C/C++17 compiler (`clang`/`clang++` or `gcc`/`g++`)
- `libpng`, `libjpeg-turbo` (or `libjpeg`), `libxml2`, `pkg-config`

Run the full build, strict Rust linkage verification, GTest compliance suite, CLI pipeline, and upstream GTest regression binaries:

```sh
python3 codecs/libavif-rs/tools/run_compliance_warden.py --fetch-deps --jobs 4
```

Useful options:
- `--dry-run`: print planned commands and paths as JSON without executing.
- `--build-only` / `--run-only`: split build + linkage verification from test execution.
- `--no-upstream-gtest`: build and run only the 4 core binaries (`avif_compliance_warden_test`, `avif_compliance_warden_check`, `avifenc`, `avifdec`) and CLI suite.
- `--no-cli`: skip the CLI `avifenc` -> `avif_compliance_warden_check` -> `avifdec` suite.
- `--profile debug`: test unoptimized Rust + Debug CMake build.
- `--mini`, `--extended-pixi`, `--libyuv`: enable matching Cargo and CMake features.

Summary and linkage audits are written to `<build-dir>/compliance-warden-summary.json`, with per-target logs under `<build-dir>/logs/`.

## Verified local run (macOS ARM64)

Verified on macOS ARM64 (`aarch64-apple-darwin`, CMake 4.5.1, Ninja 1.13.2, AppleClang 21.0.0, `ferrisma-libavif` release archive, ComplianceWarden `v33-HEAD-rev5-ge269736` @ `e26973641f747cf3282004dcfb0747881207e748`):

- **11 / 11** binaries built and strictly linkage-verified (`0` core C `libavif` units compiled; `rust_archive_anchor.c` + `upstream/libavif/src/compliance.cc` in `avif_obj`; `23` ComplianceWarden `.cpp` units; `0` forbidden native codec archives or dynamic libraries):
  - `avif_compliance_warden_test`: `525` Rust `avif`, `6837` Rust `aom`, `1014` Rust `dav1d`, `29` Rust `sharpyuv` symbols; `avifIsCompliant` owned by `libavif_internal.a(compliance.cc.o)`; `160` ComplianceWarden symbols loaded.
  - `avif_compliance_warden_check`: `526` Rust `avif`, `6837` Rust `aom`, `1014` Rust `dav1d`, `29` Rust `sharpyuv` symbols; `avifIsCompliant` owned by `libavif_internal.a(compliance.cc.o)`; `172` ComplianceWarden symbols loaded.
- **19 / 19** test suites passed (**0** failed, ~21.5s warm run):
  - `avif_compliance_warden_test`: **8 / 8** GoogleTest cases passed (`0.54s`), covering positive MIAF/HEIF/AVIF/ISOBMFF validation, Rust decode round-trips, negative/corrupted stream detection, and pinned v33 diagnostics.
  - Upstream GoogleTest targets (`avifbasictest`, `avifencodetest`, `avifgridapitest`, `avifcicptest`, `avifcllitest`, `aviflosslesstest`, `avifmetadatatest`): **107 / 107** cases passed.
  - CLI `avifenc` -> `avif_compliance_warden_check` -> `avifdec` suite: **11 / 11** cases passed (9 positive encodings + 2 negative corrupted/truncated stream checks).

## CI workflow

`.github/workflows/avif-compliance-warden.yml` runs the Linux x86-64 ComplianceWarden validation suite (`ubuntu-24.04` with `g++`):
- **Deep tier (`deep.yml` → `nightly.yml` → `nightly-family.yml`, weekly Sunday `17 7 * * 0` UTC and pre-release)**: runs with the `release` profile and upstream GTest targets enabled, covered by D5 failure issue reporting and the release validation gate.
- **Manual `workflow_dispatch`**: selectable `profile` (`release` or `debug`) and `include_upstream_gtest` toggle.
- **Path-scoped `pull_request`**: runs when AVIF port sources (`src/**`, `crates/{aom,dav1d,dav1d-kernels,sharpyuv}/**`, `crates/libsharpyuv-core/**`), `run_compliance_warden.py`, `compliance-warden.cmake`, `compliance_warden_test.py`, CMake Rust overlay files, `src/compliance.cc`, `ext/compliance_warden.sh`, docs, or the workflow itself change.
- **Artifacts**: uploads `compliance-warden-summary.json`, per-target logs, `CMakeCache.txt`, `compile_commands.json`, and linker `.map` files for 30 days.
