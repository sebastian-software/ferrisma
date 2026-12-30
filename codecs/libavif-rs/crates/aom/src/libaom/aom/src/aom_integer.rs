/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom/src/aom_integer.c.
// Safe Rust unsigned LEB128 (uleb128) encoding and decoding per the AV1 spec.

#![forbid(unsafe_code)]

const MAX_LEB128_SIZE: usize = 8;
const LEB128_BYTE_MASK: u8 = 0x7f;
const MAX_LEB128_VALUE: u64 = u32::MAX as u64;

pub fn aom_uleb_size_in_bytes(mut value: u64) -> usize {
    let mut size: usize = 0;
    loop {
        size += 1;
        value >>= 7;
        if value == 0 {
            break;
        }
    }
    size
}

pub fn aom_uleb_decode(buffer: &[u8]) -> Option<(u64, usize)> {
    let mut value: u64 = 0;
    for (i, &byte) in buffer.iter().take(MAX_LEB128_SIZE).enumerate() {
        let decoded_byte = byte & LEB128_BYTE_MASK;
        value |= (decoded_byte as u64) << (i * 7);
        if byte >> 7 == 0 {
            if value > MAX_LEB128_VALUE {
                return None;
            }
            return Some((value, i + 1));
        }
    }
    None
}

pub fn aom_uleb_encode(mut value: u64, coded_value: &mut [u8]) -> Option<usize> {
    let leb_size = aom_uleb_size_in_bytes(value);
    if value > MAX_LEB128_VALUE || leb_size > MAX_LEB128_SIZE || leb_size > coded_value.len() {
        return None;
    }
    for slot in &mut coded_value[..leb_size] {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        *slot = byte;
    }
    Some(leb_size)
}

pub fn aom_uleb_encode_fixed_size(
    mut value: u64,
    pad_to_size: usize,
    coded_value: &mut [u8],
) -> Option<usize> {
    if value > MAX_LEB128_VALUE || coded_value.len() < pad_to_size || pad_to_size > MAX_LEB128_SIZE
    {
        return None;
    }
    let limit = 1u64 << (7 * pad_to_size);
    if value >= limit {
        return None;
    }
    for (i, slot) in coded_value[..pad_to_size].iter_mut().enumerate() {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if i + 1 < pad_to_size {
            byte |= 0x80;
        }
        *slot = byte;
    }
    debug_assert_eq!(value, 0);
    Some(pad_to_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uleb_round_trip_and_boundaries() {
        let mut buf = [0u8; 8];
        for &val in &[0u64, 1, 127, 128, 16383, 16384, u32::MAX as u64] {
            let n = aom_uleb_encode(val, &mut buf).unwrap();
            assert_eq!(n, aom_uleb_size_in_bytes(val));
            assert_eq!(aom_uleb_decode(&buf[..n]), Some((val, n)));
            assert_eq!(aom_uleb_encode(val, &mut buf[..n - 1]), None);
        }
        assert_eq!(aom_uleb_encode(u32::MAX as u64 + 1, &mut buf), None);
        assert_eq!(aom_uleb_decode(&[]), None);
        // Unterminated 8-byte sequence.
        assert_eq!(aom_uleb_decode(&[0x80; 8]), None);
        // Terminated 5-byte sequence exceeding u32::MAX (2^32).
        assert_eq!(aom_uleb_decode(&[0x80, 0x80, 0x80, 0x80, 0x10]), None);
        // Valid padded 8-byte encoding of 0.
        assert_eq!(
            aom_uleb_decode(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00]),
            Some((0, 8))
        );
    }

    #[test]
    fn uleb_fixed_size_boundaries() {
        let mut buf = [0u8; 8];
        assert_eq!(aom_uleb_encode_fixed_size(0, 0, &mut buf), Some(0));
        assert_eq!(aom_uleb_encode_fixed_size(1, 0, &mut buf), None);
        assert_eq!(aom_uleb_encode_fixed_size(0, 4, &mut buf), Some(4));
        assert_eq!(&buf[..4], &[0x80, 0x80, 0x80, 0x00]);
        assert_eq!(aom_uleb_decode(&buf[..4]), Some((0, 4)));
        assert_eq!(aom_uleb_encode_fixed_size(127, 1, &mut buf), Some(1));
        assert_eq!(aom_uleb_encode_fixed_size(128, 1, &mut buf), None);
        assert_eq!(aom_uleb_encode_fixed_size(0, 9, &mut buf), None);
        assert_eq!(
            aom_uleb_encode_fixed_size(u32::MAX as u64, 5, &mut buf),
            Some(5)
        );
        assert_eq!(aom_uleb_decode(&buf[..5]), Some((u32::MAX as u64, 5)));
    }
}
