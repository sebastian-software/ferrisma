// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! The gain map bundle of a `jhgm` box: `JxlGainMapBundle` and the three
//! functions of `lib/include/jxl/gain_map.h`, ported from
//! `lib/extras/gain_map.cc` at the pinned revision. The pinned original builds
//! that file into its extras library, not into libjxl.
//!
//! The functions only serialize and parse the bundle. The gain map itself is
//! an opaque naked codestream, the metadata an opaque ISO 21496-1 blob, and
//! `alt_icc` an ICC profile that is already compressed; nothing here calls
//! `enc_icc_codec` or `icc_codec`. No decoder or encoder entry of this crate
//! reads or writes a `jhgm` box through these functions.
//!
//! The entry points are Rust functions with the original names in snake case
//! (ADR 0003, "Public decoder object"). They are not exported as C symbols:
//! the crate's exported C ABI is `decode.h`, `encode.h`, `stats.h`, and the
//! thread runners (`gain_map.cc` belongs to upstream `libjxl_extras`).
//!
//! Language-required deviations, each local to its representation:
//! - `JxlGainMapBundle` keeps the header's fields, widths and C layout, with
//!   its three raw pointers into the caller's buffer. A pointer that the
//!   source checks for null is an `Option`; one that it dereferences without
//!   a check is an `Option` unwrapped where the source dereferences it. The
//!   output buffer of the write is a slice, so a null buffer with a nonzero
//!   size, which the source would write through, cannot be passed.
//! - The source lends its `BitWriter` a `FixedSizeMemoryManager` of
//!   `sizeof(jxl::ColorEncoding) + kAlias` stack bytes, which refuses a larger
//!   request. A `ColorEncoding` bundle is at most 243 bits, so the writer
//!   makes exactly one request, `PaddedBytes`' minimum of 64 + 8 bytes plus
//!   `kAlias`; it fits whenever `sizeof(jxl::ColorEncoding) >= 72`, which the
//!   test oracle asserts at compile time for the pinned source (200 bytes on
//!   the 64-bit targets). The port's writer allocates natively instead.
//! - The source copies each part with `memcpy`, also when its size is zero
//!   and its pointer null (upstream's own test passes the data pointer of an
//!   empty vector). The port does not read a part of size zero, so its
//!   pointer may be null or dangling.
//! - When `Bundle::Read` fails, the source returns without closing its bit
//!   reader, which only its debug-build destructor rejects. The port closes
//!   the reader and discards that result, so the release status is kept.

use super::base::byte_order::{load_be16, load_be32, store_be16, store_be32};
use super::color_encoding::JxlColorEncoding;
use super::color_encoding_internal::ColorEncoding;
use super::dec_bit_reader::BitReader;
use super::enc_aux_out::LayerType;
use super::enc_bit_writer::BitWriter;
use super::fields::bundle;
use std::mem::{align_of, offset_of, size_of};

/// `JXL_TRUE` and `JXL_FALSE` of `types.h`; `JXL_BOOL` is `i32`.
const JXL_TRUE: i32 = 1;
const JXL_FALSE: i32 = 0;

/// Gain map bundle: a view into a serialized bundle, not an owner. The three
/// pointers reference the caller's buffer, which must stay valid for as long
/// as they are used.
#[derive(Clone, Debug)]
#[repr(C)]
pub struct JxlGainMapBundle {
    /// Version number of the gain map bundle.
    pub jhgm_version: u8,
    /// Size of the gain map metadata in bytes.
    pub gain_map_metadata_size: u16,
    /// The gain map metadata, a binary blob following ISO 21496-1.
    pub gain_map_metadata: *const u8,
    /// Whether a color encoding is present (`JXL_BOOL`).
    pub has_color_encoding: i32,
    /// The uncompressed color encoding, if `has_color_encoding`.
    pub color_encoding: JxlColorEncoding,
    /// Size of the alternative ICC profile in bytes (compressed size).
    pub alt_icc_size: u32,
    /// The compressed ICC profile.
    pub alt_icc: *const u8,
    /// Size of the gain map in bytes.
    pub gain_map_size: u32,
    /// The gain map, a naked JPEG XL codestream.
    pub gain_map: *const u8,
}

/// The header declares no initial value; C callers pass uninitialized
/// storage. A Rust value needs one: every field zero, every pointer null.
impl Default for JxlGainMapBundle {
    fn default() -> Self {
        Self {
            jhgm_version: 0,
            gain_map_metadata_size: 0,
            gain_map_metadata: std::ptr::null(),
            has_color_encoding: 0,
            color_encoding: JxlColorEncoding::default(),
            alt_icc_size: 0,
            alt_icc: std::ptr::null(),
            gain_map_size: 0,
            gain_map: std::ptr::null(),
        }
    }
}

