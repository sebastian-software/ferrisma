//! Rust port of libavif with an idiomatic safe wrapper in [`safe`]. The C-ABI
//! modules share the types in [`types`]; they follow the original C headers and caller
//! obligations: pointers, allocation ownership, and callbacks retain the
//! source contract, and their exported functions are `unsafe`. Use [`safe`]
//! for RAII ownership, lifetime-checked I/O, and typed errors.
//!
//! All supported targets compile the same owned Rust tree
//! (issue #627). The translated libavif C units use Release (`-DNDEBUG`) C
//! preprocessing across both Debug and Release builds (no C `assert()` calls
//! inside the libavif container units); Rust `debug_assertions` remain active
//! in [`safe`] and in the companion codec crates (`ferrisma-dav1d`,
//! `ferrisma-libaom`, `ferrisma-libavif-sharpyuv`).

#![cfg_attr(libavif_rs_asan, feature(sanitize))]
// The names match the C source.
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals)]
// These lints name what the translated code still does. The modules that are
// rewritten in safe Rust turn them on again.
#![allow(dead_code, unused_assignments, unused_variables, clippy::all)]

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
extern crate aom as _;
extern crate dav1d as _;
extern crate sharpyuv as _;

pub mod alpha;
pub mod avif;
mod boxes;
pub mod c_api;
mod cells;
mod codec;
mod colr;
mod colrconvert;
mod decode;
mod decoder;
mod diag;
mod encoder;
mod exif;
mod finish;
mod fraction;
pub mod gainmap;
mod image;
mod input;
pub mod io;
mod item_properties;
mod items;
pub mod mem;
mod obu;
mod payloads;
mod plane;
mod properties;
pub mod rawdata;
pub mod read;
pub mod read_sample_access;
pub mod reformat;
pub mod reformat_libsharpyuv;
pub mod reformat_libyuv;
mod sampletransform;
pub mod scale;
mod source;
mod stream;
mod tiles;
mod tracks;
pub mod types;
pub mod utils;
pub mod write;

pub mod codec_aom;
pub mod codec_dav1d;

pub mod libyuv;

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
