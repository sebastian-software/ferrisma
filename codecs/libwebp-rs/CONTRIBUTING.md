# Contributing

This package lives in the Ferrisma monorepo. See the [project overview](../../README.md),
[current status](../../docs/status.md), and [codec workspace guide](../../docs/codecs.md).
Commands below run from `codecs/libwebp-rs` unless stated otherwise.

Use US English in all project artifacts and Conventional Commits for every
commit, for example `feat(utils): port the VP8 bit reader` or
`fix(dec): keep the first decoding error`. Create commits without signatures,
using `git commit --no-gpg-sign`. Keep algorithm changes out of the mechanical
port. Read [PORTING.md](docs/PORTING.md),
[ADR 0009](docs/adr/0009-work-packages-and-integration.md) and the other
[living ADRs](docs/adr/README.md) before changing a translated boundary.

## Prerequisites

- The shared root toolchain, plus stable Clippy; the library supports Rust
  1.95 or later (`rust-version`). The `--msrv` check also needs that toolchain
  (`rustup toolchain install 1.95 --profile minimal`).
- Python 3.9 or later, Git, CMake 3.18 or later and a C compiler (Clang on
  Linux and macOS) for the oracle.
- An `md5sum` that accepts `-c -` for the baseline: GNU coreutils on Linux,
  `/sbin/md5sum` on macOS 14 or later, or `gmd5sum` from Homebrew coreutils.

Initialize both submodules. A full clone also fetches the `v1.6.0` tag, which
the provenance check compares with the pinned commit, and the newer test-data
revision that `tools/oracle_baseline.py --diagnose-post-v1.6.0` reads:

```sh
git submodule update --init upstream/libwebp upstream/libwebp-test-data
cargo fetch --locked
```

Keep the checkouts unmodified. `upstream.json` and the submodules must agree;
an upstream change is a separate migration with renewed evidence.

## Repository layout

```text
Cargo.toml                    package ferrisma-libwebp, library webp (a Rust library);
                              features simd (default) and oracle; root workspace defines profile checked
src/webp/ utils/ dsp/ dec/ enc/ demux/ mux/ sharpyuv/
                              one module per upstream unit (tools/units.json)
src/api/                      the safe Rust APIs (ADR 0006, ADR 0007)
abi/                          package ferrisma-libwebp-abi, library webp_abi (rlib, staticlib, cdylib):
                              the C ABI for the upstream tools and its tests (ADR 0004)
tools/units.json              upstream unit -> module -> package, allowed references, exceptions
tools/check.py                the checks; tools/build_oracle.py the oracle variants
tools/oracle/                 the oracle's CMake project, probe helpers and probes per package
tests/<wp>_*.rs               differential tests per package; tests/support/ the helpers
abi/tests/<wp>_*.rs           the tests of the C ABI and of the upstream tools linked against it
examples/dsp_bench/           the SIMD benchmark harness (ADR 0008)
fuzz/                         cargo-fuzz targets, a separate crate
docs/adr/  docs/PORTING.md  docs/PROVENANCE.md
```

## Checks

```sh
cargo fetch --locked
python3 tools/check.py
```

