# Documentation guide

Start with the [project overview](../README.md) and
[current status](status.md). Ferrisma contains an experimental image engine,
its CPU kernels, its own PNG codec and JPEG encoder, and four codec ports in
one workspace.
This guide separates today's usable paths from design decisions and recorded
experiments.

## Find the right document

| I want to… | Start here |
| --- | --- |
| Understand what is included and what works today | [Current status](status.md): components, actual engine backends, and remaining gates; [supported matrix](supported-matrix.md): accepted and rejected inputs, outputs, backends, features, and toolchains |
| Try the CLI or contribute a change | [Getting started](getting-started.md), [contributor guide](../CONTRIBUTING.md), then [codec development](codecs.md) for workspace setup and scoped checks |
| Understand the pipeline and its constraints | [Architecture](architecture.md), [codec architecture and backend selection](codec-architecture.md), and [color contract](design/color-management-contract.md) |
| See what must happen before a release | [Release gates](release-gates.md) links the 1.0 decision, validation guide, license checks, and publication procedure. |
| Follow priorities and performance work | [API review](https://github.com/sebastian-software/ferrisma/issues/271), [publication](https://github.com/sebastian-software/ferrisma/issues/137), [performance architecture](https://github.com/sebastian-software/ferrisma/issues/51), and the [open issue queue](https://github.com/sebastian-software/ferrisma/issues) |
| Understand why a decision was made | [Engine ADR index](adr/README.md); Proposed and Experimental decisions do not imply completed features |
| Work on a codec or inspect its coverage | The component guides below, plus [shared verification and provenance](codecs.md) |
| Assess measured quality or performance | [M1 benchmark protocol](benchmarks/M1-protocol.md), [M2 baseline](benchmarks/M2-baseline.md) (its numbers are rav1e-only), [Sharp comparison](benchmarks/M2-sharp-comparison.md) (rav1e-only), [batch benchmark suite vs. Sharp](benchmarks/batch-sharp-suite.md), and [AVIF backend comparison](benchmarks/M2-libavif-backend.md) |
| Reproduce corpus and comparison checks | [Corpus inventory and harness](benchmarks/corpus-and-comparison.md), [quality and large-region smoke](benchmarks/M2-corpus-smoke-2026-11-11.md), [current encoder procedure](benchmarks/encoder-adoption.md), and [2026-11-11 encoder smoke](benchmarks/M2-encoder-smoke-2026-11-11.md) |
| Review safety and distribution boundaries | [Fuzzing](fuzzing.md), [license audit](license-audit.md), [unsafe boundary review](unsafe-review.md), and each codec's own notices and safety policy |
| Check triaged external upstream defects | [Upstream defect register](upstream-defects.md): verified reproducers, pinned-version status, and Ferrisma mitigations for `libwebp`, `jxl-oxide`/`jxl-image`/`jxl-color`, and `moxcms` |
| Depend on Ferrisma or plan a release | [Compatibility and stability](compatibility.md), [crates.io publishing chain](publishing.md), [release automation](release-automation.md), and the [consumer example](../examples/consumer.rs) |

## Component guides

| Component | Entry point | Detailed contracts |
| --- | --- | --- |
| JPEG | [Port overview](../codecs/libjpeg-turbo-rs/README.md) | [JPEG ADRs](../codecs/libjpeg-turbo-rs/docs/adr/README.md) |
| WebP | [Port overview](../codecs/libwebp-rs/README.md) | [Porting rules](../codecs/libwebp-rs/docs/PORTING.md), [provenance](../codecs/libwebp-rs/docs/PROVENANCE.md), [ADRs](../codecs/libwebp-rs/docs/adr/README.md) |
| JPEG XL | [Port overview](../codecs/libjxl-rs/README.md) | [Porting rules](../codecs/libjxl-rs/docs/PORTING.md), [provenance](../codecs/libjxl-rs/docs/PROVENANCE.md), [ADRs](../codecs/libjxl-rs/docs/adr/README.md) |
| AVIF and its codec dependencies | [Port overview](../codecs/libavif-rs/README.md) | [Porting rules](../codecs/libavif-rs/docs/PORTING.md), [native licenses](../codecs/libavif-rs/docs/NATIVE-LICENSES.md), [ADRs](../codecs/libavif-rs/docs/adr/) |
| PNG | [Crate overview](../crates/ferrisma-png/README.md) | [ADR-0050](adr/0050-png-codec-and-input-output.md) |
| JPEG encoder | [Crate overview](../crates/ferrisma-jpeg-enc/README.md) | [ADR-0053](adr/0053-jpeg-output-and-ferrisma-jpeg-enc.md) |
| Ferrisma's optional libavif encoder adapter | [Adapter guide](../crates/ferrisma-libavif/README.md) | [ADR-0024](adr/0024-pluggable-encoders-and-libavif-rs-backend.md) |
| CPU kernels | [Source and API contracts](../crates/ferrisma-kernels/src/lib.rs) | [ADR-0020](adr/0020-kernel-crate-and-isa-dispatch.md) and [precision policy](adr/0021-working-precision-policy.md) |

## Decisions and historical evidence

The engine's [ADRs](adr/README.md) own architectural policy. Codec-local ADRs
retain each port's scope, oracle, provenance, and unsafe-boundary contracts.
[ADR-0026](adr/0026-codecs-in-one-repository-and-workspace.md) changes repository
and workspace placement; [ADR-0027](adr/0027-tiered-validation-and-rust-test-orchestration.md)
changes validation cadence. Neither erases those codec contracts.

The early Gray8 ([ADR-0003](adr/0003-demand-driven-regions.md),
[ADR-0008](adr/0008-initial-vertical-slice.md)),
borrowed planar ([ADR-0011](adr/0011-borrowed-planar-surface-contract.md)),
decoder ([ADR-0012](adr/0012-codec-source-contract.md)),
encoded-sample resize ([ADR-0013](adr/0013-sample-domain-resize.md)), and
linear-sRGB ([ADR-0014](adr/0014-linear-srgb-straight-alpha.md)) experiments
are recorded in their ADRs, which say how each contract was tested. Their
narrow scopes do not describe the complete current pipeline. Likewise, dated research and benchmark records describe the code,
dependencies, and hardware they measured. Start from [current status](status.md)
when deciding what is available now.

Keep new claims in the document that owns them: status in the status overview,
commands in contributor and component guides, measurements in dated evidence
records, and decisions in ADRs. Track unfinished delivery in GitHub Issues.
The [release gates guide](release-gates.md#historical-evidence) links the
original milestone plans and cited measurements at their archived revision.
