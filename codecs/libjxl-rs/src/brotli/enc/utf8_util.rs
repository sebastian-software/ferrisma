// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/utf8_util.{h,c}.

#![forbid(unsafe_code)]

pub(crate) const K_MIN_UTF8_RATIO: f64 = 0.75;

fn brotli_parse_as_utf8(input: &[u8], size: usize) -> (i32, usize) {
    // ASCII
    if (input[0] & 0x80) == 0 {
        let symbol = i32::from(input[0]);
        if symbol > 0 {
            return (symbol, 1);
        }
    }
    // 2-byte UTF8
    if size > 1 && (input[0] & 0xE0) == 0xC0 && (input[1] & 0xC0) == 0x80 {
        let symbol = (i32::from(input[0] & 0x1F) << 6) | i32::from(input[1] & 0x3F);
        if symbol > 0x7F {
            return (symbol, 2);
        }
    }
    // 3-byte UTF8
    if size > 2
        && (input[0] & 0xF0) == 0xE0
        && (input[1] & 0xC0) == 0x80
        && (input[2] & 0xC0) == 0x80
    {
        let symbol = (i32::from(input[0] & 0x0F) << 12)
            | (i32::from(input[1] & 0x3F) << 6)
            | i32::from(input[2] & 0x3F);
        if symbol > 0x7FF {
            return (symbol, 3);
        }
    }
    // 4-byte UTF8
    if size > 3
        && (input[0] & 0xF8) == 0xF0
        && (input[1] & 0xC0) == 0x80
        && (input[2] & 0xC0) == 0x80
        && (input[3] & 0xC0) == 0x80
    {
        let symbol = (i32::from(input[0] & 0x07) << 18)
            | (i32::from(input[1] & 0x3F) << 12)
            | (i32::from(input[2] & 0x3F) << 6)
            | i32::from(input[3] & 0x3F);
        if symbol > 0xFFFF && symbol <= 0x10_FFFF {
            return (symbol, 4);
        }
    }
    (0x11_0000 | i32::from(input[0]), 1)
}

pub(crate) fn brotli_is_mostly_utf8(
    data: &[u8],
    pos: usize,
    mask: usize,
    length: usize,
    min_fraction: f64,
) -> bool {
    let mut size_utf8 = 0usize;
    let mut i = 0usize;
    while i < length {
        let (symbol, bytes_read) = brotli_parse_as_utf8(&data[(pos + i) & mask..], length - i);
        i += bytes_read;
        if symbol < 0x11_0000 {
            size_utf8 += bytes_read;
        }
    }
    (size_utf8 as f64) > min_fraction * (length as f64)
}
