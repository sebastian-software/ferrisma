//! Mechanical translation of the portable libaom 3.15.2 C archive, configured
//! without VMAF tuning (ADR 0057).
//!
//! # Safety
//! Pointer validity, record/buffer alignment, allocation extent, ownership,
//! callbacks, error state, and thread synchronization follow the original
//! headers in `upstream/aom`. These entry points retain those unsafe caller
//! contracts.
#![cfg_attr(libavif_rs_asan, feature(sanitize))]
// Mechanically translated C2Rust units (`include!("modules.rs")`, ADR 0059 /
// issue #533). Every `clashing_extern_declarations` hit (213 in this crate on
// `aarch64-apple-darwin`) was audited on 2026-12-16 and confirmed to be
// identical C signatures differing only in C2Rust's per-unit module path;
// `improper_ctypes` comes from the zero-sized `platform::Align*` markers;
// `useless_ptr_null_checks` from translated `assert(x && "msg")`.
// Hand-maintained modules (`platform`, `jump`, `simd`) restore warnings
// explicitly below.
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

#[cfg(panic = "abort")]
compile_error!("libaom's mapped nonlocal error handling requires panic=unwind");

#[cfg(not(any(feature = "encode", feature = "decode")))]
compile_error!("ferrisma-libaom requires at least one of the `encode` or `decode` features");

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
    "ferrisma-libaom supports aarch64-apple-darwin, x86_64/aarch64-unknown-linux-gnu, x86_64/aarch64-unknown-linux-musl, and x86_64-pc-windows-msvc"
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
mod jump;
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
pub(crate) mod fast_paths;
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
#[cfg(feature = "port-macro-tests")]
mod test_macros;
// One owned translation for every build profile on both targets (codec ADR
// 0063). Target differences are `cfg(target_arch)` items inside the units;
// Debug-only C code is `cfg(debug_assertions)`.
include!("modules.rs");

/// Raw original API with one nominal Rust representation for public records.
pub mod raw {
    include!("api.rs");
}
