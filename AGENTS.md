# Working on Ferrisma

Ferrisma is a **pre-1.0** Rust image pipeline and shared codec workspace with published `0.x` crates.io previews, a feature-gated CLI, and documented public-contract stability tiers ([ADR-0040](docs/adr/0040-stable-public-contract-and-compatibility-policy.md), binding from `1.0.0`). Design stays ahead of the public surface: do not turn an unimplemented or speculative ADR idea into a public API or dependency merely because it is described in an ADR.

## Non-negotiable conventions

- **US English** for source code, comments, documentation, ADRs, tests, commit messages, and issues.
- **Conventional Commits** for commit messages.
- Read [README.md](README.md), [docs/architecture.md](docs/architecture.md), and [docs/adr/README.md](docs/adr/README.md) before implementation.
- Edit `README.md.src` for root README changes. Run `mise install --locked`
  once and `mise run readme:write` to regenerate the README.
- Keep architecture decisions **living**: update the ADR and its evidence and review date when design changes. Record replacements and supersessions explicitly; do not silently rewrite historical rationale.
- Prefer narrow abstractions supported by a realistic end-to-end use case to speculative extensibility.
- No `unsafe` in the engine crate. If a future codec or platform adapter needs `unsafe` or FFI, isolate and audit that boundary; do not imply that the entire dependency graph is memory-safe.
- **No assembly** ([ADR-0044](docs/adr/0044-no-assembly-acceleration-through-rust-intrinsics.md), owner decision 2026-11-15): no `asm!`, `global_asm!`, `naked_asm!`, or assembly source in any package, and never link an original's assembly. Accelerate only with `core::arch` intrinsics and narrowly bounded `unsafe`. A kernel that exists only as assembly in an original runs on the translated scalar path until it is rebuilt with intrinsics and proven bit-identical with the original's SIMD build. No assembly site remains in the workspace; `tools/xtask/assembly-allowlist.txt` is empty and must stay so. `cargo xtask assembly` fails on any site outside `codecs/*/upstream/` and on any stale allowlist entry.
- Read the [release gates](docs/release-gates.md) before expanding pipeline scope. Preserve the supported-input and codec-license requirements owned by the linked ADRs and review guides.
- No unmeasured performance claims. Establish correctness and a scalar/reference path before hand-written SIMD or GPU specialization.
- Never optimize only for historical JPEG compatibility at the expense of modern formats; do not claim partial decoding is supported unless the *specific decoder implementation* exposes it.
- Keep output semantics explicit: crop coordinates, orientation, bit depth, color space, transfer function, chroma siting, alpha handling, precision and filtering all matter.
- Codec color metadata must describe the **emitted samples**. ICC header inspection alone is not a color transform; never auto-prioritize ICC versus CICP or reinterpret P3/PQ/HLG as sRGB. See [ADR-0015](docs/adr/0015-typed-output-color-signals.md). In particular, [ADR-0011](docs/adr/0011-borrowed-planar-surface-contract.md) keeps direct borrowed-plane views strictly even-origin crop-only (never silently shifting chroma phase), while [ADR-0046](docs/adr/0046-chroma-aware-native-avif-yuv-pipeline.md) defines the opt-in chroma-aware native AVIF YUV crop and planar resize path (`src/native_yuv.rs`, `NativeYuvPolicy::GammaDomainStrict` / `GammaDomainOrFallback`).
- The plan must make materializations and CPU/GPU transfers observable.
- **v1.0 quality gate** ([ADR-0041](docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md)): a port's scalar path must be bit-identical to the original's scalar build, and its SIMD path to the original's SIMD build at the same level (NEON; AVX2 and the lower x86 levels), per target. Only NaN payloads are exempt. AVX-512, SVE and DotProd/I8MM stay off by default. Never refresh an expected output, golden, tolerance or oracle pin to pass it.
- **No silent loss** ([ADR-0042](docs/adr/0042-no-silent-loss-refuse-or-report.md)): a successful result either carries a part of the input into the output or names it as discarded in the processing report; anything that would make the picture wrong is refused with a typed reason. Never replace a codec or CMS error by a fallback, and never report it under a kind that misstates it. A change that adds an input feature, format, reader or output updates the [silent-drops inventory](docs/silent-drops-audit-2026-11-15.md) and its tests.
- **Formats behave alike** ([ADR-0043](docs/adr/0043-formats-behave-alike.md)): the same property of an image (alpha association, gray or color layout, depth, orientation, color signaling, metadata) gets the same outcome, the same conversion and the same error kind, reason and report entry in every format that can carry it. A difference needs a reason in the format or its standard, written into the [supported matrix](docs/supported-matrix.md). Encoder controls are the exception: each output keeps its encoder's own scales.
- **Validation is local first:** AArch64 natively and x86-64 under Rosetta 2 (`--target x86_64-apple-darwin`, `ROSETTA_ADVERTISE_AVX=1`), plus one hosted Linux x86-64 run per release candidate. Performance is reported against the original in three columns and is not a release gate. See [the quality gate guide](docs/quality-gate.md).

## Local checks

```sh
cargo fmt --all --check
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
```

## Before expanding scope

Add or amend an ADR with its problem, alternatives, evidence, trade-offs and re-evaluation trigger. For any optimization, include a reproducible benchmark, peak-memory observation, and image-quality/correctness checks. Update the ADR index and architecture sketch accordingly.

## Shared codec workspace

- Read [codec development](docs/codecs.md) and [ADR-0026](docs/adr/0026-codecs-in-one-repository-and-workspace.md) and [ADR-0027](docs/adr/0027-tiered-validation-and-rust-test-orchestration.md) before changing workspace configuration or imported ports.
- Root default members are the engine and kernels. Run component verification through `cargo xtask codecs`; preserve each port's scoped oracle and provenance gates.
- Do not run `--all-features` across the entire workspace. Use scoped package checks for the engine and adapters. AVIF input and the encoder share the workspace port and can link together ([ADR-0031](docs/adr/0031-workspace-libavif-input-experiment.md)); every engine feature—including AVIF and `cli`—builds on stable Rust 1.99+ (the pinned nightly in `rust-toolchain.toml` is development-only for rustfmt, sanitizers, and fuzzing), while the native AVIF target requirement (macOS ARM64, GNU Linux x86-64/ARM64, Linux musl x86-64/ARM64, and Windows x86-64 MSVC) still applies.
- The AVIF sources (libaom, dav1d, libavif) are owned Rust code (owner decision 2026-12-18, issue #627, libavif-rs [ADR 0059](codecs/libavif-rs/docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)): the C2Rust tool-only replay lock is retired and all three crates expose Rust-only interfaces with zero exported C symbols (issues #742, #743); changes are maintained directly in Rust and gated by pinned upstream provenance (`cargo xtask provenance`), C-confirmed golden outputs (`tools/check_aom_golden.py`), Argon/dav1d C oracles, random comparisons with the original libavif, dav1d, and libaom (`codecs/libavif-rs/oracle`), sanitizers, symbol isolation (`tests/symbol_isolation.rs`), and the `cargo xtask aom-unsafe` safety ratchet. Root profiles preserve its existing arithmetic semantics; do not broaden those exceptions.
