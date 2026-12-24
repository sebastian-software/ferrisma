# Use C2Rust and preserve preprocessor configuration explicitly

Status: Accepted (finalized 2026-11-26 as a living record, owner decision)

> **2026-12-24: historical.** The translation is finished. The Rust sources are maintained by hand and the C2Rust tools are removed, see [ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md).

Use C2Rust 0.21.0 with LLVM 16 to translate the library's actual CMake compilation
database. Keep the generated C-shaped Rust and narrowly documented mechanical
compiler fixes; record all translation inputs and fixes in executable tooling.
Because preprocessing selects a concrete feature and host configuration, each
additional configuration requires its own translation and parity evidence.
