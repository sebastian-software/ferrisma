# Use Rust AOM as the mandatory root codec

Status: Accepted (finalized 2026-11-26 as a living record, owner decision)

> **2026-12-24: superseded in part.** The separately scoped optional engines named below are removed, see [ADR 0007](0007-optional-codec-boundaries.md). Native libvmaf left with [ADR 0057](0057-translate-libaom-without-vmaf-tuning.md).

Use the portable `libavif-aom` workspace crate in every normal libavif Rust
build. Complete original native Linux x86-64 and macOS ARM64 Release suites,
focused Debug checks, and the finite subject/oracle correspondence review
satisfy the standalone prerequisites from ADR 0048. Remove the temporary
`port-aom-candidate` feature and production system-AOM discovery so the default
build cannot silently use the original implementation.

Keep original C AOM builds as independent validation references, with the
declared `-ffp-contract=off` numerical contract. Retain native libvmaf and the
separately scoped optional engines. Publish the default change only after
final root Release, supported-feature, focused Debug, ASan, consumer/runtime
ownership, and strict AVIF/explicit-AOM-decoder PNG parity checks pass.
