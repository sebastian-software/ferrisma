//! Rust port of libavif. The interface is [`safe`]: owned values, lifetime-checked
//! I/O, and typed errors. The other modules are private.
//!
//! All supported targets compile the same owned Rust tree (issue #627).

#![cfg_attr(libavif_rs_asan, feature(sanitize))]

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

mod alpha;
mod avif;
mod boxes;
mod clean_aperture;
mod codec;
mod codec_aom;
mod codec_dav1d;
mod colr;
mod decode;
mod decoder;
mod diag;
mod encoder;
mod exif;
mod finish;
mod fraction;
mod image;
mod input;
mod item_properties;
mod items;
mod libyuv;
mod mem;
mod obu;
mod payloads;
mod plane;
mod reformat;
mod rgb;
mod rgb_to_yuv;
mod scale;
mod sharp_yuv;
mod stream;
mod tiles;
mod tracks;
mod utils;
mod yuv_to_rgb;

#[warn(
    unreachable_code,
    unused_labels,
    improper_ctypes,
    useless_ptr_null_checks,
    static_mut_refs,
    unpredictable_function_pointer_comparisons,
    clashing_extern_declarations
)]
pub mod safe;