The script uses the shared root lockfile and runs Cargo offline, so fetch
dependencies first. Rust build artifacts live in the root `target/`; oracle
artifacts remain in this component’s `build/`. This verifies the upstream pins and license copies, the module skeleton and the
local documentation links, then runs, for the library and the C ABI crate in
`abi/` (`-p ferrisma-libwebp -p ferrisma-libwebp-abi`), `cargo fmt -- --check`,
`cargo +<tools/lint-toolchain> clippy --locked --offline --all-targets --all-features -- -D warnings` (the repository's pinned lint version) and, one package at a time, `cargo test` in the
dev, release and `checked` profiles. The `checked` profile inherits release
optimizations and keeps overflow checks and debug assertions enabled, because
the port mirrors C unsigned arithmetic with explicit wrapping operations and an
omitted one only fails with overflow checks on. Without an oracle, differential
tests print why they are skipped.

```sh
python3 tools/check.py --oracle
```

runs the quality gate of [ADR 0008](docs/adr/0008-simd-modules.md): it builds
the `release` oracle (libwebp with `WEBP_ENABLE_SIMD=OFF`) and the
`release-simd` oracle (libwebp with its SIMD code) with `tools/build_oracle.py`,
checks that the allowed references, exceptions and reviewed includes in
`tools/units.json` cover the oracle's cross-unit references
(`tools/unit_dependencies.py --check`), points `LIBWEBP_ORACLE_DIR` at each and
runs the tests with the `oracle` feature, so a test that cannot reach the oracle
fails instead of skipping: the scalar build (`--no-default-features`) against
`release`, and the SIMD build against `release-simd` once per instruction-set
level of the target (`neon` on AArch64; `avx2`, `sse41` and `sse2` on x86-64),
with `LIBWEBP_SIMD_LEVEL` capping the CPU query of both sides. Further flags:

- `--oracle-variant asan-ubsan` (or `debug`, `release`, `release-simd`) runs
  only that variant; `--baseline` also runs `tools/oracle_baseline.py` for the
  scalar variant.
- `--arch x86_64` checks the x86-64 build on an ARM64 Mac under Rosetta 2
  (`x86_64-apple-darwin`, oracles in `build/oracle/<variant>-x86_64`,
  `ROSETTA_ADVERTISE_AVX=1`).
- `--msrv` builds and tests with the toolchain named by `rust-version`.
- `--no-simd` runs the test stage with `--no-default-features`: the scalar
  translation without the SIMD modules; with `--oracle`, only against
  `release`.
- `--stage static` runs only the checks that need no C compiler.
- `--partition K/N` (test stage) runs the K-th of N disjoint shares of every
  `cargo test` invocation's tests ([`cargo xtask partition`](../../tools/xtask/src/partition.rs)),
  as the hosted nightly's oracle jobs do; `--baseline` then runs in the last
  share only, and `cargo xtask partition verify --granularity target build/partitions`
  checks that a set of shares ran every test exactly once.

Focused commands:

```sh
python3 tools/build_oracle.py --variant release --variant asan-ubsan
python3 tools/build_oracle.py --variant gate --arch x86_64   # release and release-simd for Rosetta
LIBWEBP_ORACLE_DIR=build/oracle/release-simd LIBWEBP_SIMD_LEVEL=neon cargo test --features oracle --test wp10_dsp
LIBWEBP_ORACLE_DIR=build/oracle/release cargo test -p ferrisma-libwebp-abi --features oracle --test wp12_tools
LIBWEBP_ORACLE_DIR=build/oracle/release cargo test --features oracle --test wp0_features
python3 tools/oracle_baseline.py --variant release
python3 tools/units.py
python3 tools/rust_name.py VP8GetHeaders
python3 tools/unit_dependencies.py
```

## Writing a differential test

1. Add a probe `tools/oracle/probes/<wp-id>/<name>.c`. It includes
   `probe_support.h` and the upstream headers it needs (internal ones as
   `"src/..."`), calls the pinned library and prints `key=value` lines: integers in
   decimal, byte strings in lowercase hex (`ProbePrintHex`). Shared C helpers for
   one package go into `tools/oracle/probes/<wp-id>/support/`.
2. Rebuild the oracle; every `.c` file becomes
   `build/oracle/<variant>/probes/<wp-id>/<name>`.
3. Add `tests/<wp-id>_<topic>.rs` with `#[path = "support/oracle.rs"] mod oracle;`.
   Call `Oracle::locate`, run the probe with `probe.run(&args, &stdin)`, parse the
   output with `fields()` and compare it with a `Fields` value built from the Rust
   translation's results. `tests/wp0_features.rs` is the worked example.

## CI

The root [CI workflow](../../.github/workflows/ci.yml) selects affected
components using the full Git diff. The bounded WebP PR stage runs static,
MSRV and checked Rust regression checks on Linux x86-64, with checked tests
on native Linux ARM64. The [nightly workflow](../../.github/workflows/nightly.yml)
calls [WebP's deep workflow](../../.github/workflows/webp-check.yml), which is
also manually dispatchable. It retains:

- static and scalar tests on Linux and macOS, plus checks at the declared
  `rust-version`;
- release, ASan/UBSan and debug oracles, differential and scalar checks,
  baseline records, and the benchmark.

LeakSanitizer does not run on macOS, so the Linux ASan/UBSan job provides the
leak check for new probes. The root `Checks passed` job is the aggregate fast
gate. A local result does not imply that hosted or nightly jobs have run.
