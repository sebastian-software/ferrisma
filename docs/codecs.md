# Codec development in the shared workspace

Ferrisma, its encoder adapter, and the four codec ports share one Cargo workspace,
lockfile, development toolchain, and repository. [ADR-0026](adr/0026-codecs-in-one-repository-and-workspace.md)
owns the consolidation decision. Importing a port does not select it as a pipeline
backend or approve publication; [ADR-0025](adr/0025-codec-selection-reference-conformance-and-image-scope.md)
and the M1 acceptance gates still apply. For the current pipeline, see [status](status.md); for navigation, see the [documentation guide](README.md).

| Component | Package | Local source |
| --- | --- | --- |
| Engine | `ferrisma` | repository root |
| SIMD kernels | `ferrisma-kernels` | `crates/ferrisma-kernels` |
| Shared SharpYUV conversion | `ferrisma-sharpyuv` | `crates/libsharpyuv-core` |
| AVIF encoder adapter | `ferrisma-libavif` | `crates/ferrisma-libavif` |
| AVIF input adapter | `ferrisma-avif-read` | `crates/ferrisma-avif-read` |
| AVIF output boundary | `ferrisma-avif-write` | `crates/ferrisma-avif-write` |
| JPEG XL input adapter (default reader) | `ferrisma-jxl-decoder` | `crates/ferrisma-jxl-decoder` |
| JPEG | `ferrisma-libjpeg-turbo` | `codecs/libjpeg-turbo-rs` |
| WebP | `ferrisma-libwebp` | `codecs/libwebp-rs` |
| WebP C ABI for the port's upstream test harnesses (never published, never an engine dependency) | `ferrisma-libwebp-abi` | `codecs/libwebp-rs/abi` |
| JPEG XL | `ferrisma-libjxl` | `codecs/libjxl-rs` |
| JPEG XL C ABI for the port's upstream test harnesses (never published, never an engine dependency) | `ferrisma-libjxl-abi` | `codecs/libjxl-rs/abi` |
| Tooling | `ferrisma-xtask` (invoked as `cargo xtask`) | `tools/xtask` |
| Tooling | `ferrisma-unsafe-ratchet` (invoked as `cargo xtask aom-unsafe`) | `tools/unsafe-ratchet` |
| AVIF, AOM, dav1d, SharpYUV | `ferrisma-libavif`, `ferrisma-libaom`, `ferrisma-dav1d`, `ferrisma-libavif-sharpyuv` | `codecs/libavif-rs` |

## Setup

Run from the repository root. No sibling checkout is required. The AVIF upstream
snapshots are tracked files; the other references retain their pinned gitlinks.

```sh
git submodule update --init codecs/libjpeg-turbo-rs/upstream/libjpeg-turbo \
  codecs/libwebp-rs/upstream/libwebp codecs/libwebp-rs/upstream/libwebp-test-data \
  codecs/libjxl-rs/upstream/libjxl
git -C codecs/libjxl-rs/upstream/libjxl submodule update --init \
  third_party/highway third_party/brotli third_party/skcms
rustup show active-toolchain
rustup toolchain install "$(cat tools/lint-toolchain)" --profile minimal --component clippy
# each port's rust-version, for its --msrv step (1.93, 1.94, 1.95 today;
# 1.88 for libsharpyuv-core)
rustup toolchain install 1.88 1.93 1.94 1.95 --profile minimal
cargo fetch --locked
```

Fuzz targets and the independent image-quality comparator retain their existing
isolated test workspaces; all engine, adapter and codec packages share the root.

