# libavif-rs

This port is maintained in the [Ferrisma workspace](../../README.md). See the
[project status](../../docs/status.md) and [codec guide](../../docs/codecs.md)
for integration and checks; local porting contracts and licenses still apply.
This package is the published `ferrisma-libavif` crate; Ferrisma's built-in
`avif-read` and `avif-write` features use it through the safe
`ferrisma-avif-read` and `ferrisma-avif-write` wrappers, while the separate
unpublished [`ferrisma-avif-adapter`](../../crates/ferrisma-libavif/README.md)
package (`crates/ferrisma-libavif`) exposes its AOM encoder through the
external `EncoderBackend` trait.

A mechanical Rust port of [libavif](https://github.com/AOMediaCodec/libavif).

All 27 C library source files are represented in Rust, including all six codec
adapters, experimental container branches, and the bundled scalar scaler. Names,
control flow, C layouts, allocation ownership, and diagnostics stay close to the
source. Idiomatic Rust APIs and optimizations are deferred.

The complete upstream snapshot, including its tests and fixtures, lives in
`upstream/libavif`. See `UPSTREAM.json` for the exact source revision and
`docs/PORTING.md` for the migration contract.

The supported and tested targets are **macOS on AArch64**, **GNU Linux on
x86-64 and AArch64**, **Linux musl on x86-64 and AArch64**, and **Windows on
x86-64 MSVC**. All four AVIF
crates compile one portable owned Rust tree per crate across these targets; on
Linux, optional external C++ engine sets (`[libgav1, rav1e, svt, libyuv]`
without `avm`) remain restricted to GNU Linux x86-64, on Windows optional
external C++ engines are unsupported, and unsupported target
or feature combinations fail at compile time (see
[ADR 0054](docs/adr/0054-select-native-linux-root-profiles-in-the-production-package.md)
and [ADR 0059](docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)).
The original C/C++ applications and tests consume the Rust implementation
through the C ABI.
The default AOM, dav1d, and SharpYUV implementations are workspace Rust crates.
The separately scoped optional engines remain native dependencies. libaom is
translated without VMAF tuning, so libvmaf is not a dependency ([ADR 0057](docs/adr/0057-translate-libaom-without-vmaf-tuning.md)).

## Status

Complete applies to the stated mechanical-port scope, not a stable safe Rust API
or an unrestricted release approval. The selected portable library
implementations and their default integration are delivered; open work is
tracked in [GitHub issues](https://github.com/sebastian-software/ferrisma/issues)
and decisions in [`docs/adr/`](docs/adr). The evidence in this table describes
recorded runs for their stated configurations; it is not a release claim for
the current workspace revision.

| Capability | Delivered scope |
| --- | --- |
| Source provenance and licenses | Pinned original sources, unchanged tests and fixtures, translation manifests, and generated notices ([notice generator](tools/generate_licenses.py), [`docs/NATIVE-LICENSES.md`](docs/NATIVE-LICENSES.md)). |
| libavif library | All 27 original C library files, including allocation, I/O, metadata, encoding, decoding, and the C ABI, with the Mini, Extended PIXI, and AV2 container branches, all six codec adapters, and the five bundled scalar libyuv files. See [the contract](docs/PORTING.md) and the [feature manifests](translations). |
| Default codecs and conversion | Portable libaom (encoder and decoder), dav1d (8/10/12-bit output and film grain), and SharpYUV are mandatory workspace Rust crates with no native implementation fallback ([ADR 0049](docs/adr/0049-use-rust-aom-as-the-mandatory-root-codec.md)). |
| Optional engines | libgav1, rav1e, SVT-AV1, full external libyuv, and AVM stay native dependencies behind their ported adapters. |
| Verified parity | The original suite passes unchanged in C and Rust: 64 CTest registrations and 9,473 GoogleTest cases by default, 70 and 9,555 with every Cargo feature, plus AddressSanitizer parity for the default configuration. ABI probes, ownership audits, and ten AVIF and ten decoded PNG scenarios match the C reference byte for byte. |
| Platforms | macOS ARM64 (`aarch64-apple-darwin`), GNU Linux x86-64/ARM64 (`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`), Linux musl (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`), and Windows x86-64 MSVC (`x86_64-pc-windows-msvc`) from one owned Rust tree per crate; optional external engine sets remain GNU Linux x86-64 and macOS ARM64 only. |
| Toolchain | Stable Rust 1.99 or later: `tools/stable_rust.py` rewrote the nightly-only atomics and extern types of every translation profile; the C-variadic functions are stable Rust since 1.99 ([ADR 0060](docs/adr/0060-build-the-translations-on-stable-rust.md)). AddressSanitizer builds still need the pinned nightly. |
| SIMD | The AOM encoder and decoder dispatch hand-translated Neon kernels on AArch64 (macOS ARM64, GNU Linux ARM64, Linux musl ARM64; 631 RTCD functions, including the 8-bit still-image set since 2026-11-13 and the CNN, NN, Hadamard and variance kernels since 2026-11-20) and SSE2, SSE3, SSSE3, SSE4.1, and AVX2 kernels on x86-64 (GNU Linux x86-64, Linux musl x86-64, Windows x86-64 MSVC; 420 RTCD functions, including the 8-bit inverse transform, the loop filters, the 8-bit intra predictors, the 8-bit quantizers, the SSE/distortion kernels, `av1_txb_init_levels`, the 8-bit forward transform, CfL, loop restoration, `av1_get_horver_correlation_full`, `av1_get_nz_map_contexts`, `av1_round_shift_array` and `av1_interp_cubic_rate_dist` since 2026-11-14, the CNN, NN, Hadamard, variance and SSE4.1 CDEF kernels since 2026-11-20). Byte-identity against `_c` / the original SIMD builds and the 29 to 45% reduction in x86-64 all-intra encode time were recorded on macOS ARM64 and GNU Linux x86-64 ([ADR 0056](docs/adr/0056-dispatch-hand-translated-aom-simd-through-translated-rtcd.md), [ADR 0058](docs/adr/0058-dispatch-hand-translated-x86-simd-on-gnu-linux.md)); Linux ARM64, Linux musl, and Windows x86-64 MSVC dispatch the same kernels and are checked against the shared C-confirmed Rust golden outputs (`crates/aom/golden/release.json`). |

Original C/C++ applications, tests, and reference implementations remain
validation infrastructure. PNG, JPEG, libxml2, and normal system facilities stay
native ([ADR 0010](docs/adr/0010-port-native-libraries-from-their-original-sources.md)).

## Build and test

Run the commands below from `codecs/libavif-rs`. The three translated crates
build on stable Rust 1.99 or later (the `rust-version` of the AVIF packages;
[ADR 0060](docs/adr/0060-build-the-translations-on-stable-rust.md)); the
workspace's pinned nightly remains the development default. Use CMake, Ninja, Python 3.9+, pkg-config, and development packages
for PNG, JPEG, and libxml2. The original C baseline and CMake test setup
also require native dav1d and SharpYUV development packages; the Rust library
uses their workspace crates. The pinned portable C AOM archive supplies the
independent reference in the commands below. The toolchain baseline of the
recorded runs (compilers, CMake, GoogleTest, libargparse) is in the docstring of
`tools/check_abi.py`.

```sh
cargo build -p ferrisma-libavif --release --locked
python3 tools/build_aom.py --jobs 1 --library-only
python3 tools/build.py baseline --fetch-deps --aom-reference-build build/aom-native-release
python3 tools/run_tests.py build/baseline-aom-reference
python3 tools/build.py port
python3 tools/run_tests.py build/port
python3 tools/compare_results.py --baseline build/baseline-aom-reference-results.xml
cargo xtask provenance --codec avif
python3 tools/check_abi.py --build build/baseline-aom-reference
python3 tools/smoke_shared.py
```

The SIMD-against-SIMD gate compares the AOM port with the original's own
SIMD build at the same level: Neon against the Neon-only original and the
scalar path against the generic original on macOS ARM64, AVX2, SSE4.1 and
scalar on GNU Linux x86-64 (still encode bytes, decoded planes and RGB; see
[ADR 0056](docs/adr/0056-dispatch-hand-translated-aom-simd-through-translated-rtcd.md)):

```sh
python3 tools/build_aom.py --library-only
python3 tools/build_aom.py --library-only --simd neon   # --simd avx2 on x86-64
python3 tools/check_aom_simd_original.py
```

On macOS ARM64 the x86-64 levels, `avx2` included, run in an AArch64 container
under qemu-user 10 with GNU Linux x86-64 builds of the port and the originals
(`--qemu`; build the image from `tools/qemu_x86_64/Dockerfile`; ADR 0058,
amendment of 2026-11-14). It is an emulator: one hosted x86-64 run per release
candidate remains.

The recorded default-configuration runs passed the same 64 upstream test registrations in C
and Rust. The recorded complete supported-feature configuration passed 70 registrations
containing 9,555 GoogleTest cases, plus the original C and shell integration
tests. AddressSanitizer parity was also recorded for the 64 default registrations.
These are historical results for their tested revisions, not an assertion that
all release gates have passed for the current workspace revision.

Cargo emits `../../target/release/libavif.a`, `libavif.dylib` (`libavif.so` on
Linux), and `libavif.rlib`. On Linux, the engine features additionally require
the pinned engine builds from `tools/prepare_optional_deps.py`.
Use the original headers in `upstream/libavif/include`. Exported Rust functions
retain the original unsafe pointer and callback contracts.

## Safe Rust API (`avif::safe`)

In addition to the C-compatible modules, `ferrisma-libavif` exports an idiomatic
safe wrapper module at `avif::safe` (`src/safe.rs`) without altering any C ABI
symbols or layouts:

- **RAII ownership**: `Image` (`avifImage`), `ImageRef<'_>`, `RgbImage<'_>`
  (owned libavif pixel buffer or validated borrowed `&[u8]` / `&mut [u8]` /
  `&[u16]` / `&mut [u16]` view), `RwData` (`avifRWData`), `Decoder<'io>`
  (`avifDecoder`), and single-use `Encoder` (`avifEncoder`).
- **Typed errors with diagnostics**: `Error` (`#[non_exhaustive]`) carries a
  typed `ErrorCode`, raw `avifResult`, and any diagnostic string recorded in
  `avifDecoder.diag` or `avifEncoder.diag`.
- **Safe callback ownership**: custom `avifIO` readers implement `IoSource`
  (or wrap any `std::io::Read + std::io::Seek` with `SeekReader`), owned by
  `Decoder<'io>` across its lifetime with a panic-safe FFI trampoline and clean
  drop ordering.
- **Full still and sequence workflows**: 8/10/12-bit YUV and RGB/RGBA
  conversions, CICP color properties, ICC/EXIF/XMP metadata, quality/speed/thread
  controls, and incremental/reset decoding.

Run `cargo test -p ferrisma-libavif --test safe_api` to exercise the safe API
integration suite.

## Optional features

| Cargo feature | Original configuration | Default |
| --- | --- | --- |
| `codec-aom-encode` | `AVIF_CODEC_AOM_ENCODE` (AOM encoder via `ferrisma-libaom/encode`) | enabled |
| `codec-aom-decode` | `AVIF_CODEC_AOM_DECODE` (AOM decoder via `ferrisma-libaom/decode`) | enabled |
| `mini` | `AVIF_ENABLE_EXPERIMENTAL_MINI` | disabled |
| `extended-pixi` | `AVIF_ENABLE_EXPERIMENTAL_EXTENDED_PIXI` | disabled |
| `libgav1` | libgav1 decoding adapter | disabled |
| `rav1e` | rav1e encoding adapter | disabled |
| `svt` | SVT-AV1 encoding adapter | disabled |
| `libyuv` | External libyuv conversion and scaling | disabled |
| `avm` | Experimental AV2 codec and container support | disabled |

At least one of `codec-aom-encode` or `codec-aom-decode` must be enabled (disabling both fails at compile time, matching upstream `avif.c`). `dav1d` and SharpYUV remain enabled in the base generated configuration.

| AOM configuration | Cargo flags | `avifCodecName(AOM, CAN_ENCODE)` | `avifCodecName(AOM, CAN_DECODE)` | `avifCodecVersions` tag |
| --- | --- | --- | --- | --- |
| Combined (default) | *(default)* | `"aom"` | `"aom"` | `aom [enc/dec]:...` |
| Encode-only | `--no-default-features --features codec-aom-encode` | `"aom"` | `NULL` (`NoCodecAvailable`) | `aom [enc]:...` |
| Decode-only | `--no-default-features --features codec-aom-decode` | `NULL` (`NoCodecAvailable`) | `"aom"` | `aom [dec]:...` |

Validate all three AOM configurations with `tests/aom_feature_configs.rs`:

```sh
cargo test -p ferrisma-libavif --no-default-features --features codec-aom-encode --test aom_feature_configs
cargo test -p ferrisma-libavif --no-default-features --features codec-aom-decode --test aom_feature_configs
cargo test -p ferrisma-libavif --test aom_feature_configs
```

The AOM feature guards in `avif.rs` and `codec_aom.rs` are maintained by the committed, re-runnable `tools/aom_codec_features.py` tool (`--check` runs in `cargo xtask codecs --codec avif --stage static`).

For optional native dependencies, translation, sanitizer commands, and the full
feature test procedure, see [CONTRIBUTING.md](CONTRIBUTING.md).

The AVM/AV2 configurations use AVM v1.0.0
(`966a7d7cd6fcf60360caf5dc413b2aeeb65e144d`) with the dependency-only export-list
repair of [ADR 0008](docs/adr/0008-av2-adapter-and-dependency.md). On macOS ARM64
each passes with matching case and skip inventories in C and Rust:

| Configuration | CTest registrations | GoogleTest cases |
| --- | ---: | ---: |
| AVM/AV2 | 67 | 9,485 |
| AVM/AV2 + Mini | 69 | 9,546 |
| AVM/AV2 + Extended PIXI | 67 | 9,486 |
| AVM/AV2 + Mini + Extended PIXI | 69 | 9,547 |

These configurations are not admitted on Linux.

## Current limits

Other platforms and unadmitted Linux feature sets, including AVM/AV2, require
their own platform translation and ABI validation.
Optional libavif golden tests, libavif FuzzTest, and the full upstream platform CI matrix are
preserved but have not been executed here. The optional C++ ComplianceWarden
integration remains preserved upstream and is not enabled by the Rust build.

All ten differential AVIF bitstreams and all ten decoded PNGs now match the
noncontracting C reference byte-for-byte. The source expressions remain unchanged;
C references explicitly use `-ffp-contract=off`, and Rust uses normal arithmetic.
Clang-default differences are recorded separately. No upstream test or tolerance
was changed; see [ADR 0024](docs/adr/0024-use-noncontracting-c-references-for-portable-ports.md).

## License

The upstream BSD-2-Clause license, authorship, and third-party notices are
preserved in the upstream snapshot. Translated files retain their source's
license and attribution.
