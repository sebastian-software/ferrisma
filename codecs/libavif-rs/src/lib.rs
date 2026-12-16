//! Mechanical libavif translation with an idiomatic safe Rust wrapper in
//! [`safe`]. The C-ABI modules follow the original C headers and caller
//! obligations: pointers, allocation ownership, and callbacks retain the
//! source contract, and their exported functions are `unsafe`. Use [`safe`]
//! for RAII ownership, lifetime-checked I/O, and typed errors.
//!
//! This translation targets macOS on AArch64 and, through generated native
//! profiles, GNU Linux on x86-64 for the feature sets with production evidence.
//! Other targets require regeneration and independent ABI and behavioral
//! validation.

#![cfg_attr(libavif_rs_asan, feature(sanitize))]
// Generated identifiers and temporaries intentionally match the C source.
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals)]
#![allow(
    dead_code,
    unreachable_code,
    unused_assignments,
    unused_labels,
    unused_mut,
    unused_variables,
    unused_parens,
    unused_must_use,
    unused_unsafe,
    clashing_extern_declarations,
    clippy::all
)]

#[cfg(not(any(feature = "codec-aom-encode", feature = "codec-aom-decode")))]
compile_error!("ferrisma-libavif requires at least one of the `codec-aom-encode` or `codec-aom-decode` features");

#[cfg(not(any(
    all(target_os = "macos", target_arch = "aarch64"),
    all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"),
)))]
compile_error!("This generated configuration is validated only for aarch64-apple-darwin and x86_64-unknown-linux-gnu");

// Retain source-corresponding workspace dependency symbols in all artifacts.
extern crate sharpyuv as _;
extern crate dav1d as _;
extern crate aom as _;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
include!("modules.rs");

// GNU Linux compiles the generated profile of its identical original C build.
#[cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]
include!("linux_profiles.rs");

#[warn(
    unreachable_code,
    unused_labels,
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
pub mod safe;
