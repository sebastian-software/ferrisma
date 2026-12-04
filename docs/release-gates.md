# Release gates

Ferrisma publishes 0.x previews while the first stable release is under
validation. The [public contract](adr/0040-stable-public-contract-and-compatibility-policy.md)
defines the preview API and the review required before freezing it for 1.0.

## Verify a release candidate

- [ADR-0041](adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md)
  defines the 1.0 codec equivalence rule. Follow the [quality gate guide](quality-gate.md)
  for the platform-specific checks and the evidence already recorded.
- [Validation](validation.md#pull-requests-and-deeper-evidence) explains when to
  run the Nightly and Deep tiers against the candidate. Keep results tied to
  the candidate revision.
- [License review](license-audit.md#release-prerequisites) and the
  [maintainer's publication procedure](publishing.md#release-procedure-for-the-maintainer)
  cover the package chain, the artifact checks, and NOTICE bundles for the
  release commit and targets.

The original [M1](https://github.com/sebastian-software/ferrisma/issues/8)
and [1.0](https://github.com/sebastian-software/ferrisma/issues/196) umbrellas
record where their remaining work moved. Follow the open
[API review](https://github.com/sebastian-software/ferrisma/issues/271) and
[publication issue](https://github.com/sebastian-software/ferrisma/issues/137)
for those deliverables. The [performance tracker](https://github.com/sebastian-software/ferrisma/issues/51)
owns broader performance work. [ADR-0007](adr/0007-correctness-and-performance-evidence.md)
defines how to record measurements, and the [benchmark protocol](benchmarks/M1-protocol.md)
gives the commands.

## Historical evidence

The original [M1 plan](https://github.com/sebastian-software/ferrisma/blob/ca3c3b721b5889edfa06906e180bc39e853771ae/docs/milestones/M1-complete-image-pipeline.md),
[M1 evidence register](https://github.com/sebastian-software/ferrisma/blob/ca3c3b721b5889edfa06906e180bc39e853771ae/docs/milestones/M1-evidence-and-gates.md),
and [M2 plan](https://github.com/sebastian-software/ferrisma/blob/ca3c3b721b5889edfa06906e180bc39e853771ae/docs/milestones/M2-performance-architecture.md)
retain their original scope, results, commands, and links. The dated
[decoder capability audit](https://github.com/sebastian-software/ferrisma/blob/ca3c3b721b5889edfa06906e180bc39e853771ae/docs/research/2026-11-05-decode-scaling-and-encoder-capabilities.md)
supports the historical rationale in [ADR-0023](adr/0023-decode-side-work-and-scaling-policy.md).
The [encoder](research/encoder-experiment/README.md) and
[precision](research/precision-experiment/README.md) experiment sources remain
available for reproducing the recorded results.
