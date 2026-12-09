// Copyright 2010 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/write_bits.h.

#![forbid(unsafe_code)]

/// Writes `n_bits` least-significant bits of `bits` into `array` starting at
/// bit position `*pos`, advancing `*pos` by `n_bits`.
///
/// Mirrors `BrotliWriteBits` (little-endian path) in `c/enc/write_bits.h`,
/// including zeroing the ahead bytes in the 8-byte store window so subsequent
/// writes can OR directly into `array[*pos >> 3]`.
#[inline]
pub(crate) fn brotli_write_bits(n_bits: usize, bits: u64, pos: &mut usize, array: &mut [u8]) {
    debug_assert!(n_bits <= 56);
    debug_assert!(n_bits == 64 || (bits >> n_bits) == 0);
    let byte_pos = *pos >> 3;
    let v = (array[byte_pos] as u64) | (bits << (*pos & 7));
    let bytes = v.to_le_bytes();
    let avail = array.len() - byte_pos;
    if avail >= 8 {
        array[byte_pos..byte_pos + 8].copy_from_slice(&bytes);
    } else {
        array[byte_pos..byte_pos + avail].copy_from_slice(&bytes[..avail]);
    }
    *pos += n_bits;
}

/// Clears the byte at `pos >> 3` before starting bit writes at byte-aligned `pos`.
#[inline]
pub(crate) fn brotli_write_bits_prepare_storage(pos: usize, array: &mut [u8]) {
    debug_assert!((pos & 7) == 0);
    array[pos >> 3] = 0;
}