// The layout of the pinned header on the supported 64-bit targets, as the
// test oracle measures it with the original's compiler (`gm-layout`).
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<JxlGainMapBundle>() == 160);
    assert!(align_of::<JxlGainMapBundle>() == 8);
    assert!(offset_of!(JxlGainMapBundle, jhgm_version) == 0);
    assert!(offset_of!(JxlGainMapBundle, gain_map_metadata_size) == 2);
    assert!(offset_of!(JxlGainMapBundle, gain_map_metadata) == 8);
    assert!(offset_of!(JxlGainMapBundle, has_color_encoding) == 16);
    assert!(offset_of!(JxlGainMapBundle, color_encoding) == 24);
    assert!(offset_of!(JxlGainMapBundle, alt_icc_size) == 128);
    assert!(offset_of!(JxlGainMapBundle, alt_icc) == 136);
    assert!(offset_of!(JxlGainMapBundle, gain_map_size) == 144);
    assert!(offset_of!(JxlGainMapBundle, gain_map) == 152);
};

// The layout of the pinned header on 32-bit ILP32 / wasm32 targets, splitting
// between 4-byte `f64` field alignment (System V i386) and 8-byte `f64` field
// alignment (ARM EABI, wasm32, Windows 32-bit MSVC).
#[cfg(target_pointer_width = "32")]
const _: () = {
    const ALIGN64: usize = align_of::<f64>();
    assert!(ALIGN64 == 4 || ALIGN64 == 8);
    assert!(size_of::<JxlGainMapBundle>() == if ALIGN64 == 8 { 136 } else { 120 });
    assert!(align_of::<JxlGainMapBundle>() == ALIGN64);
    assert!(offset_of!(JxlGainMapBundle, jhgm_version) == 0);
    assert!(offset_of!(JxlGainMapBundle, gain_map_metadata_size) == 2);
    assert!(offset_of!(JxlGainMapBundle, gain_map_metadata) == 4);
    assert!(offset_of!(JxlGainMapBundle, has_color_encoding) == 8);
    assert!(offset_of!(JxlGainMapBundle, color_encoding) == if ALIGN64 == 8 { 16 } else { 12 });
    assert!(offset_of!(JxlGainMapBundle, alt_icc_size) == if ALIGN64 == 8 { 120 } else { 104 });
    assert!(offset_of!(JxlGainMapBundle, alt_icc) == if ALIGN64 == 8 { 124 } else { 108 });
    assert!(offset_of!(JxlGainMapBundle, gain_map_size) == if ALIGN64 == 8 { 128 } else { 112 });
    assert!(offset_of!(JxlGainMapBundle, gain_map) == if ALIGN64 == 8 { 132 } else { 116 });
};

/// `jxl::SafeAdd<uint64_t>`.
fn safe_add(a: u64, b: u64, sum: &mut u64) -> bool {
    *sum = a.wrapping_add(b);
    *sum >= a
}

/// `jxl::DivCeil`.
fn div_ceil(a: usize, b: usize) -> usize {
    a.wrapping_add(b - 1) / b
}

/// The source's `memcpy` of one caller part into the output.
///
/// # Safety
/// When `destination` is not empty, `source` is readable for its length and
/// does not overlap it.
unsafe fn copy_part(destination: &mut [u8], source: *const u8) {
    if destination.is_empty() {
        return;
    }
    // SAFETY: The caller supplies `destination.len()` readable bytes at
    // `source`, disjoint from the exclusively borrowed destination.
    destination.copy_from_slice(unsafe { std::slice::from_raw_parts(source, destination.len()) });
}

/// JxlGainMapGetBundleSize: the size in bytes that the serialized bundle
/// needs. Reads the sizes and the color encoding only, never through the
/// bundle's pointers.
///
/// # Panics
/// If `bundle_size` is `None` where the source dereferences it: after a
/// present bundle whose color encoding, if any, can be encoded.
pub fn jxl_gain_map_get_bundle_size(
    map_bundle: Option<&JxlGainMapBundle>,
    bundle_size: Option<&mut usize>,
) -> i32 {
    let Some(map_bundle) = map_bundle else {
        return JXL_FALSE;
    };

    let mut internal_color_encoding = ColorEncoding::default();
    let mut color_encoding_size = 0;
    if map_bundle.has_color_encoding != 0 {
        if internal_color_encoding
            .from_external(&map_bundle.color_encoding)
            .is_err()
        {
            return JXL_FALSE;
        }
        let Ok((_extension_bits, total_bits)) = bundle::can_encode(&mut internal_color_encoding)
        else {
            return JXL_FALSE;
        };
        color_encoding_size = total_bits;
    }

    // The source sums in `int` up to the first `size_t` operand and in
    // `size_t` from there, which wraps where `size_t` has 32 bits.
    *bundle_size.expect("the source dereferences bundle_size") =
        // size of jhgm_version, of gain_map_metadata_size, of
        // gain_map_metadata and of color_encoding_size
        ((1 + 2 + i32::from(map_bundle.gain_map_metadata_size) + 1) as usize)
            // size of the color_encoding
            .wrapping_add(div_ceil(color_encoding_size, 8))
            // size of compressed_icc_size
            .wrapping_add(4)
            // size of compressed_icc
            .wrapping_add(map_bundle.alt_icc_size as usize)
            // size of gain map
            .wrapping_add(map_bundle.gain_map_size as usize);
    JXL_TRUE
}

