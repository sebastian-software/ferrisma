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

The C library sources of one configuration are represented in Rust: the
container code, the libaom and dav1d adapters, and the bundled scalar scaler.
The experimental container branches (Mini, Extended PIXI, AV2) and the adapters
for other codec engines are not part of the port
([ADR 0007](docs/adr/0007-optional-codec-boundaries.md)). Neither are gain maps,
sample transforms, the encoding of grids, and custom item properties; files that
have them are read without them, and grids are decoded. It is a library for
Rust only: the C interface of libavif is not part of it
([ADR 0002](docs/adr/0002-preserve-upstream-tests.md)). The modules that are
not rewritten yet keep the names and the control flow of the source.

The complete upstream snapshot, including its tests and fixtures, lives in
`upstream/libavif`. See `UPSTREAM.json` for the exact source revision and
`docs/PORTING.md` for the migration contract.

The supported and tested targets are **macOS on AArch64**, **GNU Linux on
x86-64 and AArch64**, **Linux musl on x86-64 and AArch64**, and **Windows on
x86-64 MSVC**. All three AVIF
crates compile one portable owned Rust tree per crate across these targets, and
unsupported targets fail at compile time (see
[ADR 0059](docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)).
The AOM and dav1d ports and the shared SharpYUV core are workspace Rust crates; the
package links no native codec. libaom is translated without VMAF tuning, so libvmaf is not a dependency ([ADR 0057](docs/adr/0057-translate-libaom-without-vmaf-tuning.md)).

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
| Source provenance and licenses | Pinned original sources, unchanged tests and fixtures, and generated notices ([notice generator](tools/generate_licenses.py), [`docs/NATIVE-LICENSES.md`](docs/NATIVE-LICENSES.md)). |
| libavif library | Reading, writing, metadata, and conversion, with the libaom and dav1d adapters and the bundled scalar scaler of libyuv, as a Rust library. See [the contract](docs/PORTING.md). |
| Default codecs and conversion | Portable libaom (encoder and decoder), dav1d (8/10/12-bit output and film grain), and SharpYUV are mandatory workspace Rust crates with no native implementation fallback ([ADR 0049](docs/adr/0049-use-rust-aom-as-the-mandatory-root-codec.md)). |
| Verified parity | The package `oracle` gives random images, sequences, and broken files to the port and to the original library; bytes, samples, metadata, and errors must be equal. The nightly run takes new cases and repeats them under AddressSanitizer. |
| Platforms | macOS ARM64 (`aarch64-apple-darwin`), GNU Linux x86-64/ARM64 (`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`), Linux musl (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`), and Windows x86-64 MSVC (`x86_64-pc-windows-msvc`) from one owned Rust tree per crate. |
| Toolchain | Stable Rust 1.99 or later, the first release with stable C-variadic functions ([ADR 0060](docs/adr/0060-build-the-translations-on-stable-rust.md)). AddressSanitizer builds still need the pinned nightly. |
| SIMD | The AOM encoder and decoder dispatch hand-translated Neon kernels on AArch64 (macOS ARM64, GNU Linux ARM64, Linux musl ARM64; 631 RTCD functions, including the 8-bit still-image set since 2026-11-13 and the CNN, NN, Hadamard and variance kernels since 2026-11-20) and SSE2, SSE3, SSSE3, SSE4.1, and AVX2 kernels on x86-64 (GNU Linux x86-64, Linux musl x86-64, Windows x86-64 MSVC; 420 RTCD functions, including the 8-bit inverse transform, the loop filters, the 8-bit intra predictors, the 8-bit quantizers, the SSE/distortion kernels, `av1_txb_init_levels`, the 8-bit forward transform, CfL, loop restoration, `av1_get_horver_correlation_full`, `av1_get_nz_map_contexts`, `av1_round_shift_array` and `av1_interp_cubic_rate_dist` since 2026-11-14, the CNN, NN, Hadamard, variance and SSE4.1 CDEF kernels since 2026-11-20). Byte-identity against `_c` / the original SIMD builds and the 29 to 45% reduction in x86-64 all-intra encode time were recorded on macOS ARM64 and GNU Linux x86-64 ([ADR 0056](docs/adr/0056-dispatch-hand-translated-aom-simd-through-translated-rtcd.md), [ADR 0058](docs/adr/0058-dispatch-hand-translated-x86-simd-on-gnu-linux.md)); Linux ARM64, Linux musl, and Windows x86-64 MSVC dispatch the same kernels and are checked against the shared C-confirmed Rust golden outputs (`crates/aom/golden/release.json`). |

Original C/C++ applications, tests, and reference implementations remain
validation infrastructure. PNG, JPEG, libxml2, and normal system facilities stay
native ([ADR 0010](docs/adr/0010-port-native-libraries-from-their-original-sources.md)).

## Build and test

Run the commands below from `codecs/libavif-rs`. The three translated crates
build on stable Rust 1.99 or later (the `rust-version` of the AVIF packages;
[ADR 0060](docs/adr/0060-build-the-translations-on-stable-rust.md)); the
workspace's pinned nightly remains the development default.

The package `oracle` compares `avif::safe` with the original libavif,
`ferrisma-dav1d` with the original dav1d, and `ferrisma-libaom` with the
original libaom. It builds all three from `upstream/` with a C compiler (and
Perl for libaom's RTCD headers) and needs nothing else:

```sh
cargo test -p ferrisma-libavif-oracle --release
ORACLE_SCALE=20 cargo test -p ferrisma-libavif-oracle --release  # more cases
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

## Safe Rust API (`avif::safe`)

`avif::safe` (`src/safe.rs`) is the interface of the package:

- **RAII ownership**: `Image` (owns its planes and metadata), `ImageRef<'_>`, `RgbImage<'_>`
  (owns its pixels, or borrows a checked `&[u8]`, `&mut [u8]`, `&[u16]` or `&mut [u16]`), `Decoder<'io>`,
  and single-use `Encoder`, which returns the file as a `Vec<u8>`.
- **Typed errors with diagnostics**: `Error` (`#[non_exhaustive]`) carries a
  typed `ErrorCode`, raw `avifResult`, and the message that the decoder or the
  encoder has for the error.
- **Own readers**: a type that implements `IoSource` (or `SeekReader` around any
  `std::io::Read + std::io::Seek`) belongs to `Decoder<'io>`. A panic in it
  unwinds through the decoder like through any other Rust code.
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

At least one of `codec-aom-encode` or `codec-aom-decode` must be enabled (disabling both fails at compile time, matching upstream `avif.c`). `dav1d` and SharpYUV remain enabled in the base generated configuration.

| AOM configuration | Cargo flags | `CodecChoice::Aom.encode_name()` | `CodecChoice::Aom.decode_name()` | `codec_versions()` tag |
| --- | --- | --- | --- | --- |
| Combined (default) | *(default)* | `Some("aom")` | `Some("aom")` | `aom [enc/dec]:...` |
| Encode-only | `--no-default-features --features codec-aom-encode` | `Some("aom")` | `None` (`NoCodecAvailable`) | `aom [enc]:...` |
| Decode-only | `--no-default-features --features codec-aom-decode` | `None` (`NoCodecAvailable`) | `Some("aom")` | `aom [dec]:...` |

Validate all three AOM configurations with `tests/aom_feature_configs.rs`:

```sh
cargo test -p ferrisma-libavif --no-default-features --features codec-aom-encode --lib --test aom_feature_configs
cargo test -p ferrisma-libavif --no-default-features --features codec-aom-decode --lib --test aom_feature_configs
cargo test -p ferrisma-libavif --lib --test aom_feature_configs
```

For sanitizer commands and the full test procedure, see
[CONTRIBUTING.md](CONTRIBUTING.md).

The features `mini`, `extended-pixi`, `libgav1`, `rav1e`, `svt`, `libyuv`, and
`avm` existed up to version 0.4 and are gone
([ADR 0007](docs/adr/0007-optional-codec-boundaries.md)). `CodecChoice` still
lists the names that libavif defines; choosing an engine that is not built in
reports `NoCodecAvailable`, as in a C build without it.

## Current limits

Other platforms require their own platform code and validation. The original
applications and tests of libavif stay in `upstream/libavif` and are not run
against the port, because they need the C interface.

C references use `-ffp-contract=off`, and Rust uses normal arithmetic; see
[ADR 0024](docs/adr/0024-use-noncontracting-c-references-for-portable-ports.md).

## License

The upstream BSD-2-Clause license, authorship, and third-party notices are
preserved in the upstream snapshot. Translated files retain their source's
license and attribution.
