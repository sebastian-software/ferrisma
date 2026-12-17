# ferrisma-simd

Minimal, dependency-free SIMD scaffolding shared across Ferrisma and its codec ports ([ADR-0020](../../docs/adr/0020-kernel-crate-and-isa-dispatch.md), issue #552).

## Scope

- **Plain-data traits (`pod`):** sealed `Lane`, `Qword`, `Xmmword`, `Ymmword`, and `Zmmword` marker traits over primitive integer and floating-point types with no padding bytes.
- **Cached raw CPU feature snapshot (`cpu`):** `CpuFeatures::detect()` queries architectural flags once into a `OnceLock`. Each consumer keeps its own dispatch predicate so upstream equivalence (ADR-0041) is preserved.
- **Checked unaligned loads and stores (`x86`, `neon`):** statically sized array wrappers (`x86::array`, `neon::array`) and release-bounds-checked slice wrappers (`x86`, `neon`) over `core::arch` intrinsics.

## Non-goals

- No shared ISA dispatch predicates or level enums (ports intentionally differ in which CPU flags unlock their paths).
- No arithmetic, shuffles, transposes, or port-specific kernel bodies.
- No generated AVIF sources (`codecs/libavif-rs` translated code stays untouched).
- No assembly (`ADR-0044`) and zero third-party dependencies.

## Safety boundary

- `src/pod.rs` and `src/cpu.rs` declare `#![forbid(unsafe_code)]`.
- Every `unsafe` block lives in `src/x86.rs` or `src/neon.rs` (`unsafe_op_in_unsafe_fn`, `clippy::undocumented_unsafe_blocks`, and `clippy::multiple_unsafe_ops_per_block` are denied). In production code, every `unsafe` block wraps a single unaligned pointer load/store intrinsic behind a compile-time array length or a release-enforced `assert!`; the 7 `#[cfg(test)]` blocks invoke `#[target_feature]` test helpers after verifying `CpuFeatures::detect()`.
