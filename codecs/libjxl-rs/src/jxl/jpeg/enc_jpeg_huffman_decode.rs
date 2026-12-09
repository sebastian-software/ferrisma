// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Huffman lookup table builder for the JPEG reader from
//! `lib/jxl/jpeg/enc_jpeg_huffman_decode.{h,cc}`.
//!
//! Translates `kJpegHuffmanRootTableBits`, `kJpegHuffmanLutSize`,
//! `HuffmanTableEntry`, `NextTableBitSize`, and `BuildJpegHuffmanTable`.
//! Slices and indices replace raw pointers; algorithm and table layout are
//! preserved verbatim.

use super::jpeg_data::{JPEG_HUFFMAN_ALPHABET_SIZE, JPEG_HUFFMAN_MAX_BIT_LENGTH};

pub const JPEG_HUFFMAN_ROOT_TABLE_BITS: usize = 8;
pub const JPEG_HUFFMAN_LUT_SIZE: usize = 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HuffmanTableEntry {
    pub bits: u8,
    pub value: u16,
}

impl Default for HuffmanTableEntry {
    fn default() -> Self {
        Self {
            bits: 0,
            value: 0xffff,
        }
    }
}

/// Returns the table width of the next 2nd level table.
fn next_table_bit_size(count: &[i32; JPEG_HUFFMAN_MAX_BIT_LENGTH + 1], mut len: usize) -> usize {
    let mut left: i32 = 1 << (len - JPEG_HUFFMAN_ROOT_TABLE_BITS);
    while len < JPEG_HUFFMAN_MAX_BIT_LENGTH {
        left -= count[len];
        if left <= 0 {
            break;
        }
        len += 1;
        left <<= 1;
    }
    len - JPEG_HUFFMAN_ROOT_TABLE_BITS
}

/// Builds a JPEG-style Huffman lookup table from the given counts and symbols.
pub fn build_jpeg_huffman_table(
    count: &[u32; JPEG_HUFFMAN_MAX_BIT_LENGTH + 1],
    symbols: &[u32; JPEG_HUFFMAN_ALPHABET_SIZE + 1],
    lut: &mut [HuffmanTableEntry],
) {
    let mut tmp_count = [0i32; JPEG_HUFFMAN_MAX_BIT_LENGTH + 1];
    let mut total_count = 0i32;
    for len in 1..=JPEG_HUFFMAN_MAX_BIT_LENGTH {
        tmp_count[len] = count[len] as i32;
        total_count += tmp_count[len];
    }

    let mut table_offset: usize = 0;
    let mut table_bits: usize = JPEG_HUFFMAN_ROOT_TABLE_BITS;
    let mut table_size: usize = 1 << table_bits;

    // Special case code with only one value.
    if total_count == 1 {
        let code = HuffmanTableEntry {
            bits: 0,
            value: symbols[0] as u16,
        };
        for entry in &mut lut[..table_size] {
            *entry = code;
        }
        return;
    }

    // Fill in root table.
    let mut key: usize = 0;
    let mut idx: usize = 0;
    for (len, count_entry) in tmp_count
        .iter_mut()
        .enumerate()
        .take(JPEG_HUFFMAN_ROOT_TABLE_BITS + 1)
        .skip(1)
    {
        while *count_entry > 0 {
            *count_entry -= 1;
            let code = HuffmanTableEntry {
                bits: len as u8,
                value: symbols[idx] as u16,
            };
            idx += 1;
            let reps = 1usize << (JPEG_HUFFMAN_ROOT_TABLE_BITS - len);
            for _ in 0..reps {
                lut[table_offset + key] = code;
                key += 1;
            }
        }
    }

    // Fill in 2nd level tables and add pointers to root table.
    table_offset += table_size;
    table_size = 0;
    let mut low: usize = 0;
    for len in (JPEG_HUFFMAN_ROOT_TABLE_BITS + 1)..=JPEG_HUFFMAN_MAX_BIT_LENGTH {
        while tmp_count[len] > 0 {
            tmp_count[len] -= 1;
            // Start a new sub-table if the previous one is full.
            if low >= table_size {
                table_offset += table_size;
                table_bits = next_table_bit_size(&tmp_count, len);
                table_size = 1 << table_bits;
                low = 0;
                lut[key].bits = (table_bits + JPEG_HUFFMAN_ROOT_TABLE_BITS) as u8;
                lut[key].value = (table_offset - key) as u16;
                key += 1;
            }
            let code = HuffmanTableEntry {
                bits: (len - JPEG_HUFFMAN_ROOT_TABLE_BITS) as u8,
                value: symbols[idx] as u16,
            };
            idx += 1;
            let reps = 1usize << (table_bits - usize::from(code.bits));
            for _ in 0..reps {
                lut[table_offset + low] = code;
                low += 1;
            }
        }
    }
}
