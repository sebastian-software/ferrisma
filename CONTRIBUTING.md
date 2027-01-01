# Contributing to Ferrisma

Ferrisma develops a pre-1.0 Rust image pipeline, a feature-gated CLI, and its
codec ports in one workspace, with published `0.x` previews on crates.io. Start
with [current status](docs/status.md) and the
[documentation guide](docs/README.md) to identify the component and its open
gates. Public-contract stability tiers are defined in
[ADR-0040](docs/adr/0040-stable-public-contract-and-compatibility-policy.md)
and bind from `1.0.0`; implementation does not by itself satisfy release gates
or promote an experimental interface to stable.

## Working agreements

- Write **US English** throughout the project.
- Use **Conventional Commits**, such as `docs(adr): clarify region dependencies` or `feat(core): introduce surface metadata`.
- Prefer small, independently reviewable changes with explicit correctness criteria.
- Keep core logic in safe Rust. Treat decoder and GPU adapter safety boundaries independently and document them.
- Never add a dependency solely because it is popular or appears in a benchmark. Explain why the interface is needed and what can be substituted later.

## Living ADRs

Before material changes to graph semantics, memory ownership, decoder contracts, scheduling, pixel layouts, or backend selection:

1. Open the related ADR or create a new one from [the template](docs/adr/TEMPLATE.md).
2. Describe the actual problem and evidence; separate observations from assumptions.
3. Mark committed ADRs `Accepted`, `Superseded`, or `Rejected` per [the ADR index](docs/adr/README.md#lifecycle) (owner decision, 2026-11-26: `Proposed` and `Experimental` are no longer used for committed ADRs; state unimplemented parts explicitly and record genuinely open owner questions in an "Open questions" section).
4. Update `Last reviewed` and any `Review when` triggers; document alternatives and consequences.
5. Preserve a short amendment log for substantive changes and cross-link superseding ADRs.

These documents are **living** but not context-free: do not replace a decision's reasoning without explaining why it changed. Describing a future design in an ADR does not by itself turn it into a public API commitment.

## Validation

Run these from the repository root. Default Cargo members are the engine and
kernels; every engine feature, including AVIF and `cli`, builds on stable
Rust 1.99 or later (the pinned nightly in `rust-toolchain.toml` is for
development formatting, sanitizers, and fuzzing). See [codec setup](docs/codecs.md#setup)
for upstream references, stable/MSRV verification, and native build
prerequisites.

```sh
cargo fmt --all --check
cargo test --no-default-features --all-targets
cargo test --no-default-features --doc
cargo clippy --no-default-features --all-targets -- -D warnings
cargo test --no-default-features --features portable --all-targets
cargo test --all-targets
cargo test --doc
cargo clippy --all-targets --no-deps -- -D warnings

# Current engine adapters, ICC, and CLI (stable Rust 1.99+; requires a supported native target for AVIF).
cargo test -p ferrisma -p ferrisma-kernels --all-targets --all-features
cargo test --doc -p ferrisma -p ferrisma-kernels --all-features
cargo clippy -p ferrisma -p ferrisma-kernels --all-targets --all-features --no-deps -- -D warnings
```

Do not run `--all-features` over the entire workspace. Test adapters and
ports through their [scoped component checks](docs/codecs.md#checks).
The current AVIF reader and encoder share the same port and can link together;
AVIF input and output require a supported native target. The engine's minimum
is Rust 1.99 for every feature; CI's `minimum-rust` job builds and tests the
`cli` feature set at exactly `1.99.0`, and each codec port is checked at its
own `rust-version` ([minimum Rust versions](docs/supported-matrix.md#minimum-rust-versions)).
Scoped PR checks provide the ordinary feedback loop; the
[validation guide](docs/validation.md) explains when live oracle and manual
acceptance evidence is required.

Benchmarks should report the operation, input dimensions and format, hardware, decoder/encoder versions, quality settings, warmup, repetitions, latency distribution, throughput, total allocated bytes, and peak resident memory where possible. Compare equivalent image quality; log planner decisions and intermediate materializations. Performance comparisons must not exclude decoding or encoding unless explicitly labeled as *transform-only*. Use the [quality protocol](docs/benchmarks/M1-protocol.md) and existing benchmark records.

## Project boundaries

Changes to release automation, external APIs, bindings, C FFI, GPU execution,
or public compatibility guarantees require an architectural decision. Existing
`0.x` previews and experimental APIs do not grant `1.0` stability guarantees
([ADR-0040](docs/adr/0040-stable-public-contract-and-compatibility-policy.md)).
The engine and the workspace crates it needs ship as `0.x` previews on
crates.io through Release Please and
[`.github/workflows/publish.yml`](.github/workflows/publish.yml), which lists
them (see [publishing](docs/publishing.md)), while internal adapters, tooling,
and fuzz packages stay `publish = false`, the `0.0.0` npm package remains a name
reservation, and `1.0.0` stays reserved until the
[ADR-0041](docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md)
quality gates pass. Project dual-licensing is accepted in
[ADR-0010](docs/adr/0010-dual-licensing.md).

## License of contributions

Unless explicitly stated otherwise, contributions intentionally submitted to Ferrisma are licensed under **MIT OR Apache-2.0**, at the recipient's option. Only submit code and assets you have the right to license on those terms. Third-party libraries and copied code must undergo a separate license, attribution, and patent-obligation review before inclusion; the project's license does not relicense its dependencies.

## Codec changes

Follow [the shared codec development guide](docs/codecs.md). Use one branch for a codec change and its Ferrisma integration. Keep the codec-local porting and oracle contracts, and run its scoped fast loop, for example `cargo xtask codecs --codec webp --stage pr`.

## Website and documentation changes

The [Ardo website](homepage/README.md) uses the shared Ferramenta theme. Edit
technical guides in their repository Markdown sources; the site generates its
guide and codec routes from those files. Do not edit generated route copies.
The website's pnpm checks are independent of Cargo and live codec oracles.
See [ADR-0028](docs/adr/0028-ardo-documentation-site.md) for content ownership.
