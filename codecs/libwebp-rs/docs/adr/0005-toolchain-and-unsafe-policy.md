# Build on stable Rust 1.95 with unsafe code denied outside the SIMD modules

- Status: accepted
- Created: 2026-11-05
- Updated: 2026-12-29

## Context

Ferrisma's dependency gates require a safe Rust API and a stable toolchain.
libjxl-rs uses `rust-version = "1.95"` and edition 2024 and allows `unsafe`
inside the codec with local safety arguments. VP8 and VP8L translate into safe
Rust (as `image-webp` shows), so libwebp-rs can be stricter.

## Decision

- `rust-version = "1.95"`, edition 2024, stable toolchain
  (compatibility requirement; development placement is amended below). CI compiles
  and tests on 1.95 in a separate job. Raise the minimum deliberately, in its
  own change.
- `src/lib.rs` declares `#![deny(unsafe_code)]`. The only exceptions are the
  `#[allow(unsafe_code, reason = ...)]` lines on the SIMD modules of
  [ADR 0008](0008-simd-modules.md), which `tools/units.py` generates and
  checks; it also fails if `src/lib.rs` allows `unsafe` code. The crate cannot
  use `forbid`, as Ferrisma's port plan proposed, because `forbid` cannot be
  relaxed for those modules. The C ABI of the public headers needs `unsafe`
  throughout; since 2026-12-03 it is the separate crate `abi/`
  ([ADR 0004](0004-c-abi-boundary.md)), which the library does not depend on
  and which denies `unsafe_op_in_unsafe_fn`,
  `clippy::undocumented_unsafe_blocks` and
  `clippy::multiple_unsafe_ops_per_block` instead. Until then the ABI was the
  library's module `src/abi`, the one other exception.
- Relaxing the policy for any other module needs a new ADR that names the
  modules, the operations and the local safety arguments. The wave 4 SIMD
  packages (WP18 to WP20) need such an ADR before they start: `std::arch`
  intrinsics and `#[target_feature]` functions are `unsafe`.
  [ADR 0008](0008-simd-modules.md) is that record (amended 2026-11-09): it
  names the SIMD modules, which `tools/units.py` marks from `tools/units.json`,
  the two operations they may make `unsafe` and the safety arguments, and the
  `simd` feature that compiles them.
- `src/lib.rs` also declares `#![warn(clippy::all, clippy::pedantic)]`, and
  `tools/check.py` runs Clippy with `-D warnings` on all targets. In translated
  code, keep the source's form and add a function- or item-scoped
  `#[expect(clippy::<lint>, reason = "...")]` that names the C construct, for
  example a truncating cast or a C-style index loop. Use `expect`, not `allow`,
  so that a stale exception fails the check. Module- or crate-wide allowances
  need an amendment of this record; WP0 fixed the only ones: the
  `module_inception` expectation on `dsp::dsp`, `demux::demux` and
  `sharpyuv::sharpyuv`, and `dead_code` in the shared test helper
  `tests/support/oracle.rs`.
- No runtime dependencies. Development dependencies need an amendment of this
  record that names them; there are none.
- The fuzz targets live in `fuzz/`, a separate crate (amended 2026-11-07,
  WP12). It is not a member of the library's workspace (it
  declares its own) and never a dependency of the library. Its only dependency
  besides the library is `libfuzzer-sys` 0.4, which re-exports `arbitrary` for
  structured inputs. cargo-fuzz builds it with a nightly toolchain
  (`cargo +nightly fuzz build`); the library's checks and its stable and MSRV
  builds do not compile it. WP12 created it with `dec_fuzzer`,
  `simple_api_fuzzer`, `advanced_api_fuzzer` and `huffman_fuzzer`, ported from
  `upstream/libwebp/tests/fuzzer/`; WP13, WP14 and WP15 add their targets.

## Consequences

The library builds with `cargo +stable build` and contains no
`unsafe` outside the SIMD modules of ADR 0008; a Rust program that depends on
it compiles no C boundary code. Fuzzing needs
nightly and `libfuzzer-sys`, but only in the separate `fuzz/` crate. Some C
constructs need an `#[expect]` line; the pedantic lints still catch untranslated
mistakes elsewhere.

