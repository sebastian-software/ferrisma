# Generate macro test subjects from the original C headers

Status: Accepted (finalized 2026-11-26 as a living record, owner decision)

> **2026-12-24: superseded in part.** Only `OD_DIVU_SMALL` still needs a Rust subject. It is a handwritten export in `crates/aom/src/test_macros.rs`, and `tools/check_aom_macros.py` runs the unchanged original test bodies against it. The C2Rust generation described here is removed, see [ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md).

Translate small C wrappers around reviewed original macro subjects with the
same C2Rust rules and preprocessing profiles as the codec. This keeps the
algorithm in the pinned production header instead of writing a second Rust
implementation for the tests. Keep the generated subjects optional and outside
the 168 production translation units; bind the unchanged original C++ test
bodies to those Rust exports while retaining their native expected-value
calculations and complete registration inventory.
