# libjxl-rs

This port is maintained in the [Ferrisma workspace](../../README.md). See the
[project status](../../docs/status.md) and [codec guide](../../docs/codecs.md)
for integration and checks; local porting contracts and licenses still apply.
Ferrisma uses this port as its sole JPEG XL reader (`jpeg-xl-read` through
`ferrisma-jxl-decoder`) and writer (`jpeg-xl-write` through
`ferrisma-jxl-encoder`); `jxl-oxide` remains a dev-dependency for test
cross-checks only
([ADR-0032](../../docs/adr/0032-jpeg-xl-workspace-decoder-input.md),
[ADR-0039](../../docs/adr/0039-jpeg-xl-output-through-the-workspace-encoder.md)).

A mechanical Rust port of the JPEG XL reference implementation, starting from
the pinned [libjxl](https://github.com/libjxl/libjxl) source. Phase one preserves
source algorithms and behavior before any redesign or additional optimization.

The crate builds on stable Rust 1.94 or later (`rust-version`), on its own and
independent of the Ferrisma engine's 1.99 ([minimum Rust versions](../../docs/supported-matrix.md#minimum-rust-versions)).

## Scope

The port covers the core codec, the public C API and the thread runners of the
pinned libjxl. This section says what the code does today. Open work is
tracked in the [open JPEG XL issues](https://github.com/sebastian-software/ferrisma/issues?q=is%3Aissue+is%3Aopen+label%3A%22codec%3A+jxl%22),
not in this repository.

**Decoder.** `jxl::jxl::decode` translates `decode.cc`: incremental input, raw
codestreams and containers with their boxes, events, output buffers and
callbacks, progressive output, color and HDR output through the translated
default CMS, and JPEG reconstruction. Caller histories, including every test
in the pinned `decode_test.cc`
([inventory](tests/parity/decode_test_inventory.rs)), compare exactly with the
original public API. The thread and resizable runners are ported, and
`jxl_decoder_set_parallel_runner` runs the decoder's parallel schedules through
them: the DC and AC group tasks decode and render concurrently, while the row
loops and frames with a CMS, spot-color or tone-mapping stage stay serialized
([ADR 0003](docs/adr/0003-rust-representation.md), "Concurrent decoder
tasks"). The decoder selects NEON on AArch64 and AVX2 on x86-64 by default
([ADR 0004](docs/adr/0004-simd-paths.md)).

**Decoder, encoder, stats and runner C ABI.** The separate unpublished `abi/`
crate (`ferrisma-libjxl-abi`, library `jxl_abi`: `libjxl_abi.a`,
`libjxl_abi.so` or `libjxl_abi.dylib`) exports the functions of the pinned
`decode.h` (52), `encode.h` (49), `stats.h` (4), `thread_parallel_runner.h`
(4) and `resizable_parallel_runner.h` (5) — 114 symbols in all — under their
original names for the port's C ABI oracle harnesses, while `ferrisma-libjxl`
itself builds only as an `rlib` with zero unmangled C exports (owner decision
2026-11-08, issue #496). `JxlGetDefaultCms` comes from the separate original
`jxl_cms` library. A C driver linked against either library compares public
decoder and encoder histories byte for byte, with and without parallel runners
([ADR 0002](docs/adr/0002-differential-oracle.md)).

**Encoder.** `jxl::jxl::encode` and [`abi/src/encode.rs`](abi/src/encode.rs)
translate the full public encoder and statistics API of `encode.cc` with no
remaining runtime admissions ([ADR 0001](docs/adr/0001-mechanical-port.md)):
lossy VarDCT and lossless/lossy Modular across efforts 1–11 (including fast
lossless at effort 1), gray and RGB/XYB/ICC/HDR color profiles, alpha and extra
channels, progressive AC/QProgressive/DC/center-first passes, animation and
layered/cropped/blended/preview frames, containers and compressed `brob` boxes,
lossless JPEG recompression, chunked input and output processors, custom
`JxlMemoryManager`, `JxlEncoderStats*`, `JxlEncoderSetDebugImageCallback`, and
`JxlEncoderSetParallelRunner`. Caller histories — including the complete test
inventory of `encode_test.cc`, `roundtrip_test.cc`, `passes_test.cc`,
`jxl_test.cc`, `speed_tier_test.cc`, `modular_test.cc`, and the encoder unit
tests ([inventory](tests/parity/encode_test_inventory.rs)) — compare byte for
byte with the pinned original across scalar, AArch64 NEON, and x86-64 AVX2.

**Fixed internal profiles.** Two entry points predate the public APIs and keep
their own, narrower admission: the lossless Thunder round trip
(`LosslessThunderConfig`, `decode_lossless_thunder`; see
[First image path](#first-image-path)) and the first VarDCT decode path
(`decode_vardct`). Each is described at its entry point in
[`src/jxl/enc_frame.rs`](src/jxl/enc_frame.rs) and
[`src/jxl/dec_frame.rs`](src/jxl/dec_frame.rs).

`jxl_encoder_set_parallel_runner` connects the admitted schedules to the
thread and resizable runners. Frame-heuristic tiles run concurrently. See
[ADR 0003](docs/adr/0003-rust-representation.md#encoder-schedules-under-a-runner)
for the remaining serialized schedules and the differential gate.

Ordinary Rust builds have no external crate dependencies and do not compile or
link C or C++; the original is built only as the test oracle. Tools, examples,
plugins and third-party library ports are separate boundaries under the
[porting contract](docs/PORTING.md). Redesign and additional optimization
follow the mechanical port.

## Build and verify

From `codecs/libjxl-rs`, with the source initialized as described in
[CONTRIBUTING.md](CONTRIBUTING.md):

```sh
cargo test -p ferrisma-libjxl --locked --offline
python3 tools/check.py
```

The complete check builds the C++ oracle, runs Clippy, and compares encoded
bytes, decoded values, statuses, bit counts, truncated headers, and lifecycle
checkpoints in an optimized Rust build with overflow checks and debug
assertions. Missing oracle prerequisites are an error. All binary16 input
patterns are compared against the original code.

On x86_64 the skcms transform runs the HSW (AVX2/F16C) engine on AVX-512
CPUs by default, as an original built with `-DSKCMS_DISABLE_SKX` does
(Ferrisma decision D6: nothing above AVX2 runs in v1.0 by default; see the
[supported matrix](../../docs/supported-matrix.md#simd-instruction-set-levels-v10)).
The Cargo feature `skcms-skx` restores the original's default SKX selection.
`tools/check.py` and the skcms reference tools build with `--all-features`, so
on an AVX-512 host they compare SKX against the unchanged original's SKX.

To link a C test harness against the decoder and encoder C ABI,
`cargo build --release -p ferrisma-libjxl-abi --lib` writes
`../../target/release/libjxl_abi.a` and the dynamic library in the workspace
target directory. Compile against the pinned headers in
`upstream/libjxl/lib/include` and the export and version headers that
upstream's CMake configuration generates (the oracle build writes them to
`target/oracle/upstream/lib/include`). With the static library, define
`JXL_STATIC_DEFINE` and link the system libraries that
`cargo rustc --release -p ferrisma-libjxl-abi --lib --crate-type staticlib -- --print native-static-libs`
lists.

The provisional Rust API follows upstream's low-level module structure under
`jxl::jxl`. It is not a stable public API, and the crate is not publishable yet.

## First image path

```rust
use jxl::jxl::dec_frame::decode_lossless_thunder;
use jxl::jxl::enc_frame::{LosslessSampleDepth, LosslessThunderConfig};

fn round_trip() -> Result<(), jxl::jxl::base::status::StatusCode> {
    let pixels = [255, 0, 0, 0, 255, 0]; // Two RGB pixels.
    let mut config = LosslessThunderConfig::new(
        2, 1, false, LosslessSampleDepth::Uint8,
    )?;
    let encoded = config.encode_pixels(&pixels, None)?;
    let decoded = decode_lossless_thunder(encoded.as_slice());
    decoded.status?;
    assert_eq!(decoded.pixels.as_slice(), &pixels);
    Ok(())
}
```

The decoder obtains dimensions, channel layout, and bit depth from the file.
Output is interleaved bytes, with native-endian words for 16-bit samples.
The fixed profile uses sRGB, one final frame, and the original simple rendering
option. `LosslessThunderConfig::new_with_alpha` also accepts interleaved RGBA
or gray/alpha with one full-resolution, unassociated alpha channel at the color
sample depth. Lossless defaults preserve color values under zero alpha.
Animation and other extra channels remain outside this profile. Input outside
that profile has an explicit admission boundary; this is not the general
decoder API.

## Project records

- [Porting contract](docs/PORTING.md): scope, invariants, and gates.
- [Open issues](https://github.com/sebastian-software/ferrisma/issues?q=is%3Aissue+is%3Aopen+label%3A%22codec%3A+jxl%22): remaining work.
- [Conformance](docs/CONFORMANCE.md): the external JPEG XL conformance corpus run.
- [Living ADRs](docs/adr/README.md): current decisions and rationale.
- [Provenance](docs/PROVENANCE.md): source and test origins.
- [Contributing](CONTRIBUTING.md): prerequisites, checks, and commit conventions.

Derived source retains the upstream [BSD-3-Clause license](LICENSE) and
[additional IP rights grant](PATENTS). The C++ reference and Highway dependency
remain separate Git submodules with their own notices.
The translated Highway prefetch helper retains its
[BSD license notice](licenses/HIGHWAY-BSD-3-Clause.txt).