## Review triggers

Revisit before wave 4 starts, when a unit cannot be expressed in safe Rust,
or when the minimum Rust version is raised.

## Monorepo amendment, 2026-11-10

[Ferrisma ADR-0026](../../../../docs/adr/0026-codecs-in-one-repository-and-workspace.md)
supersedes the former repository-local workspace, profile and development
toolchain placement. This package uses the root workspace and lockfile. The
original compiler compatibility promises and independent reference comparisons
remain; handwritten ports explicitly use stable Clippy and their MSRV jobs.
Shared profiles retain the numeric and unwinding requirements of each port.
Active workflows now live at the Ferrisma repository root.

## C ABI crate amendment, 2026-12-03 (retired 2026-12-29)

The C ABI moved out of the library into the workspace crate `abi/`
(`ferrisma-libwebp-abi`, [ADR 0004](0004-c-abi-boundary.md), issue #85). The
library's `crate-type` no longer names `staticlib` and `cdylib`, `src/lib.rs`
has no `unsafe` allowance of its own, and the CPU-query selection that the
dispatch reads is safe code in `src/dsp/cpu.rs`. On 2026-12-29 (issue #743),
`abi/` (`ferrisma-libwebp-abi`) was retired completely once pure-Rust
conformance tests (`tests/wp12_conformance.rs` to `tests/wp15_conformance.rs`)
replaced the C-ABI tool harnesses; no C ABI `unsafe` code remains in this port.

## Fuzz smoke CI amendment, 2026-12-11

The library's own `tools/check.py` and MSRV builds still do not compile
`fuzz/`, which remains a nightly-only separate workspace. To prevent the ten
targets from rotting unnoticed and to exercise the decoder, advanced API, and
mux/demux parsers in CI (issue #500), the nightly
[M1 Decoder Fuzz Smoke](../../../../.github/workflows/m1-fuzz-smoke.yml)
workflow (`webp-port` job) now builds all ten targets with `cargo fuzz build`
and runs bounded 3,000-attempt smoke campaigns of `dec_fuzzer`,
`advanced_api_fuzzer`, and `mux_demux_api_fuzzer` seeded via
`fuzz/seed_corpus.py` and `upstream/libwebp/tests/fuzzer/fuzz.dict`.

## Workspace testkit amendment, 2026-12-17

Issue #551 permits a single unpublished, workspace-internal `[dev-dependencies]`
entry in `ferrisma-libwebp` and `ferrisma-libwebp-abi`: `ferrisma-testkit`
(`crates/ferrisma-testkit`), a std-only crate with `#![forbid(unsafe_code)]`,
zero external dependencies, and `rust-version = "1.93"`. It shares the
`key=value` oracle probe runner, skip-unless-required oracle locator, and test
digest/hex helpers across the workspace's integration tests. Because the
dependency is path-only (no `version`) and integration tests are excluded from
`include`, Cargo strips it on publish; `ferrisma-libwebp` keeps no external
dependencies. Any other runtime or development dependency still requires an
amendment of this record.

## First-party `ferrisma-simd` amendment, 2026-12-17

Issue #552 permits a second first-party workspace runtime dependency alongside
`ferrisma-sharpyuv`: `ferrisma-simd` (`crates/ferrisma-simd`,
`MIT OR Apache-2.0`, `rust-version = "1.93"`, zero third-party dependencies;
see [Ferrisma ADR-0020](../../../../docs/adr/0020-kernel-crate-and-isa-dispatch.md)).
It supplies the release-bounds-checked unaligned slice load/store helpers used
by `src/dsp/common_sse2.rs`, `src/dsp/lossless_avx2.rs`, and `src/dsp/neon.rs`,
keeping this port's upstream `src/dsp/cpu.rs` dispatch predicates untouched.
External dependencies remain none; any other dependency still requires an
amendment of this record.
