# Retain an immutable upstream snapshot and use its original tests

Status: Accepted (finalized 2026-11-26 as a living record, owner decision)

Vendor the complete tracked upstream tree at an exact commit, with a per-file
SHA-256 manifest, and keep its tests, fixtures, headers, and CMake files unchanged.
Build the C implementation as the reference and link the same C/C++ tests and
applications against the Rust implementation through the original C ABI; this
keeps the equivalence oracle independent of the translation.

2026-12-26: Superseded in part. libavif has no C interface any more, so the C/C++
tests of the original no longer run against it. The package `oracle` compares the
Rust interface with the original library instead ([ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)).
The unchanged snapshot stays.