/// JxlGainMapWriteBundle: serializes the bundle into `output_buffer`, whose
/// length is the source's `output_buffer_size`. Call
/// [`jxl_gain_map_get_bundle_size`] first for that length.
///
/// As in the source, the parts that fit are written before a later part
/// fails, `bytes_written` is assigned only when every part fits, and the
/// result is true only if the bundle fills the buffer exactly.
///
/// # Safety
/// For each nonempty part (`gain_map_metadata`, `alt_icc`, and `gain_map`),
/// the pointer must reference that many initialized bytes in one allocation.
/// The bytes must remain readable and unmodified for the call and must be
/// disjoint from `output_buffer` and `bytes_written`.
pub unsafe fn jxl_gain_map_write_bundle(
    map_bundle: Option<&JxlGainMapBundle>,
    output_buffer: &mut [u8],
    bytes_written: Option<&mut usize>,
) -> i32 {
    let Some(map_bundle) = map_bundle else {
        return JXL_FALSE;
    };
    let output_buffer_size = output_buffer.len() as u64;

    let jhgm_version = map_bundle.jhgm_version;

    let mut internal_color_encoding = ColorEncoding::default();
    let mut color_encoding_writer = BitWriter::new();
    if map_bundle.has_color_encoding != 0 {
        if internal_color_encoding
            .from_external(&map_bundle.color_encoding)
            .is_err()
        {
            return JXL_FALSE;
        }
        if bundle::write(
            &mut internal_color_encoding,
            &mut color_encoding_writer,
            LayerType::Header,
            None,
        )
        .is_err()
        {
            return JXL_FALSE;
        }
    }

    color_encoding_writer.zero_pad_to_byte();

    // The source also initializes `cursor`; every use follows an update.
    let mut cursor: u64;
    let mut next_cursor: u64 = 0;

    // SAFE_CURSOR_UPDATE.
    macro_rules! safe_cursor_update {
        ($n:expr) => {
            cursor = next_cursor;
            if !safe_add(cursor, u64::from($n), &mut next_cursor)
                || next_cursor > output_buffer_size
            {
                return JXL_FALSE;
            }
        };
    }
    // The checked range of the output; both ends fit `usize` because
    // `next_cursor` is at most the buffer's length.
    macro_rules! part {
        () => {
            &mut output_buffer[cursor as usize..next_cursor as usize]
        };
    }

    safe_cursor_update!(1u8);
    part!()[0] = jhgm_version;

    safe_cursor_update!(2u8);
    store_be16(u32::from(map_bundle.gain_map_metadata_size), part!());

    safe_cursor_update!(map_bundle.gain_map_metadata_size);
    // SAFETY: The caller's contract for gain_map_metadata.
    unsafe { copy_part(part!(), map_bundle.gain_map_metadata) };

    let bytes = color_encoding_writer.get_span();
    let color_enc_size = bytes.len() as u8;
    if usize::from(color_enc_size) != bytes.len() {
        return JXL_FALSE;
    }
    safe_cursor_update!(1u8);
    part!()[0] = color_enc_size;

    safe_cursor_update!(color_enc_size);
    part!().copy_from_slice(bytes);

    safe_cursor_update!(4u8);
    store_be32(map_bundle.alt_icc_size, part!());

    safe_cursor_update!(map_bundle.alt_icc_size);
    // SAFETY: The caller's contract for alt_icc.
    unsafe { copy_part(part!(), map_bundle.alt_icc) };

    safe_cursor_update!(map_bundle.gain_map_size);
    // SAFETY: The caller's contract for gain_map.
    unsafe { copy_part(part!(), map_bundle.gain_map) };

    cursor = next_cursor;

    if let Some(bytes_written) = bytes_written {
        *bytes_written = cursor as usize; // Ensure size_t compatibility
    }
    i32::from(cursor == output_buffer_size)
}

