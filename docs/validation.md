# Validation

Ferrisma uses scoped pull request checks and deeper reference suites. The
[codec guide](codecs.md) owns setup and commands. [ADR-0027](adr/0027-tiered-validation-and-rust-test-orchestration.md)
records the check policy. See [release gates](release-gates.md) for what a
release candidate needs.

## Local checks

From the repository root, the default members are the engine and kernels
(`default = ["full"]` enables all built-in formats and ICC; pass
`--no-default-features` to test the codec-free core or
`--no-default-features --features portable` for the non-AVIF bundle):

```sh
cargo fmt --all --check
cargo xtask assembly
cargo xtask unsafe-kernels
cargo test --no-default-features --all-targets
cargo test --no-default-features --doc
cargo clippy --no-default-features --all-targets -- -D warnings
cargo test --no-default-features --features portable --all-targets
cargo test --all-targets
cargo test --doc
cargo clippy --all-targets --no-deps -- -D warnings

# Full engine feature set (codec adapters, ICC, and CLI; requires a supported native target).
cargo test -p ferrisma -p ferrisma-kernels --all-targets --all-features
cargo test --doc -p ferrisma -p ferrisma-kernels --all-features
cargo clippy -p ferrisma -p ferrisma-kernels --all-targets --all-features --no-deps -- -D warnings

cargo xtask codecs --codec webp --stage pr
```

The codec example needs the pinned references and toolchains described in the
[setup guide](codecs.md#setup). Select `jpeg`, `webp`, `jxl`, or `avif` for the
component under change. For `avif`, `--stage static` and `--stage pr` verify
upstream provenance (`cargo xtask provenance`), the license inventory, port tool
unit tests, and the `cargo xtask aom-unsafe` safety ratchet (accepting
`--base <rev>` to compare against a base commit; the legacy C2Rust replay lock
was retired under `#627`, see [libavif-rs ADR 0059](../codecs/libavif-rs/docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)).
The PR stage checks retained fixtures and provenance. For `avif`, it also builds
the original libavif, dav1d, and libaom and compares random cases with them
(package `oracle`); it builds no other live C/C++ oracle. Do not run `--all-features` across the
entire workspace; use scoped package checks for the engine, adapters, and
[codec components](codecs.md#checks). The workspace AVIF reader and encoder
share the same port and can link together
([ADR-0031](adr/0031-workspace-libavif-input-experiment.md)); AVIF input and
output require a supported native target.

## Pull requests and deeper evidence

The [PR workflow](../.github/workflows/ci.yml) runs `cargo xtask assembly`
(ADR-0044) and `cargo xtask unsafe-kernels` (ADR-0020; keeps
`crates/ferrisma-kernels/README.md` and [unsafe-review.md](unsafe-review.md)
in sync with `crates/ferrisma-kernels/src/` and checks the engine's
`#![forbid(unsafe_code)]`) on every event, selects affected components, and
fails closed when it cannot determine the scope. Common configuration changes
fan out; root documentation and website changes skip heavy tests. Codec-local
documentation can still select component checks. Its native Linux checks
cover x86-64 and ARM where supported. A green scoped run does not establish all
codec or release gates.

The `responsive` job tests the [responsive worker](../crates/ferrisma-responsive/README.md)
and the [Node binding](../bindings/node/README.md) on Linux x86-64: the worker's
Rust tests with and without AVIF, the Node and Vite suites against that worker,
and the binding's Rust unit tests. It runs for engine changes too. A change to
only `crates/ferrisma-responsive/` or `bindings/node/` selects this job alone;
[`node-prebuilds.yml`](../.github/workflows/node-prebuilds.yml) builds and
smoke-tests the addon on its six targets when `bindings/node/` changes.

The [central nightly](../.github/workflows/nightly.yml) and manually selected
branch runs exercise deeper source, oracle, sanitizer and platform checks,
including the RustSec advisory and yank gate (`advisory-audit`, running
`cargo audit --deny warnings`) and the exhaustive 2^24 ICC channel-table bound
test (`icc-exhaustive`).
Since 2026-11-17 the checks run in three tiers ([ADR-0027](adr/0027-tiered-validation-and-rust-test-orchestration.md)):
pull requests (at most 15 minutes per job, blocks the merge), the nightly
(daily, at most 60 minutes per job; long oracle stages run in disjoint
partitions, checked for completeness), and the
[deep tier](../.github/workflows/deep.yml) (Sunday and before every release
candidate; only what the nightly does not run: JXL's photograph-scale and
runner gates on Linux plus NEON photograph gates on Linux ARM64 and macOS,
with the full macOS scalar/sanitized/audit matrices opt-in via `macos_full`,
[JXL's Rust sanitizers, Miri, cross-target C ABI matrix, and direct fuzz smoke](../.github/workflows/jxl-sanitizers.yml)
in `full` mode, AVIF's complete Linux libaom compile run with the independent
C oracles, fault sweeps and ABI layouts, [AVIF's extended sanitizers including MSan](../.github/workflows/avif-sanitizers.yml)
in `full` mode, and the M1 fuzz campaign). The nightly also compares `avif::safe`
with the original libavif, `ferrisma-dav1d` with the original dav1d, and
`ferrisma-libaom` with the original libaom, on random inputs, once normally and
once under AddressSanitizer (job `oracle` in
[`nightly-avif.yml`](../.github/workflows/nightly-avif.yml)).
The two codec sanitizer workflows are invoked
through [`nightly-family.yml`](../.github/workflows/nightly-family.yml) when
`tier: deep` rather than running on standalone Sunday crons, so both D5 issue
reporting and the release gate cover them; they also run path-scoped on pull
requests touching their port sources (with bounded `smoke` mode
and AVIF's `linux-msan-deep` job reserved for deep and manual dispatch runs)
and retain `workflow_dispatch` for targeted debugging.
The nightly and the deep
tier block a release, not an ordinary PR merge; a scheduled run opens or
updates one issue per failed job (`Nightly: <job> failed`,
`Deep: <job> failed`). Release enforcement is automated by
[`scripts/release/verify-release-validation.mjs`](../scripts/release/verify-release-validation.mjs):
[CI](../.github/workflows/ci.yml) fails `release-please--*` pull requests and
[`publish.yml`](../.github/workflows/publish.yml) blocks tagging and crates.io
publication unless full Nightly and Deep runs both passed on the same commit
(either the release commit itself or, for metadata-only Release Please bumps,
its pre-release `main` parent commit) with no newer failing or in-progress
run.
The AOM original-consumer and recovery workflows remain
manual. Changes to oracle pins, goldens, unsafe ABI, SIMD or floating-point
semantics require the relevant deep branch run or equivalent recorded native
evidence before acceptance. A missing required live oracle is an error, not a
skipped comparison. Nightly failures block release; do not silently refresh a
golden to make a test pass.
