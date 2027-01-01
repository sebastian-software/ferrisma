# Codec development in the shared workspace

Ferrisma, its own codecs and adapters, and the four codec ports share one Cargo workspace,
lockfile, development toolchain, and repository. [ADR-0026](adr/0026-codecs-in-one-repository-and-workspace.md)
owns the consolidation decision. Importing a port does not select it as a pipeline
backend or approve publication; [ADR-0025](adr/0025-codec-selection-reference-conformance-and-image-scope.md)
and the M1 acceptance gates still apply. For the current pipeline, see [status](status.md); for navigation, see the [documentation guide](README.md).

| Component | Package | Local source |
| --- | --- | --- |
| Engine | `ferrisma` | repository root |
| SIMD kernels | `ferrisma-kernels` | `crates/ferrisma-kernels` |
| Shared SIMD load/store helpers | `ferrisma-simd` | `crates/ferrisma-simd` |
| PNG decoder and encoder | `ferrisma-png` | `crates/ferrisma-png` |
| JPEG encoder | `ferrisma-jpeg-enc` | `crates/ferrisma-jpeg-enc` |
| Shared SharpYUV conversion | `ferrisma-sharpyuv` | `crates/libsharpyuv-core` |
| AVIF encoder compatibility adapter | `ferrisma-avif-adapter` | `crates/ferrisma-libavif` |
| AVIF input adapter | `ferrisma-avif-read` | `crates/ferrisma-avif-read` |
| AVIF output boundary | `ferrisma-avif-write` | `crates/ferrisma-avif-write` |
| JPEG XL input adapter (default reader) | `ferrisma-jxl-decoder` | `crates/ferrisma-jxl-decoder` |
| JPEG XL output adapter | `ferrisma-jxl-encoder` | `crates/ferrisma-jxl-encoder` |
| Responsive image renditions | `ferrisma-responsive` | `crates/ferrisma-responsive` |
| JPEG | `ferrisma-libjpeg-turbo` | `codecs/libjpeg-turbo-rs` |
| WebP | `ferrisma-libwebp` | `codecs/libwebp-rs` |
| JPEG XL | `ferrisma-libjxl` | `codecs/libjxl-rs` |
| Tooling | `ferrisma-xtask` (invoked as `cargo xtask`) | `tools/xtask` |
| Tooling | `ferrisma-unsafe-ratchet` (invoked as `cargo xtask aom-unsafe`) | `tools/unsafe-ratchet` |
| Test helpers | `ferrisma-testkit` | `crates/ferrisma-testkit` |
| AVIF, AOM, dav1d | `ferrisma-libavif`, `ferrisma-libaom`, `ferrisma-dav1d`, `ferrisma-dav1d-kernels` | `codecs/libavif-rs` |
| AVIF comparison with the C originals | `ferrisma-libavif-oracle` | `codecs/libavif-rs/oracle` |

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
feature reaches the libavif/AOM port and requires one of its
[native targets](supported-matrix.md#native-targets). The handwritten ports declare and check their own lower
floors: `ferrisma-libjxl` 1.94, `ferrisma-libjpeg-turbo` 1.93, `ferrisma-libwebp` 1.95
([minimum Rust versions](supported-matrix.md#minimum-rust-versions)).

Engine Clippy selects `ferrisma` and `ferrisma-kernels` with `--no-deps` when
codec features are enabled. Once the ports are local dependencies, this prevents
the pinned AVIF nightly from also linting the loops they took over from C.
The component checks below still lint each port strictly with its supported
stable Clippy. See [contributing](../CONTRIBUTING.md) for the full command.

## Checks

Root default members are the engine and kernels. This keeps the ordinary
contributor loop bounded. All members participate
in `cargo check --workspace --all-targets` on the AVIF port's supported native
hosts.

```sh
cargo fmt --all --check
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo xtask codecs --codec webp --stage pr
# Deep local differential checks, when needed:
cargo xtask codecs --codec webp --stage oracle
cargo test -p ferrisma-avif-adapter --release --all-features
```

The `pr` stage is the contributor fast loop for one codec. On JPEG, WebP,
and JXL it initializes no references itself: the setup above supplies pinned
upstream sources for the existing static provenance and MSRV checks, then Rust
runs checked tests against retained fixtures. These checks do not build a live
C/C++ oracle. AVIF also checks its tracked provenance and retained AOM goldens,
and compares libavif with the original. The shared runner preserves component oracle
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
`-p ferrisma -p ferrisma-kernels`. No codec has a Cargo configuration of its own: its
gate builds with the code generation the engine ships. Run JXL's
reference-sensitive checks through its script or from its directory. Rust artifacts live in the root `target/`; C/C++ reference outputs
stay local to each codec. The SIMD kernels of libaom and dav1d and
libaom's integration tests are excluded from rustfmt. The shared SharpYUV core supplies
one safe conversion loop to WebP and AVIF
([ADR-0033](adr/0033-shared-sharpyuv-conversion-core.md)). The pinned C oracle
remains independent of it.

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

Licenses and codec acceptance gates remain independent; all published packages
share one version. Internal production dependencies use `path` and a compatible
`version`, as crates.io requires. The codec ports are published with the engine;
[publishing](publishing.md) describes the chain and the packages that stay
`publish = false`.
The former C ABI test crates for JPEG XL (`ferrisma-libjxl-abi`) and WebP
(`ferrisma-libwebp-abi`, WebP
[ADR 0004](../codecs/libwebp-rs/docs/adr/0004-c-abi-boundary.md)) were both
retired on 2026-12-29 in issue #743 in favor of pure-Rust conformance and
oracle tests.
The three published AVIF crates (`ferrisma-libavif`, `ferrisma-libaom`,
`ferrisma-dav1d`) build as `rlib` only and expose Rust-only interfaces with
zero exported C symbols (`ferrisma-libavif` since 2026-12-26, `ferrisma-dav1d`
since 2026-12-27, and `ferrisma-libaom` since 2026-12-30; issues #497, #742,
#743, libavif-rs ADR 0059), so downstream binaries linking system C `libavif`,
`libaom`, or `libdav1d` do not collide.
Shared development does not grant publication authority or relicense imported
source. The root license screen still covers the engine's reachable dependency
graph; codec notice and provenance checks remain separate.

The four original codec repositories have been retired and their issues migrated.
Development and issue tracking continue in Ferrisma; retained import metadata and
Git history document the source revisions.