/// JxlGainMapReadBundle: parses a serialized bundle and makes `map_bundle`
/// reference its three sections inside the input buffer. The version byte is
/// reported, not checked, and everything after the ICC profile is the gain
/// map.
///
/// As in the source, the fields parsed before a failure stay assigned,
/// `color_encoding` is assigned only when the bundle carries one, and
/// `bytes_read` is assigned only on success.
///
/// # Safety
/// When `input_buffer` is non-null and `input_buffer_size` is nonzero, the
/// input must contain that many initialized bytes in one allocation, with a
/// size of at most `isize::MAX`. The bytes must stay readable and unmodified
/// for the call and must be disjoint from `map_bundle` and `bytes_read`.
/// The returned section pointers borrow the caller's input buffer.
pub unsafe fn jxl_gain_map_read_bundle(
    map_bundle: Option<&mut JxlGainMapBundle>,
    input_buffer: *const u8,
    input_buffer_size: usize,
    bytes_read: Option<&mut usize>,
) -> i32 {
    let Some(map_bundle) = map_bundle else {
        return JXL_FALSE;
    };
    if input_buffer.is_null() || input_buffer_size == 0 {
        return JXL_FALSE;
    }
    // SAFETY: The caller supplies input_buffer_size readable initialized
    // bytes at the non-null input_buffer; the call only reads them.
    let input = unsafe { std::slice::from_raw_parts(input_buffer, input_buffer_size) };

    // The source also initializes `cursor`; every use follows an update.
    let mut cursor: u64;
    let mut next_cursor: u64 = 0;

    // SAFE_CURSOR_UPDATE.
    macro_rules! safe_cursor_update {
        ($n:expr) => {
            cursor = next_cursor;
            if !safe_add(cursor, u64::from($n), &mut next_cursor)
                || next_cursor > input_buffer_size as u64
            {
                return JXL_FALSE;
            }
        };
    }
    // `input_buffer + cursor`, derived from the caller's pointer so that it
    // stays valid for as long as the caller's buffer is.
    macro_rules! at_cursor {
        () => {
            // SAFETY: cursor is at most input_buffer_size, so the result is
            // inside the caller's buffer or one past its end.
            unsafe { input_buffer.add(cursor as usize) }
        };
    }

    // Read the version byte
    safe_cursor_update!(1u8);
    map_bundle.jhgm_version = input[cursor as usize];

    // Read gain_map_metadata_size
    safe_cursor_update!(2u8);
    let gain_map_metadata_size = load_be16(&input[cursor as usize..]) as u16;

    safe_cursor_update!(gain_map_metadata_size);
    map_bundle.gain_map_metadata_size = gain_map_metadata_size;
    map_bundle.gain_map_metadata = at_cursor!();

    // Read compressed_color_encoding_size
    safe_cursor_update!(1u8);
    let compressed_color_encoding_size = input[cursor as usize];

    map_bundle.has_color_encoding = i32::from(compressed_color_encoding_size > 0);
    if map_bundle.has_color_encoding != 0 {
        safe_cursor_update!(compressed_color_encoding_size);
        // Decode color encoding
        let color_encoding_span = &input[cursor as usize..next_cursor as usize];
        let mut color_encoding_reader = BitReader::new(color_encoding_span);
        let mut internal_color_encoding = ColorEncoding::default();
        if bundle::read(&mut color_encoding_reader, &mut internal_color_encoding).is_err() {
            // The source returns without Close (see the module comment).
            let _ = color_encoding_reader.close();
            return JXL_FALSE;
        }
        if color_encoding_reader.close().is_err() {
            return JXL_FALSE;
        }
        map_bundle.color_encoding = internal_color_encoding.to_external();
    }

    // Read compressed_icc_size
    safe_cursor_update!(4u8);
    let compressed_icc_size = load_be32(&input[cursor as usize..]);

    safe_cursor_update!(compressed_icc_size);
    map_bundle.alt_icc_size = compressed_icc_size;
    map_bundle.alt_icc = at_cursor!();

    // Calculate remaining bytes for gain map
    cursor = next_cursor;
    // Compute remaining buffer size and ensure it fits into the public
    // `uint32_t gain_map_size` field to avoid silent truncation on platforms
    // where `size_t` is wider than 32 bits.
    let remaining = input_buffer_size - cursor as usize;
    let Ok(gain_map_size) = u32::try_from(remaining) else {
        return JXL_FALSE;
    };
    map_bundle.gain_map_size = gain_map_size;
    safe_cursor_update!(map_bundle.gain_map_size);
    map_bundle.gain_map = at_cursor!();

    cursor = next_cursor;

    if let Some(bytes_read) = bytes_read {
        *bytes_read = cursor as usize;
    }
    JXL_TRUE
}
