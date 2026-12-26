//! Rust port of libavif. The interface is [`safe`]: owned values, lifetime-checked
//! I/O, and typed errors. The other modules are private. Some of them are still
//! close to the C source: they share the C structs in `types`, and the caller
//! keeps the obligations of the original for pointers and allocations.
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
#![allow(unused_assignments, unused_variables, clippy::all)]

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

mod alpha;
mod avif;
mod boxes;
mod cells;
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
mod gainmap;
mod image;
mod input;
mod io;
mod item_properties;
mod items;
mod libyuv;
mod mem;
mod obu;
mod payloads;
mod plane;
mod raw_diag;
mod rawdata;
mod read;
mod read_sample_access;
mod reformat;
mod reformat_libsharpyuv;
mod reformat_libyuv;
mod sampletransform;
mod scale;
mod source;
mod stream;
mod tiles;
mod tracks;
mod types;
mod utils;
mod write;

/// What the crates of this repository use besides [`safe`]. It is not a stable interface, and
/// it goes as soon as they do not need it.
#[doc(hidden)]
pub mod raw {
    pub use crate::avif::{
        avifCodecCreate, avifCodecDestroy, avifCodecName, avifCodecVersions,
        avifGetPixelFormatInfo, avifImageAllocatePlanes, avifImageCreate, avifImageCreateEmpty,
        avifImageDestroy, avifImageSetMetadataExif, avifImageSetMetadataXMP, avifImageSetViewRect,
        avifRGBImageAllocatePixels, avifRGBImageFreePixels, avifRGBImageSetDefaults,
        avifResultToString,
    };
    pub use crate::codec_aom::{avifCodecCreateAOM, avifCodecInternal, AOM_CODEC_MEM_ERROR};
    pub use crate::codec_dav1d::avifCodecCreateDav1d;
    pub use crate::rawdata::avifRWDataFree;
    pub use crate::read::{
        avifDecoderCreate, avifDecoderDestroy, avifDecoderNthImage, avifDecoderParse,
        avifDecoderReadMemory, avifDecoderSetIOMemory,
    };
    pub use crate::read_sample_access::{
        avif_decoder_attach_codec, avif_decoder_classify_decode_failure,
        avif_decoder_container_metadata, avif_decoder_has_mismatched_alpha_orientation,
        avif_decoder_has_tracks, avif_decoder_tile_headers, AvifContainerMetadata,
        AvifDecodeFailureKind,
    };
    pub use crate::reformat::{
        avifGetRGBColorSpaceInfo, avifGetYUVColorSpaceInfo, avifImageRGBToYUV, avifImageYUVToRGB,
    };
    pub use crate::reformat_libyuv::avifLibYUVVersion;
    pub use crate::types::{
        avifChromaSamplePosition, avifCodec, avifCodecChoice, avifCropRect, avifDecoder,
        avifEncoder, avifImage, avifPixelFormat, avifPixelFormatInfo, avifRGBColorSpaceInfo,
        avifRGBFormat, avifRGBImage, avifRWData, avifRange, avifResult, avifYUVColorSpaceInfo,
        AVIF_CHROMA_SAMPLE_POSITION_COLOCATED, AVIF_CHROMA_SAMPLE_POSITION_RESERVED,
        AVIF_CHROMA_SAMPLE_POSITION_VERTICAL, AVIF_CHROMA_UPSAMPLING_NEAREST,
        AVIF_CODEC_CHOICE_AOM, AVIF_CODEC_CHOICE_DAV1D, AVIF_CODEC_FLAG_CAN_DECODE,
        AVIF_CODEC_FLAG_CAN_ENCODE, AVIF_DECODER_SOURCE_PRIMARY_ITEM, AVIF_ITEM_ALPHA,
        AVIF_ITEM_COLOR, AVIF_MATRIX_COEFFICIENTS_BT2020_CL, AVIF_MATRIX_COEFFICIENTS_IDENTITY,
        AVIF_MATRIX_COEFFICIENTS_YCGCO, AVIF_MATRIX_COEFFICIENTS_YCGCO_RE,
        AVIF_MATRIX_COEFFICIENTS_YCGCO_RO, AVIF_PIXEL_FORMAT_NONE, AVIF_PIXEL_FORMAT_YUV400,
        AVIF_PIXEL_FORMAT_YUV420, AVIF_PIXEL_FORMAT_YUV422, AVIF_PIXEL_FORMAT_YUV444,
        AVIF_PLANES_ALL, AVIF_PLANES_YUV, AVIF_RANGE_FULL, AVIF_RESULT_BMFF_PARSE_FAILED,
        AVIF_RESULT_DECODE_ALPHA_FAILED, AVIF_RESULT_DECODE_COLOR_FAILED,
        AVIF_RESULT_MISSING_IMAGE_ITEM, AVIF_RESULT_NOT_IMPLEMENTED,
        AVIF_RESULT_NO_CODEC_AVAILABLE, AVIF_RESULT_OK, AVIF_RESULT_OUT_OF_MEMORY,
        AVIF_RESULT_REFORMAT_FAILED, AVIF_RGB_FORMAT_GRAY, AVIF_RGB_FORMAT_GRAYA,
        AVIF_RGB_FORMAT_RGB, AVIF_RGB_FORMAT_RGBA,
    };
    pub use crate::write::{
        avifEncoderCreate, avifEncoderDestroy, avifEncoderSetCodecSpecificOption, avifEncoderWrite,
        avifSetTileConfiguration,
    };
}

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