The root pins a nightly as the development default (rustfmt options,
sanitizers, fuzzing); no feature requires it. JPEG, WebP and JXL
retain stable Clippy, whose lint expectations differ from that older nightly;
their check scripts select it explicitly, at the one version named in
`tools/lint-toolchain`, the same in CI and locally. That version changes only
in a deliberate change of its own, together with the lint fixes it needs; a
nightly canary reports what the latest stable would say (ADR-0027). Only a
version-raising change, which must pass under the old and the new version
until the file is edited, uses a function-scoped `#[allow(..., reason)]`
instead of an `#[expect]` for a lint the two versions disagree on. MSRV jobs also select their toolchain
explicitly. This is a verifier exception, not another workspace or dependency graph.
The engine builds on Rust 1.99 or later with every feature; enabling an AVIF
feature reaches generated libavif/AOM code and requires native macOS ARM64 or
GNU Linux x86-64. The handwritten ports declare and check their own lower
floors: `ferrisma-libjxl` 1.94, `ferrisma-libjpeg-turbo` 1.93, `ferrisma-libwebp` 1.95
([minimum Rust versions](supported-matrix.md#minimum-rust-versions)).

Engine Clippy selects `ferrisma` and `ferrisma-kernels` with `--no-deps` when
codec features are enabled. Once the ports are local dependencies, this prevents
the pinned AVIF nightly from also linting the loops they took over from C.
The component checks below still lint each port strictly with its supported
stable Clippy. See [contributing](../CONTRIBUTING.md) for the full command.

## Checks

Root default members are the engine and kernels. This keeps the ordinary
contributor loop bounded and preserves a stable-compatible codec-free engine. All 19 members participate
in `cargo check --workspace --all-targets` on the AVIF port's supported native
hosts (macOS ARM64 and GNU Linux x86-64).

```sh
cargo fmt --all --check
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo xtask codecs --codec webp --stage pr
# Deep local differential checks, when needed:
cargo xtask codecs --codec webp --stage oracle
cargo test -p ferrisma-libavif --release --all-features
```

The `pr` stage is the contributor fast loop for one codec. On JPEG, WebP,
and JXL it initializes no references itself: the setup above supplies pinned
upstream sources for the existing static provenance and MSRV checks, then Rust
runs checked tests against retained fixtures. These checks do not build a live
C/C++ oracle. AVIF also checks its tracked provenance, retained AOM goldens,
and SharpYUV cross-port cases. The shared runner preserves component oracle
protocols and working directories.
[ADR-0027](adr/0027-tiered-validation-and-rust-test-orchestration.md) defines
scoped PR checks, retained reference fixtures, and nightly or manual deep runs.
Live differential checks require their C/C++ references and fail if missing.
A bounded local run does not establish full codec or platform acceptance.
Rust `xtask` is the shared control plane; TypeScript may be used where warranted.
Existing Python oracle harnesses remain until their incremental replacements
preserve and compare protocol, fixtures, provenance, and error behavior. The
central nightly runs deep checks; manual component runs and the exhaustive AOM
original-consumer, recovery, and translation workflows supply additional evidence.
Changes to oracle pins, goldens, unsafe ABI, SIMD, or floating-point semantics
need the relevant deep branch run or equivalent recorded native evidence.

Do not use workspace-wide `--all-features`: component-specific native and
validation configurations still need scoped checks. The former
`avif-decode`/libavif `dav1d_*` collision is removed; current AVIF input and
the libavif encoder adapter can link together. Engine all-feature checks select
`-p ferrisma -p ferrisma-kernels` on the pinned nightly; stable checks omit
`avif-read` and `avif-write`. No codec has a Cargo configuration of its own: its
gate builds with the code generation the engine ships. Run JXL's
reference-sensitive checks through its script or from its directory. Rust artifacts live in the root `target/`; C/C++ reference outputs
stay local to each codec. The SharpYUV crate of the AVIF port, the SIMD kernels of libaom and dav1d, and
libaom's integration tests are excluded from rustfmt. The shared SharpYUV core supplies
one safe production conversion loop to WebP and AVIF through their distinct
adapters ([ADR-0033](adr/0033-shared-sharpyuv-conversion-core.md)). The
generated AVIF unit remains a byte-verified mechanical reference, and the
pinned C oracle remains independent of both Rust paths.

## Ownership, provenance, and releases

Each codec's `IMPORT.json` identifies its main revision, integrated revision,
source tree, and included pull requests. Original commits and authors are kept
in Git history. Codec-local ADRs and porting contracts continue to govern their
implementation; ADR-0026 supersedes repository/workspace/tool placement; ADR-0027 supersedes the specified validation cadence.
The upstream revision and golden expectations do not change during relocation.

To review migration edits separately from the imported source, compare the
integrated tree recorded in a component's `IMPORT.json` with its current subtree:

```sh
git diff <integrated-revision>^{tree} HEAD:codecs/<component>
```

This comparison includes relocated workflow files as removals; their replacements
live under the root `.github/workflows/` with codec prefixes.

Package versions, licenses, and publication gates remain independent. Internal
production dependencies use `path` and a compatible `version` where needed for
eventual crates.io publication. Every imported package remains `publish = false`.
The WebP and JPEG XL ports' C ABI crates (`ferrisma-libwebp-abi` and
`ferrisma-libjxl-abi`) are test tooling: they are `publish = false` for good,
no package depends on them, and they are in no release configuration (WebP
[ADR 0004](../codecs/libwebp-rs/docs/adr/0004-c-abi-boundary.md), issue #496).
The four published AVIF crates (`ferrisma-libavif`, `ferrisma-libaom`,
`ferrisma-dav1d`, `ferrisma-libavif-sharpyuv`) build as `rlib` only by default.
`ferrisma-libavif` has only a Rust interface since 2026-12-26. The other three
export internal C symbols with a `ferrisma_` prefix (`export_name` /
`link_name`), so downstream binaries linking system C `libaom`, `libdav1d`, or
`libsharpyuv` do not collide; their unprefixed C ABI exports and
`staticlib`/`cdylib` artifacts are opt-in via `--features c-abi` and
`cargo rustc --crate-type ...` for C harnesses, oracles, and fuzzers (issue
#497, libavif-rs ADR 0059).
Shared development does not grant publication authority or relicense imported
source. The root license screen still covers the engine's reachable dependency
graph; codec notice and provenance checks remain separate.

The four original codec repositories have been retired and their issues migrated.
Development and issue tracking continue in Ferrisma; retained import metadata and
Git history document the source revisions.
