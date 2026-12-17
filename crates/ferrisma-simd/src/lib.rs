//! Checked unaligned SIMD load/store helpers and cached raw CPU feature
//! snapshots shared across Ferrisma and its codec ports (ADR-0020, #552).
//!
//! This crate intentionally contains **no** arithmetic, **no** shuffles or
//! transposes, and **no** shared ISA dispatch predicates. Each port evaluates
//! its own exact upstream predicate over [`cpu::CpuFeatures`] so bit-identical
//! parity with its ported original (ADR-0041) is never altered.
//!
//! `unsafe` is denied at the crate root and permitted only in `x86` and
//! `neon`, where each production block wraps a single unaligned pointer
//! load/store intrinsic guarded by either a fixed-size array reference or a
//! release-enforced slice length check.

pub mod cpu;
#[cfg(target_arch = "aarch64")]
pub mod neon;
pub mod pod;
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub mod x86;
