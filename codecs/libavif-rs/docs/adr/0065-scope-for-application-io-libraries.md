# Scope for application I/O libraries (`libpng`, `libjpeg`, `libxml2`)

- **Status:** Accepted
- **Date:** 2026-12-09
- **Last reviewed:** 2026-12-09
- **Source:** application I/O library scope decision closing [#164](https://github.com/sebastian-software/ferrisma/issues/164)
- **Related:** [0002](0002-preserve-upstream-tests.md),
  [0007](0007-optional-codec-boundaries.md),
  [0010](0010-port-native-libraries-from-their-original-sources.md),
  [0014](0014-retain-upstream-license-terms-for-ported-crates.md),
  [0015](0015-target-rust-consumers-without-cpp-binary-compatibility.md),
  [0016](0016-preserve-test-cases-when-translating-coupled-tests.md),
  [0017](0017-standardize-license-records-and-generated-notices.md),
  [0019](0019-port-the-default-pipeline-starting-with-sharpyuv.md),
  [0064](0064-evaluate-simd-and-existing-rust-crates-per-library.md);
  [PORTING.md](../PORTING.md),
  [NATIVE-LICENSES.md](../NATIVE-LICENSES.md);
  libjpeg-turbo-rs [ADR 0001](../../../libjpeg-turbo-rs/docs/adr/0001-mechanical-port.md),
  [ADR 0003](../../../libjpeg-turbo-rs/docs/adr/0003-toolchain-and-unsafe-policy.md),
  [ADR 0006](../../../libjpeg-turbo-rs/docs/adr/0006-safe-decoding-api.md);
  engine [ADR-0025](../../../../docs/adr/0025-codec-selection-reference-conformance-and-image-scope.md),
  [ADR-0031](../../../../docs/adr/0031-workspace-libavif-input-experiment.md),
  [ADR-0037](../../../../docs/adr/0037-selectable-workspace-avif-encoder.md),
  [ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md),
  [ADR-0042](../../../../docs/adr/0042-no-silent-loss-refuse-or-report.md),
  [ADR-0044](../../../../docs/adr/0044-no-assembly-acceleration-through-rust-intrinsics.md),
  [supported matrix](../../../../docs/supported-matrix.md)

> **2026-12-26: the C and C++ programs of libavif no longer test the port.** `tools/build.py`, `differential.py`, `run_fuzztest.py`, and `check_abi.py` are removed with the C interface of libavif, see [ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md). The decision stays: the I/O libraries of the applications are not ported.

## Context

[ADR 0010](0010-port-native-libraries-from-their-original-sources.md) established
mechanical C-to-Rust ports for the core codec and pixel-conversion libraries of
the AVIF pipeline (`libavif`, `SharpYUV`, `dav1d`, and `libaom`), while leaving
transitive non-codec libraries as explicit scope questions.
[ADR 0019](0019-port-the-default-pipeline-starting-with-sharpyuv.md) likewise
deferred "JPEG-dependent features" to a dedicated scope decision, and
[ADR 0015](0015-target-rust-consumers-without-cpp-binary-compatibility.md) and
[PORTING.md](../PORTING.md) clarified that the ported crates target Rust
consumers while upstream C/C++ applications and test suites remain validation
consumers across the C ABI.

Issue [#164](https://github.com/sebastian-software/ferrisma/issues/164)
(extracted on 2026-11-10 from the dependency plan in the archived
`docs/NATIVE-PORTS.md`, lines 45–47) tracked the open scope question for the
three application I/O libraries used when building upstream `libavif` with
applications and tests:

1. **PNG (`libpng` + `zlib`)**
2. **JPEG (`libjpeg` + bundled `third_party/iccjpeg`)**
3. **XML / XMP (`libxml2`)**

Specifically, #164 asks whether each library should be mechanically ported into
`codecs/libavif-rs`, replaced by a Rust crate, or left native/host-only.
With the core AVIF codec stack and per-library SIMD/crate decisions finalized in
[ADR 0064](0064-evaluate-simd-and-existing-rust-crates-per-library.md), this ADR
audits the exact upstream target graph and Rust crate boundaries and records a
permanent scope decision closing #164.

## Exact codebase inventory and boundary analysis

### 1. Upstream `libavif 1.4.2` CMake target graph (`9b07a9d7a874b159bb4e14b80a6f08bb469d06f7`)

Upstream `codecs/libavif-rs/upstream/libavif/CMakeLists.txt` draws a hard link
boundary between the core AVIF library (`avif_obj` / `avif` / `avif_internal`)
and the application/test helper library (`avif_apps` / `avif_apps_internal`):

- **Core library (`avif_obj`, `avif`, `avif_internal`) — zero dependency on
  `libpng`, `zlib`, `libjpeg`, `iccjpeg`, or `libxml2`:**
  - `CMakeLists.txt:361–383` defines `AVIF_SRCS` (21 files: `src/alpha.c`
    through `src/write.c`), plus 5 scalar fallback files under
    `third_party/libyuv/source/*.c` when external `libyuv` is disabled
    (`CMakeLists.txt:442–447`), plus enabled codec adapters (`src/codec_dav1d.c`,
    `src/codec_aom.c`, and optional `codec_libgav1.c`, `codec_rav1e.c`,
    `codec_svt.c`, `codec_avm.c`).
  - `CMakeLists.txt:586–617` builds `avif` and `avif_internal` exclusively from
    `avif_obj`. None of `PNG::PNG`, `ZLIB::ZLIB`, `JPEG::JPEG`,
    `third_party/iccjpeg`, or `LibXml2::LibXml2` are linked to `avif_obj` or
    exported in `AVIF_PKG_CONFIG_EXTRA_REQUIRES_PRIVATE` /
    `AVIF_PKG_CONFIG_EXTRA_LIBS_PRIVATE`.
  - Direct scan of `upstream/libavif/src/` and `upstream/libavif/include/`
    confirms **zero** `#include` directives and **zero** symbol references to
    `libpng`, `zlib`, `libjpeg`, `iccjpeg`, or `libxml2`. The only textual
    matches are non-library references:
    - `include/avif/internal.h:81`: `#define AVIF_CONTENT_TYPE_XMP "application/rdf+xml"`
      (an ISOBMFF `infe` MIME-type constant; `src/read.c` and `src/write.c` pass
      XMP items through as opaque byte slices without parsing XML).
    - `src/read.c:968`: an ISO BMFF specification comment mentioning `XMLBox`.
    - `src/reformat_libyuv.c:289,387,795–818,1125,1151`: comments comparing byte
      order to PNG and referencing `libyuv`'s `kYuvJPEGConstants` /
      `kYvuJPEGConstants` full-range BT.601 conversion tables.
  - Upstream library examples (`CMakeLists.txt:619–630`) and the standalone C
    tests `aviftest` and `avifyuv` (`tests/CMakeLists.txt:28–44`) link only
    `avif`.
- **Application and test-helper static library (`avif_apps` /
  `avif_apps_internal`) — sole home of all three I/O libraries:**
  - `CMakeLists.txt:636–687` builds `avif_apps` (and `avif_apps_internal`) only
    when `AVIF_BUILD_APPS` is `ON` or `AVIF_BUILD_TESTS` is `ON` with
    `AVIF_GTEST` or `AVIF_FUZZTEST`.
  - `CMakeLists.txt:656–658` compiles 7 C files (5,177 total lines):
    `apps/shared/avifexif.c` (63), `apps/shared/avifjpeg.c` (1,853),
    `apps/shared/avifpng.c` (933), `apps/shared/avifutil.c` (942),
    `apps/shared/iccmaker.c` (480), `apps/shared/y4m.c` (658), and
    `third_party/iccjpeg/iccjpeg.c` (248).
  - `CMakeLists.txt:662,666–668` links `avif_apps` against
    `PUBLIC avif PRIVATE PNG::PNG ZLIB::ZLIB JPEG::JPEG` and, conditionally when
    `LibXml2::LibXml2` is found, `PRIVATE LibXml2::LibXml2` with
    `-DAVIF_ENABLE_JPEG_GAIN_MAP_CONVERSION`.
  - `avif_apps` / `avif_apps_internal` is consumed strictly by:
    1. Upstream CLI executables (`CMakeLists.txt:689–745`): `avifenc`
       (`apps/avifenc.c`), `avifdec` (`apps/avifdec.c`), and `avifgainmaputil`
       (`apps/avifgainmaputil/*.cc`, via `imageio.cc:291,297,530`).
    2. Upstream C++ test helper `aviftest_helpers` (`tests/CMakeLists.txt:46–50`,
       `tests/gtest/aviftest_helpers.cc:21–22,650,666`), which is linked into
       GoogleTest executables (`tests/CMakeLists.txt:57–68`), FuzzTest binaries
       (`tests/CMakeLists.txt:182–227`, notably `avif_fuzztest_read_image.cc:80`),
       and `are_images_equal` (`tests/CMakeLists.txt:252–260`) invoked by the
       shell CLI test suite (`tests/test_cmd*.sh`). Across `tests/gtest/`, 20
       `.cc` test files load or save PNG/JPEG/Y4M fixtures through
       `aviftest_helpers` or directly via `avifpng.h` / `avifjpeg.h` (including
       dedicated I/O tests `avifpng16bittest.cc`, `avifreadimagetest.cc`,
       `avifmetadatatest.cc`, and `avifjpeggainmaptest.cc`).

### 2. Per-library usage inventory in `upstream/libavif/`

| Library (upstream local pin) | CMake option & default | Direct `#include` sites in `upstream/libavif/` | Exact functional scope | Used in `src/` or `include/`? |
| --- | --- | --- | --- | --- |
| **`libpng`** (`v1.6.58`, `LocalZlibpng.cmake:2`, min `1.6.32`) | `AVIF_ZLIBPNG=SYSTEM` (`CMakeLists.txt:213,637–642`) | `apps/shared/avifpng.c:9` (`#include "png.h"`) | `avifPNGRead`, `avifPNGPeek`, `avifPNGWrite` (`apps/shared/avifpng.c:119–933`): 8/16-bit RGB/RGBA/gray read/write, palette/`tRNS` expansion, `cICP`, `iCCP`, `sRGB`, `gAMA`/`cHRM` (via pure-C `iccmaker.c`), `eXIf`, `iTXt` `"XML:com.adobe.xmp"`, and ImageMagick raw-profile text chunks. Dispatched by `apps/shared/avifutil.c:360,388`, `apps/avifdec.c:82`, `apps/avifgainmaputil/imageio.cc:297`, and `tests/gtest/{aviftest_helpers,avifpng16bittest,avifreadimagetest,avifmetadatatest}.cc`. | **No** (`0` sites) |
| **`zlib`** (`v1.3.2`, `LocalZlibpng.cmake:1`) | Bundled under `AVIF_ZLIBPNG` (`CMakeLists.txt:640,662`) | **None** (`0` `#include <zlib.h>` or direct `deflate`/`inflate`/`crc32` calls anywhere in `upstream/libavif/`) | Transitive link dependency of `libpng` only (`CMakeLists.txt:662`). | **No** (`0` sites) |
| **`libjpeg`** (`libjpeg-turbo 3.1.4.1`, `LocalJpeg.cmake:1`) + **`third_party/iccjpeg`** | `AVIF_JPEG=SYSTEM` (`CMakeLists.txt:218,643–647`) | `apps/shared/avifjpeg.c:18,20` (`#include "jpeglib.h"`, `#include "iccjpeg.h"`), `third_party/iccjpeg/iccjpeg.h:20` (`#include "jpeglib.h"`) | Both **decompression** (`avifJPEGRead`, `avifJPEGPeek`: `jpeg_create_decompress`, `jpeg_read_header`, `jpeg_read_raw_data` YUV copy, `jpeg_read_scanlines`, `jpeg_stdio_src`, `setup_read_icc_profile`/`read_icc_profile` at `avifjpeg.c:52–120,1256–1650`) and **compression** (`avifJPEGWrite`: `jpeg_create_compress`, `jpeg_stdio_dest`, `jpeg_write_marker`, `jpeg_write_scanlines`, `write_icc_profile` at `avifjpeg.c:1715–1853`), using `setjmp`/`longjmp` C error recovery (`avifjpeg.c:29–40,1284`). Dispatched by `apps/shared/avifutil.c:353,384`, `apps/avifdec.c:80`, `apps/avifgainmaputil/imageio.cc:291`, and `tests/gtest/{avifreadimagetest,avifmetadatatest,avifjpeggainmaptest}.cc`. | **No** (`0` sites) |
| **`libxml2`** (`v2.15.3`, `LocalLibXml2.cmake:1`) | `AVIF_LIBXML2=OFF` (`CMakeLists.txt:260–263,649–654,666–668`; defines `AVIF_ENABLE_JPEG_GAIN_MAP_CONVERSION`) | `apps/shared/avifjpeg.c:22–24` (`#include <libxml/parser.h>`) — **single file in the entire repository** | Exclusively inside `#if defined(AVIF_ENABLE_JPEG_GAIN_MAP_CONVERSION)` in `apps/shared/avifjpeg.c` (`:294–1240,1447–1449,1579–1592,1602–1640`) using 12 `xml*` DOM APIs (`xmlReadMemory`, `xmlDocGetRootElement`, `xmlStrcmp`, `xmlHasNsProp`, `xmlRemoveProp`, `xmlUnlinkNode`, `xmlFreeNode`, `xmlDocCopyNode`, `xmlAddChild`, `xmlDocDumpFormatMemory`, `xmlFreeDoc`, `xmlFree`) for exactly two JPEG-app features: (1) parsing ISO/Adobe (`http://ns.adobe.com/hdr-gain-map/1.0/`) and Apple (`http://ns.apple.com/HDRGainMap/1.0/`) gain-map XMP metadata from JPEG MPF APP2 images (`avifJPEGHasGainMapXMPNode`, `avifJPEGParseGainMapXMP`, `avifJPEGExtractGainMapImage`, `:560–1122`); and (2) merging JPEG Standard + Extended XMP segments by stripping `xmpNote:HasExtendedXMP` and re-serializing RDF (`avifJPEGMergeXMP`, `:1126–1238,1579–1592`). Downstream guards appear only in `apps/avifenc.c` (`:64,265,291,502,604,1212,1237,1340,1368,2012,2519–2530`), `apps/avifgainmaputil/convert_command.cc:43–130`, `tests/CMakeLists.txt:98–100,274–276,290–296,373–375` (`avifjpeggainmaptest`, `test_cmd_stdin`, `test_cmd_gainmap`, `test_cmd_enc_gainmap_boxes_golden`), and `tests/test_cmd_avifgainmaputil.sh:123–127`. | **No** (`0` sites) |

The remaining helpers in `apps/shared/` (`avifexif.c`, `iccmaker.c`, `y4m.c`)
have zero calls into `libpng`, `zlib`, `libjpeg`, or `libxml2`.

### 3. Empirical verification of the Rust crate and engine boundaries

Verified at commit `fe67208b` on macOS ARM64 (`aarch64-apple-darwin`):

1. **Translated source closure (`codecs/libavif-rs/TRANSLATION.json` &
   `src/modules.rs`):** `ferrisma-libavif` translates only the 28 C translation
   units of `avif_obj` (21 core `src/*.c` units, 5 bundled scalar
   `third_party/libyuv/source/*.c` units, `src/codec_dav1d.c`, and
   `src/codec_aom.c`, plus optional codec adapters behind Cargo features). Zero
   files from `apps/` or `third_party/iccjpeg/` are translated or included in
   the published crate (`codecs/libavif-rs/Cargo.toml:14`).
2. **Build script (`codecs/libavif-rs/build.rs`):** Emits zero link directives
   for `libpng`, `zlib`, `libjpeg`, or `libxml2` under any feature on either
   macOS or Linux.
3. **Cargo dependency graph (`cargo tree -p ferrisma-libavif -p
   ferrisma-avif-read -p ferrisma-avif-write`):**
   - `ferrisma-libavif` depends solely on `ferrisma-dav1d`
     (`ferrisma-dav1d-kernels`, `fearless_simd`, `c2rust-bitfields`, `libc`),
     `ferrisma-libaom` (`c2rust-bitfields`, `libc`),
     `ferrisma-libavif-sharpyuv` (`ferrisma-sharpyuv`, `libc`), and `libc`.
     Since 2026-12-24 neither crate depends on `c2rust-bitfields` (ADR 0059).
   - `ferrisma-avif-read` and `ferrisma-avif-write` depend solely on
     `ferrisma-libavif`.
   - Neither the AVIF crates nor the entire workspace `Cargo.lock` contain any
     `png`, `libpng*`, `zlib*`/`flate2`, `libjpeg*`, or `libxml*`/`xml*` crate
     or `-sys` binding.
4. **Compiled binary & archive linkage (`cargo build -p ferrisma-libavif -p
   ferrisma-avif-read -p ferrisma-avif-write --locked`):**
   - `otool -L target/debug/libavif.dylib` links only system libraries
     (`/usr/lib/libiconv.2.dylib` and `/usr/lib/libSystem.B.dylib`).
   - `nm -u target/debug/libavif.dylib` (136 undefined symbols, all libc /
     libSystem / unwind) and `nm -u target/debug/libavif.a` contain **zero**
     references matching `png`, `jpeg`, `xml`, `deflate`, `inflate`, `adler32`,
     `zlib`, or `icc_profile`.
5. **Ferrisma engine scope (`Cargo.toml`,
   [supported matrix](../../../../docs/supported-matrix.md)):**
   - The `ferrisma` engine and CLI handle format I/O independently of upstream
     `avifenc`/`avifdec`: inputs are JPEG (`ferrisma-libjpeg-turbo`), still WebP
     (`ferrisma-libwebp`), JPEG XL (`ferrisma-libjxl` via
     `ferrisma-jxl-decoder`), and still AVIF (`ferrisma-libavif` via
     `ferrisma-avif-read`); outputs are AVIF (`ferrisma-avif-write`), WebP
     (`ferrisma-libwebp`), and JPEG XL (`ferrisma-libjxl` +
     `ferrisma-jxl-encoder`).
   - PNG is not an engine input or output format in Ferrisma today (the CLI
     explicitly rejects `.png` output,
     [supported matrix](../../../../docs/supported-matrix.md) line 766). For
     `ferrisma-libaom`'s own golden corpus verification,
     `codecs/libavif-rs/tools/check_aom_golden.py:21–22` decodes committed test
     PNGs using Python's standard library alone.
   - JPEG input is already provided in pure, zero-assembly Rust by the sibling
     workspace crate `ferrisma-libjpeg-turbo` (`codecs/libjpeg-turbo-rs`,
     porting `libjpeg-turbo 3.2.1`), which is intentionally decoder-only and
     exports no C ABI (libjpeg-turbo-rs ADRs 0001, 0003, 0006).
   - XMP and gain maps on input files are detected and reported as
     `Discarded::Xmp` / `Discarded::GainMap` under engine ADR-0042 without
     `libxml2`.

## Decision

All three application I/O libraries (**`libpng` + `zlib`**, **`libjpeg` +
`third_party/iccjpeg`**, and **`libxml2`**) remain **strictly native/host-only
dependencies of the upstream C/C++ application and differential test
harnesses** (`codecs/libavif-rs/tools/build.py`, `differential.py`,
`run_fuzztest.py`, `check_abi.py`). None of them will be mechanically ported
into `codecs/libavif-rs`, and none will be replaced by external Rust crates
inside `ferrisma-libavif` or its engine adapters.

### 1. PNG (`libpng` + `zlib`): keep native/host-only for upstream app and test harnesses

- **Decision:** Keep host/system `libpng` (`>= 1.6.32` with `eXIf` and `iTXt`)
  and `zlib` solely for building upstream `avif_apps`, `avifenc`, `avifdec`,
  and the unmodified CTest/GTest/FuzzTest harnesses against both C `libavif` and
  Rust `ferrisma-libavif`. Do **not** mechanically port `libpng` or `zlib` into
  `codecs/libavif-rs`, and do **not** add a Rust `png` crate dependency to
  `ferrisma-libavif`.
- **Rationale:**
  1. `libpng` and `zlib` are absent from core `libavif` (`avif_obj`),
     `ferrisma-libavif`, `ferrisma-avif-read`, and `ferrisma-avif-write`.
  2. Neither library is an AVIF codec or pixel-conversion component under
     ADR 0010 / ADR 0019.
  3. Replacing `apps/shared/avifpng.c` with a Rust PNG crate in the upstream
     test build would modify the untouched upstream snapshot (violating
     ADR 0002 / ADR 0016) and break `libpng`-specific test expectations
     documented in upstream suites (e.g., `tests/gtest/avifreadimagetest.cc:88–91`
     on `tRNS`-after-`PLTE` handling in `libpng >= 1.6.47`, and
     `tests/gtest/avifmetadatatest.cc:473–482` on trailing NUL bytes in XMP).
  4. Ferrisma's engine does not currently support PNG I/O; if PNG is ever added
     as an engine format, its decoder/encoder belongs to a dedicated engine-level
     codec ADR (ADR-0025), completely decoupled from `ferrisma-libavif`.

### 2. JPEG (`libjpeg` + `third_party/iccjpeg`): keep native/host-only; do not duplicate `ferrisma-libjpeg-turbo`

- **Decision:** Keep host/system `libjpeg` (and upstream's bundled
  `third_party/iccjpeg`) solely for building upstream `avif_apps`,
  `avifenc`/`avifdec`/`avifgainmaputil`, and the unmodified C++ differential
  test harnesses. Do **not** create a second mechanical `libjpeg` port inside
  `codecs/libavif-rs`, and do **not** wire `ferrisma-libjpeg-turbo` into
  upstream `avif_apps`.
- **Rationale:**
  1. `libjpeg` and `third_party/iccjpeg` are absent from core `libavif`
     (`avif_obj`), `ferrisma-libavif`, `ferrisma-avif-read`, and
     `ferrisma-avif-write`.
  2. Ferrisma already maintains its own zero-assembly mechanical Rust port of
     `libjpeg-turbo 3.2.1` (`ferrisma-libjpeg-turbo` in
     `codecs/libjpeg-turbo-rs/`) for the engine's `jpeg-read` feature. Porting
     `libjpeg` again inside `codecs/libavif-rs` would duplicate a full codec
     port with zero production benefit.
  3. Wiring `ferrisma-libjpeg-turbo` into upstream `apps/shared/avifjpeg.c` is
     not a drop-in swap: `avifjpeg.c` requires **both** decompression (including
     raw-MCU YUV passthrough via `jpeg_read_raw_data`) and **compression**
     (`avifJPEGWrite`, `jpeg_write_scanlines`, `jpeg_write_marker`), plus C
     `setjmp`/`longjmp` error recovery and `iccjpeg` over the libjpeg C ABI.
     `ferrisma-libjpeg-turbo` is intentionally decoder-only and exports no C ABI
     (libjpeg-turbo-rs ADRs 0001, 0003, 0006). Building a JPEG encoder port and
     a C ABI shim solely to serve upstream `libavif` CLI test helpers fails
     cost/benefit scrutiny.
  4. If Ferrisma ever ships a standalone pure-Rust `avifenc`/`avifdec` CLI,
     JPEG input can call `ferrisma-libjpeg-turbo`'s safe Rust API directly
     without any C ABI bridge, and JPEG output would be scoped explicitly at
     that time.

### 3. XML / XMP (`libxml2`): keep native/host-only (optional); zero core `libavif` dependency

- **Decision:** Keep `libxml2` strictly as an optional host/system dependency
  of the upstream CMake differential and fuzz harnesses
  (`-DAVIF_LIBXML2=SYSTEM` in `tools/build.py:205` and
  `tools/run_fuzztest.py:297`), enabling upstream `avifjpeggainmaptest`,
  `test_cmd_stdin`, `test_cmd_avifgainmaputil`, and gain-map golden tests. Do
  **not** port `libxml2` into Rust, and do **not** add an XML parser crate to
  `ferrisma-libavif`.
- **Rationale:**
  1. Empirical audit confirms **`libxml2` is never used in `upstream/libavif/src/`
     or `include/`**. Core `libavif` treats AVIF XMP items
     (`application/rdf+xml`) as opaque bytes and handles AVIF `tmap` gain-map
     boxes in binary ISOBMFF code (`src/gainmap.c`, `src/read.c`, `src/write.c`)
     with zero XML parsing.
  2. `libxml2` is used in **one** upstream source file (`apps/shared/avifjpeg.c`),
     defaulted `OFF` in upstream CMake (`CMakeLists.txt:261`), solely for
     extracting JPEG gain-map XMP metadata and merging JPEG Extended XMP
     segments inside the C CLI tools.
  3. Mechanically porting `libxml2` (a general-purpose C XML/HTML/XPath/DTD
     engine) to cover 12 DOM calls in an upstream JPEG CLI helper that neither
     `ferrisma-libavif` nor the Ferrisma engine invokes would introduce massive
     `unsafe` and maintenance liability for zero production value.
  4. Keeping system `libxml2` in the host validation harness preserves full
     unmodified upstream gain-map and extended-XMP test coverage while keeping
     `libxml2`'s C attack surface completely out of shipped Rust binaries.
  5. If Ferrisma's engine later adds JPEG-to-AVIF gain-map transcoding (today
     reported explicitly as `Discarded::GainMap` under ADR-0042), a small,
     memory-safe, permissively licensed Rust XML reader (such as `roxmltree` or
     `quick-xml`) belongs in the engine's JPEG metadata adapter—not inside
     `ferrisma-libavif`.

## Alternatives considered

1. **Mechanically port `libpng`, `zlib`, `libjpeg`, `iccjpeg`, and `libxml2`
   into `codecs/libavif-rs` under ADR 0010.**
   Rejected: none of these libraries are part of `libavif` (`avif_obj`) or of
   Ferrisma's AVIF read/write path. Porting them would duplicate
   `ferrisma-libjpeg-turbo`, drag a large C2Rust `unsafe` footprint (especially
   for `libxml2` and `libpng`/`zlib`) into the workspace, and add three new
   upstream license/security maintenance streams solely to feed C/C++ test
   harnesses.
2. **Replace `avifpng.c`, `avifjpeg.c`, and `libxml2` in `avif_apps` with Rust
   crates (`png`, `flate2`, `ferrisma-libjpeg-turbo` + C shim, `roxmltree`/
   `quick-xml`) behind C ABI adapters.**
   Rejected: modifies or bypasses upstream `apps/shared/` test helpers (breaking
   ADR 0002 / ADR 0016 unmodified-suite parity and `libpng`-specific test
   assertions), would still require implementing a JPEG encoder and C ABI for
   `ferrisma-libjpeg-turbo`, and delivers zero benefit to Rust consumers of
   `ferrisma-libavif` or `ferrisma`.
3. **Disable `AVIF_LIBXML2` (`-DAVIF_LIBXML2=OFF`) in `libavif-rs` validation
   harnesses to avoid host `libxml2` completely.**
   Rejected: `AVIF_LIBXML2=OFF` disables `avifjpeggainmaptest`,
   `test_cmd_stdin`, `test_cmd_gainmap`, `test_cmd_enc_gainmap_boxes_golden`,
   and the `convert` subtests of `test_cmd_avifgainmaputil`, needlessly reducing
   upstream differential test coverage of `ferrisma-libavif`'s own `tmap`
   gain-map muxing/demuxing paths. Note that isolated codec-only harnesses such
   as `tools/aom_c_patches.py:518` and `tools/check_aom_simd_original.py:202`
   already pass `-DAVIF_LIBXML2=OFF` because they do not build apps.
4. **Ship a standalone pure-Rust port of upstream `avifenc`/`avifdec`/
   `avifgainmaputil` now.**
   Rejected: out of scope for Ferrisma, which ships its own `ferrisma` CLI
   (`src/bin/ferrisma.rs`) over `ferrisma-avif-read` and `ferrisma-avif-write`
   with explicit color, orientation, and no-silent-loss contracts (ADR-0042,
   ADR-0043).

## License and dependency boundary impact

Keeping `libpng`, `zlib`, `libjpeg`/`third_party/iccjpeg`, and `libxml2`
strictly confined to host-only validation builds preserves a minimal, clean
dependency and license boundary for every published Rust crate:

| Crate / Artifact | Ships `libpng`/`zlib`? | Ships `libjpeg`/`iccjpeg`? | Ships `libxml2`? | Packaged SPDX license |
| --- | --- | --- | --- | --- |
| `ferrisma-libavif` (`codecs/libavif-rs`) | No | No | No | `BSD-2-Clause AND BSD-3-Clause` |
| `ferrisma-avif-read` (`crates/ferrisma-avif-read`) | No | No | No | `MIT OR Apache-2.0` |
| `ferrisma-avif-write` (`crates/ferrisma-avif-write`) | No | No | No | `MIT OR Apache-2.0` |
| `ferrisma` (`--features avif-read,avif-write`) | No | No (separate `jpeg-read` uses `ferrisma-libjpeg-turbo`) | No | `MIT OR Apache-2.0` (engine) |
| Host CMake differential/fuzz harness (`tools/build.py`, `run_fuzztest.py`) | Host system only (`libpng-2.0`, `Zlib`) | Host system + `upstream/libavif/third_party/iccjpeg` (`IJG`, `BSD-3-Clause`) | Host system only (`MIT`) | Never published or linked into Rust artifacts |

- **No extra license obligations on `ferrisma-libavif`:** None of `libpng-2.0`,
  `Zlib`, `IJG` (`third_party/iccjpeg`), or `libxml2` (`MIT`) enter the
  published `ferrisma-libavif` crate (`Cargo.toml:14` excludes `apps/` and
  `third_party/iccjpeg/`). Note that `codecs/libavif-rs/LICENSE` retains
  upstream's full license text verbatim for repository provenance (ADR 0014),
  while `ferrisma` separately fulfills the IJG notice obligation for
  `ferrisma-libjpeg-turbo` in [THIRD-PARTY-NOTICES.md](../../../../THIRD-PARTY-NOTICES.md).
- **Zero native build prerequisites for Rust consumers:** Downstream Rust builds
  of `ferrisma-libavif`, `ferrisma-avif-read`, `ferrisma-avif-write`, and
  `ferrisma` require no `pkg-config`, `libpng-dev`, `zlib1g-dev`,
  `libjpeg-dev`, or `libxml2-dev`.
- **Zero assembly and reduced security surface:** Native host `libjpeg-turbo`,
  `libpng`, and `zlib` include hand-written assembly and C parser attack
  surfaces, and `libxml2` carries substantial historical C XML parser
  complexity. Confining all three to host validation harnesses upholds
  engine [ADR-0044](../../../../docs/adr/0044-no-assembly-acceleration-through-rust-intrinsics.md)
  (`cargo xtask assembly`: `0` sites) and keeps those C parsers out of
  production Rust binaries.

## Trade-offs and consequences

- **What becomes easier:**
  - `ferrisma-libavif`, `ferrisma-avif-read`, and `ferrisma-avif-write` remain
    self-contained pure-Rust/workspace-crate artifacts with zero C application
    I/O dependencies and zero extra `unsafe` code.
  - Upstream CTest (64/64 default, 70/70 all features), GoogleTest (9,473+
    cases), FuzzTest (`avif_fuzztest_read_image`), and CLI differential parity
    (`tools/differential.py`) continue running unmodified against both C and
    Rust `libavif`.
  - No duplicate JPEG codec port exists in the monorepo.
- **What stays harder:**
  - Contributors and CI jobs that run `codecs/libavif-rs`'s full CMake
    differential or FuzzTest harnesses still need host system packages for
    `libpng`, `zlib`, `libjpeg-turbo`/`libjpeg`, and `libxml2` (documented in
    `fuzztest.md` line 47).
  - Standalone `avifenc`/`avifdec`/`avifgainmaputil` binaries are not delivered
    as pure-Rust executables by `ferrisma-libavif`; Rust users invoke the
    `ferrisma` CLI or `ferrisma-libavif`'s library APIs (`avif::safe` or C ABI).

## Validation

Verified at `fe67208b` on macOS ARM64 (`aarch64-apple-darwin`):

- `cargo tree -p ferrisma-libavif -p ferrisma-avif-read -p ferrisma-avif-write`:
  confirmed zero `libpng`, `zlib`, `libjpeg`, `libxml2`, or `-sys` crates in
  the dependency graph.
- `cargo build -p ferrisma-libavif -p ferrisma-avif-read -p ferrisma-avif-write --locked`,
  `otool -L target/debug/libavif.dylib`, and `nm -u target/debug/libavif.dylib`
  / `target/debug/libavif.a`: confirmed only Apple system libraries
  (`libiconv.2.dylib`, `libSystem.B.dylib`) are linked and `0` undefined symbols
  match `png|jpeg|xml|deflate|inflate|adler32|zlib|icc_profile`.
- `cargo xtask codecs --codec avif --stage static`: pass.
- `cargo xtask assembly`: pass (`0` assembly sites outside `codecs/*/upstream/`).
- `cargo fmt --all --check`: pass.

## Review when

Re-evaluate this decision if any of the following occurs:

- **Upstream `libavif` core changes:** A future upstream `libavif` update moves
  any `libpng`, `libjpeg`, `zlib`, or `libxml2` dependency from `avif_apps` into
  the core `avif_obj` library (`src/`).
- **Standalone Rust `avifenc`/`avifdec` product requirement:** Ferrisma decides
  to ship pure-Rust drop-in replacements for upstream `avifenc`/`avifdec`/
  `avifgainmaputil` (in which case JPEG decoding would reuse
  `ferrisma-libjpeg-turbo`, while PNG I/O, JPEG encoding, and XMP gain-map
  parsing would each require a dedicated crate/port ADR).
- **Engine PNG or JPEG gain-map feature expansion:** Ferrisma adds PNG as an
  engine input/output format or adds JPEG-to-AVIF gain-map transcoding (both
  are engine-level ADRs under ADR-0025 / ADR-0042, keeping `ferrisma-libavif`
  free of PNG/JPEG/XML dependencies).

## Amendment log

- 2026-12-09 — Accepted: completed exact upstream `libavif 1.4.2` and workspace
  crate/binary linkage audit at `fe67208b`, established that `libpng`/`zlib`,
  `libjpeg`/`iccjpeg`, and `libxml2` are strictly application/test-only
  dependencies (zero usage in `upstream/libavif/src/` or `include/`, zero
  linkage in `ferrisma-libavif`, `ferrisma-avif-read`, and
  `ferrisma-avif-write`), and recorded the permanent host-only scope decision
  closing #164.
