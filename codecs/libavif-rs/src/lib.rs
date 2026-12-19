//! Mechanical libavif translation with an idiomatic safe Rust wrapper in
//! [`safe`]. The C-ABI modules follow the original C headers and caller
//! obligations: pointers, allocation ownership, and callbacks retain the
//! source contract, and their exported functions are `unsafe`. Use [`safe`]
//! for RAII ownership, lifetime-checked I/O, and typed errors.
//!
//! All supported targets compile the same owned Rust tree (`modules.rs`;
//! issue #627). The translated libavif C units use Release (`-DNDEBUG`) C
//! preprocessing across both Debug and Release builds (no C `assert()` calls
//! inside the libavif container units); Rust `debug_assertions` remain active
//! in [`safe`] and in the companion codec crates (`ferrisma-dav1d`,
//! `ferrisma-libaom`, `ferrisma-libavif-sharpyuv`).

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
    "ferrisma-libavif supports aarch64-apple-darwin, x86_64/aarch64-unknown-linux-gnu, x86_64/aarch64-unknown-linux-musl, and x86_64-pc-windows-msvc"
);

// Match build.rs::native_linux(): on Linux only either the self-contained
// workspace codecs (no external engines) or, on 64-bit little-endian GNU Linux
// x86-64, the verified complete optional engine set (libgav1 + rav1e + svt +
// libyuv, without avm) are linked.
#[cfg(all(
    target_os = "linux",
    not(any(
        all(
            not(feature = "libgav1"),
            not(feature = "rav1e"),
            not(feature = "svt"),
            not(feature = "libyuv"),
            not(feature = "avm"),
        ),
        all(
            target_arch = "x86_64",
            target_env = "gnu",
            target_endian = "little",
            target_pointer_width = "64",
            feature = "libgav1",
            feature = "rav1e",
            feature = "svt",
            feature = "libyuv",
            not(feature = "avm"),
        ),
    ))
))]
compile_error!(concat!(
    "On Linux, optional external engine features must either all be disabled or ",
    "(on x86_64-unknown-linux-gnu only) be enabled together as [libgav1, rav1e, svt, libyuv] without avm (see build.rs)."
));

#[cfg(all(
    target_os = "windows",
    any(
        feature = "libgav1",
        feature = "rav1e",
        feature = "svt",
        feature = "libyuv",
        feature = "avm",
    ),
))]
compile_error!(
    "On Windows, optional external engine features (libgav1, rav1e, svt, libyuv, avm) are not supported; use the self-contained workspace codecs."
);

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
mod platform;

// Retain source-corresponding workspace dependency symbols in all artifacts.
extern crate sharpyuv as _;
extern crate dav1d as _;
extern crate aom as _;

include!("modules.rs");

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
