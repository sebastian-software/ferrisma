# Validation

Ferrisma uses scoped pull request checks and deeper reference suites. The
[codec guide](codecs.md) owns setup and commands. [ADR-0027](adr/0027-tiered-validation-and-rust-test-orchestration.md)
records the check policy. See [release gates](release-gates.md) for what a
release candidate needs.

## Local checks

From the repository root, the default members are the engine and kernels:

```sh
cargo fmt --all --check
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo xtask codecs --codec webp --stage pr
```

The codec example needs the pinned references and toolchains described in the
[setup guide](codecs.md#setup). Select `jpeg`, `webp`, `jxl`, or `avif` for the
component under change. The PR stage checks retained fixtures and provenance;
it does not build a live C/C++ oracle. Do not use workspace-wide `--all-features`:
the interim AVIF reader and the libavif adapter have conflicting symbols.

## Pull requests and deeper evidence

The [PR workflow](../.github/workflows/ci.yml) selects affected components and
fails closed when it cannot determine the scope. Common configuration changes
fan out; root documentation and website changes skip heavy tests. Codec-local
documentation can still select component checks. Its native Linux checks
cover x86-64 and ARM where supported. A green scoped run does not establish all
codec or release gates.

The [central nightly](../.github/workflows/nightly.yml) and manually selected
branch runs exercise deeper source, oracle, sanitizer and platform checks.
Since 2026-11-17 the checks run in three tiers ([ADR-0027](adr/0027-tiered-validation-and-rust-test-orchestration.md)):
pull requests (at most 15 minutes per job, blocks the merge), the nightly
(daily, at most 60 minutes per job; long oracle stages run in disjoint
partitions, checked for completeness), and the
[deep tier](../.github/workflows/deep.yml) (Sunday and before every release
candidate; only what the nightly does not run: JXL's photograph-scale and
runner gates on Linux plus NEON photograph gates on Linux ARM64 and macOS,
with the full macOS scalar/sanitized/audit matrices opt-in via `macos_full`,
AVIF's complete Linux libaom compile run with the independent C oracles, fault
sweeps and ABI layouts plus extra macOS root feature variants, and the M1 fuzz
campaign).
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
