/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_ports/mem_ops.h: endian-aware unaligned
// load/store helpers shared across modules.

use core::ffi::c_void;

#[cfg(any(feature = "decode", test))]
#[inline]
pub(crate) fn get_le16(bytes: [u8; 2]) -> u32 {
    u32::from(u16::from_le_bytes(bytes))
}

#[cfg(any(feature = "decode", test))]
#[inline]
pub(crate) fn get_le24(bytes: [u8; 3]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0])
}

#[inline]
pub(crate) fn get_le32(bytes: [u8; 4]) -> u32 {
    u32::from_le_bytes(bytes)
}

#[inline]
pub(crate) fn put_le16(val: i32) -> [u8; 2] {
    (val as u16).to_le_bytes()
}

#[inline]
pub(crate) fn put_le24(val: i32) -> [u8; 3] {
    let bytes = (val as u32).to_le_bytes();
    [bytes[0], bytes[1], bytes[2]]
}

#[inline]
pub(crate) fn put_le32(val: i32) -> [u8; 4] {
    (val as u32).to_le_bytes()
}

// SAFETY: caller guarantees `vmem` is non-null and points to at least 4
// readable, initialized bytes (no alignment requirement).
#[inline]
pub(crate) unsafe extern "C-unwind" fn mem_get_le32_as_int(vmem: *const c_void) -> u32 {
    get_le32(vmem.cast::<[u8; 4]>().read_unaligned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le16_le24_le32_round_trips() {
        for val in [0i32, 1, 0x7f, 0x80, 0x1234, 0xffff, -1, i32::MIN, i32::MAX] {
            let b16 = put_le16(val);
            assert_eq!(get_le16(b16), (val as u32) & 0xffff);
            assert_eq!(b16, [(val & 0xff) as u8, ((val >> 8) & 0xff) as u8]);

            let b24 = put_le24(val);
            assert_eq!(get_le24(b24), (val as u32) & 0xff_ffff);
            assert_eq!(
                b24,
                [
                    (val & 0xff) as u8,
                    ((val >> 8) & 0xff) as u8,
                    ((val >> 16) & 0xff) as u8,
                ]
            );

            let b32 = put_le32(val);
            assert_eq!(get_le32(b32), val as u32);
            assert_eq!(
                b32,
                [
                    (val & 0xff) as u8,
                    ((val >> 8) & 0xff) as u8,
                    ((val >> 16) & 0xff) as u8,
                    ((val >> 24) & 0xff) as u8,
                ]
            );
        }
    }

    #[test]
    fn mem_get_le32_as_int_unaligned_offsets() {
        let mut buf = [0u8; 16];
        let samples = [0x0000_0000u32, 0x0102_0304, 0xdead_beef, 0xffff_ffff];
        for (idx, &expected) in samples.iter().enumerate() {
            for offset in 0..8usize {
                buf.fill(0xCC);
                let bytes = put_le32(expected as i32);
                buf[offset..offset + 4].copy_from_slice(&bytes);
                // SAFETY: `buf[offset..offset + 4]` has 4 initialized readable bytes.
                let got = unsafe { mem_get_le32_as_int(buf.as_ptr().add(offset).cast()) };
                assert_eq!(got, expected, "sample {idx} at unaligned offset {offset}");
            }
        }
    }
}
