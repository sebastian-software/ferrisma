//! Mechanical portable dav1d 1.5.4 translation.
//!
//! # Safety
//! The original headers define pointer validity, alignment, allocation sizes,
//! packet/frame ownership, callback lifetimes, and synchronization requirements.
//! Exported entry points retain those unsafe caller contracts. No safe wrapper
//! or alternative decoder algorithm is introduced by this crate.

#![cfg_attr(libavif_rs_asan, feature(sanitize))]
// Mechanically translated C2Rust units (`include!("modules*.rs")`, ADR 0059 /
// issue #533). Every `clashing_extern_declarations` hit (6 in this crate on
// `aarch64-apple-darwin`) was audited on 2026-12-16 and confirmed to be
// identical C signatures differing only in C2Rust's per-unit module path;
// `improper_ctypes` comes from the zero-sized `platform::Align*` markers.
// Hand-maintained modules (`platform`, `simd`) restore warnings explicitly
// below.
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals)]
#![allow(
    dead_code,
    unused_assignments,
    unused_mut,
    unused_variables,
    unused_parens,
    unused_must_use,
    unused_unsafe,
    improper_ctypes,
    useless_ptr_null_checks,
    static_mut_refs,
    unpredictable_function_pointer_comparisons,
    clashing_extern_declarations
)]

#[cfg(not(any(
    all(
        target_os = "macos",
        target_arch = "aarch64",
        target_endian = "little",
        target_pointer_width = "64",
    ),
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        any(target_env = "gnu", target_env = "musl"),
        target_endian = "little",
        target_pointer_width = "64",
    ),
    all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        target_endian = "little",
        target_pointer_width = "64",
    ),
)))]
compile_error!(
    "ferrisma-dav1d supports aarch64-apple-darwin, x86_64/aarch64-unknown-linux-gnu, x86_64/aarch64-unknown-linux-musl, and x86_64-pc-windows-msvc"
);

#[warn(
    unused_variables,
    unused_parens,
    unused_must_use,
    unused_unsafe,
    improper_ctypes,
    useless_ptr_null_checks,
    static_mut_refs,
    unpredictable_function_pointer_comparisons,
    clashing_extern_declarations
)]
mod platform;
/// Neighbor preparation of the intra predictors, shared by both pixel sizes.
#[warn(
    dead_code,
    unused_mut,
    unsafe_op_in_unsafe_fn,
    unused_variables,
    unused_parens,
    unused_must_use,
    unused_unsafe,
    improper_ctypes,
    useless_ptr_null_checks,
    static_mut_refs,
    unpredictable_function_pointer_comparisons,
    clashing_extern_declarations
)]
mod intra_neighbors;
/// SIMD kernels: rebuilt from the original's assembly with intrinsics, or written from the algorithm on
/// `fearless_simd` (CDEF, inverse transforms); ADR 0062.
#[warn(
    unused_variables,
    unused_parens,
    unused_must_use,
    unused_unsafe,
    improper_ctypes,
    useless_ptr_null_checks,
    static_mut_refs,
    unpredictable_function_pointer_comparisons,
    clashing_extern_declarations
)]
pub mod simd;
// One portable owned Rust tree for both Debug and Release across targets
// (issue #627). Debug-only assertions and input validation checks are gated
// on `debug_assertions`; architecture-specific SIMD dispatch is gated on
// `target_arch`.
include!("modules.rs");

pub use common::decoder::*;
pub use common::cpu::dav1d_set_cpu_flags_mask;

extern "C" {
    /// Original sequence-header API implemented by the translated OBU unit.
    ///
    /// # Safety
    /// `out` must be live aligned writable storage. `buffer` must contain `size`
    /// readable bytes. The public record layout is checked against original C;
    /// this declaration gives Rust callers the same public type as the other APIs.
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_dav1d_parse_sequence_header")]
    pub fn dav1d_parse_sequence_header(out: *mut Dav1dSequenceHeader,
                                      buffer: *const u8, size: usize) -> core::ffi::c_int;
}
