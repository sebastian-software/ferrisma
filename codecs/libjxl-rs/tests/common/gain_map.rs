// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
// The Rust side of the gain map bundle protocol that tools/oracle/gain_map.cc
// answers with the pinned original. It only builds the inputs and prints what
// the port left in the outputs, in the adapter's format.

#![allow(dead_code, reason = "each test binary uses a part of the protocol")]

use jxl::jxl::color_encoding::{
    ColorSpace, JxlColorEncoding, Primaries, RenderingIntent, TransferFunction, WhitePoint,
};
use jxl::jxl::gain_map::{
    JxlGainMapBundle, jxl_gain_map_get_bundle_size, jxl_gain_map_read_bundle,
    jxl_gain_map_write_bundle,
};
use std::fmt::Write as _;
use std::str::SplitWhitespace;

// Values that no parsed or computed output takes, to show what was assigned.
const UNASSIGNED: usize = 0xfeed_face;
const UNWRITTEN: u8 = 0xa5;

pub fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_owned();
    }
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(result, "{byte:02x}").unwrap();
    }
    result
}

pub fn unhex(hex: &str) -> Vec<u8> {
    if hex == "-" {
        return Vec::new();
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn number<T: std::str::FromStr>(args: &mut SplitWhitespace<'_>) -> T
where
    T::Err: std::fmt::Debug,
{
    args.next().expect("gain map argument").parse().unwrap()
}

fn flag(args: &mut SplitWhitespace<'_>) -> bool {
    number::<u8>(args) != 0
}

/// A binary64 word as the protocol writes it: `d` and sixteen hex digits.
pub fn double(value: f64) -> String {
    format!("d{:016x}", value.to_bits())
}

fn read_double(args: &mut SplitWhitespace<'_>) -> f64 {
    let token = args.next().expect("gain map double");
    assert!(token.len() == 17 && token.starts_with('d'), "{token}");
    f64::from_bits(u64::from_str_radix(&token[1..], 16).unwrap())
}

fn read_color_encoding(args: &mut SplitWhitespace<'_>) -> JxlColorEncoding {
    let pair = |args: &mut SplitWhitespace<'_>| [read_double(args), read_double(args)];
    JxlColorEncoding {
        color_space: ColorSpace(number(args)),
        white_point: WhitePoint(number(args)),
        white_point_xy: pair(args),
        primaries: Primaries(number(args)),
        primaries_red_xy: pair(args),
        primaries_green_xy: pair(args),
        primaries_blue_xy: pair(args),
        transfer_function: TransferFunction(number(args)),
        gamma: read_double(args),
        rendering_intent: RenderingIntent(number(args)),
    }
}

/// The color encoding that a bundle holds before a read. A read that leaves
/// every field of it prints `color=unassigned` instead of the fields.
fn unassigned_color_encoding() -> JxlColorEncoding {
    JxlColorEncoding {
        color_space: ColorSpace::XYB,
        white_point: WhitePoint::E,
        white_point_xy: [-1.5, 2.5],
        primaries: Primaries::BT2100,
        primaries_red_xy: [3.5, 4.5],
        primaries_green_xy: [5.5, 6.5],
        primaries_blue_xy: [7.5, 8.5],
        transfer_function: TransferFunction::DCI,
        gamma: 0.25,
        rendering_intent: RenderingIntent::SATURATION,
    }
}

fn color_encoding_tokens(c: &JxlColorEncoding) -> String {
    let pair = |xy: &[f64; 2]| format!("{},{}", double(xy[0]), double(xy[1]));
    format!(
        "cs={} wp={} wxy={} pr={} rxy={} gxy={} bxy={} tf={} gamma={} ri={}",
        c.color_space.0,
        c.white_point.0,
        pair(&c.white_point_xy),
        c.primaries.0,
        pair(&c.primaries_red_xy),
        pair(&c.primaries_green_xy),
        pair(&c.primaries_blue_xy),
        c.transfer_function.0,
        double(c.gamma),
        c.rendering_intent.0,
    )
}

fn print_color_encoding(out: &mut String, c: &JxlColorEncoding) {
    let tokens = color_encoding_tokens(c);
    if tokens == color_encoding_tokens(&unassigned_color_encoding()) {
        out.push_str(" color=unassigned");
    } else {
        write!(out, " {tokens}").unwrap();
    }
}

/// A part of the bundle: its bytes as hex, or `z` and a size for that many
/// zero bytes, whose pages are never written.
fn read_part(args: &mut SplitWhitespace<'_>) -> Vec<u8> {
    let token = args.next().expect("gain map part");
    match token.strip_prefix('z') {
        Some(size) => vec![0; size.parse().unwrap()],
        None => unhex(token),
    }
}

/// The source's pointer to a part. An empty part gets a null pointer: the
/// port must not read it.
fn part_pointer(part: &[u8]) -> *const u8 {
    if part.is_empty() {
        std::ptr::null()
    } else {
        part.as_ptr()
    }
}

/// gm-write: jxl_gain_map_get_bundle_size, then jxl_gain_map_write_bundle
/// into a buffer of the requested size.
fn write(args: &mut SplitWhitespace<'_>) -> String {
    let null_bundle = flag(args);
    let null_size = flag(args);
    let null_written = flag(args);
    let buffer_size: usize = number(args);
    let version: u8 = number(args);
    let metadata = read_part(args);
    let has_color_encoding: i32 = number(args);
    let color_encoding = read_color_encoding(args);
    let icc = read_part(args);
    let gain_map = read_part(args);
    let bundle = JxlGainMapBundle {
        jhgm_version: version,
        gain_map_metadata_size: u16::try_from(metadata.len()).unwrap(),
        gain_map_metadata: part_pointer(&metadata),
        has_color_encoding,
        color_encoding,
        alt_icc_size: u32::try_from(icc.len()).unwrap(),
        alt_icc: part_pointer(&icc),
        gain_map_size: u32::try_from(gain_map.len()).unwrap(),
        gain_map: part_pointer(&gain_map),
    };
    let map_bundle = (!null_bundle).then_some(&bundle);

    let mut bundle_size = UNASSIGNED;
    let size_status =
        jxl_gain_map_get_bundle_size(map_bundle, (!null_size).then_some(&mut bundle_size));
    let mut buffer = vec![UNWRITTEN; buffer_size];
    let mut bytes_written = UNASSIGNED;
    // SAFETY: Every part pointer of a nonzero size is readable for that size.
    let write_status = unsafe {
        jxl_gain_map_write_bundle(
            map_bundle,
            &mut buffer,
            (!null_written).then_some(&mut bytes_written),
        )
    };
    format!(
        "size_ok={size_status} size={bundle_size} write_ok={write_status} \
         written={bytes_written} buffer={}",
        hex(&buffer)
    )
}

fn offset(pointer: *const u8, base: *const u8) -> String {
    if pointer.is_null() {
        return "null".to_owned();
    }
    (pointer as usize).wrapping_sub(base as usize).to_string()
}

/// The bundle before a read: distinct values that the port must replace.
fn unassigned_bundle() -> JxlGainMapBundle {
    JxlGainMapBundle {
        jhgm_version: 0xee,
        gain_map_metadata_size: 0xeeee,
        gain_map_metadata: std::ptr::null(),
        has_color_encoding: -7,
        color_encoding: unassigned_color_encoding(),
        alt_icc_size: 0xeeee_eeee,
        alt_icc: std::ptr::null(),
        gain_map_size: 0xeeee_eeee,
        gain_map: std::ptr::null(),
    }
}

/// # Safety
/// A non-null `input` is readable for `size` bytes.
unsafe fn read_and_print(
    null_bundle: bool,
    null_read: bool,
    input: *const u8,
    size: usize,
    base: *const u8,
) -> String {
    let mut bundle = unassigned_bundle();
    let mut bytes_read = UNASSIGNED;
    // SAFETY: The caller's contract for input and size.
    let status = unsafe {
        jxl_gain_map_read_bundle(
            if null_bundle { None } else { Some(&mut bundle) },
            input,
            size,
            (!null_read).then_some(&mut bytes_read),
        )
    };
    let mut out = format!(
        "ok={status} read={bytes_read} version={} meta={}@{} ce={}",
        bundle.jhgm_version,
        bundle.gain_map_metadata_size,
        offset(bundle.gain_map_metadata, base),
        bundle.has_color_encoding,
    );
    print_color_encoding(&mut out, &bundle.color_encoding);
    write!(
        out,
        " icc={}@{} gm={}@{}",
        bundle.alt_icc_size,
        offset(bundle.alt_icc, base),
        bundle.gain_map_size,
        offset(bundle.gain_map, base),
    )
    .unwrap();
    out
}

/// gm-read: jxl_gain_map_read_bundle on the given bytes. The size is `=` for
/// the whole buffer or a smaller size to pass instead.
fn read(args: &mut SplitWhitespace<'_>) -> String {
    let null_bundle = flag(args);
    let null_input = flag(args);
    let null_read = flag(args);
    let size_token = args.next().expect("gain map size");
    let mut buffer = unhex(args.next().expect("gain map buffer"));
    let size = if size_token == "=" {
        buffer.len()
    } else {
        size_token.parse().unwrap()
    };
    assert!(null_input || size <= buffer.len(), "read past the buffer");
    // As the original's adapter: one more byte, so that the buffer of an
    // empty request is still an allocation.
    buffer.push(0);
    let input = if null_input {
        std::ptr::null()
    } else {
        buffer.as_ptr()
    };
    // SAFETY: A non-null input is the buffer, which holds at least size bytes.
    unsafe { read_and_print(null_bundle, null_read, input, size, buffer.as_ptr()) }
}

/// gm-read-huge: a zero buffer of 2^32 + extra bytes, for the check that the
/// rest of the buffer fits the 32-bit gain_map_size. The pages are never
/// written, so they need no memory.
#[cfg(target_pointer_width = "64")]
fn read_huge(args: &mut SplitWhitespace<'_>) -> String {
    let extra: usize = number(args);
    let buffer = vec![0u8; (1 << 32) + extra];
    // SAFETY: The input is the whole buffer.
    unsafe { read_and_print(false, false, buffer.as_ptr(), buffer.len(), buffer.as_ptr()) }
}

#[cfg(not(target_pointer_width = "64"))]
fn read_huge(_: &mut SplitWhitespace<'_>) -> String {
    panic!("gm-read-huge needs a 64-bit address space")
}

/// gm-layout: the layout of the port's `#[repr(C)]` struct.
fn layout() -> String {
    use std::mem::{align_of, offset_of, size_of};
    format!(
        "size={} align={} jhgm_version={} gain_map_metadata_size={} gain_map_metadata={} \
         has_color_encoding={} color_encoding={} alt_icc_size={} alt_icc={} gain_map_size={} \
         gain_map={}",
        size_of::<JxlGainMapBundle>(),
        align_of::<JxlGainMapBundle>(),
        offset_of!(JxlGainMapBundle, jhgm_version),
        offset_of!(JxlGainMapBundle, gain_map_metadata_size),
        offset_of!(JxlGainMapBundle, gain_map_metadata),
        offset_of!(JxlGainMapBundle, has_color_encoding),
        offset_of!(JxlGainMapBundle, color_encoding),
        offset_of!(JxlGainMapBundle, alt_icc_size),
        offset_of!(JxlGainMapBundle, alt_icc),
        offset_of!(JxlGainMapBundle, gain_map_size),
        offset_of!(JxlGainMapBundle, gain_map),
    )
}

/// Whether the port answers this request. `gm-icc` is the original's
/// WriteICC, which the port has not translated (enc_icc_codec.cc).
pub fn handles(kind: &str) -> bool {
    matches!(kind, "gm-write" | "gm-read" | "gm-read-huge" | "gm-layout")
}

pub fn observe(kind: &str, args: &mut SplitWhitespace<'_>) -> String {
    match kind {
        "gm-write" => write(args),
        "gm-read" => read(args),
        "gm-read-huge" => read_huge(args),
        "gm-layout" => layout(),
        _ => panic!("unknown gain map command {kind}"),
    }
}

/// The answer of the port to one protocol line.
pub fn observe_line(request: &str) -> String {
    let mut args = request.split_whitespace();
    let kind = args.next().expect("gain map command");
    observe(kind, &mut args)
}
