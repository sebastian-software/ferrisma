// Copyright 2014 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/brotli_bit_stream.{h,c} and
// c/enc/block_encoder_inc.h.

#![forbid(unsafe_code)]

use super::super::constants::{
    BROTLI_CODE_LENGTH_CODES, BROTLI_DISTANCE_CONTEXT_BITS, BROTLI_LARGE_MAX_DISTANCE_BITS,
    BROTLI_LITERAL_CONTEXT_BITS, BROTLI_MAX_BLOCK_TYPE_SYMBOLS, BROTLI_MAX_CONTEXT_MAP_SYMBOLS,
    BROTLI_NUM_BLOCK_LEN_SYMBOLS, BROTLI_NUM_COMMAND_SYMBOLS, BROTLI_NUM_LITERAL_SYMBOLS,
    BROTLI_PREFIX_CODE_RANGES, BROTLI_REPEAT_PREVIOUS_CODE_LENGTH, BROTLI_REPEAT_ZERO_CODE_LENGTH,
    brotli_distance_alphabet_size,
};
use super::command::{
    Command, get_copy_base, get_copy_extra, get_copy_length_code, get_insert_base,
    get_insert_extra, get_insert_length_code,
};
use super::entropy_encode::{
    HuffmanTree, brotli_convert_bit_depths_to_symbols, brotli_create_huffman_tree,
    brotli_set_depth, brotli_write_huffman_tree, sort_huffman_tree_items,
};
use super::entropy_encode_static::{
    K_CODE_LENGTH_BITS, K_CODE_LENGTH_DEPTH, K_NON_ZERO_REPS_BITS, K_NON_ZERO_REPS_DEPTH,
    K_STATIC_COMMAND_CODE_BITS, K_STATIC_COMMAND_CODE_DEPTH, K_STATIC_DISTANCE_CODE_BITS,
    K_STATIC_DISTANCE_CODE_DEPTH, K_ZERO_REPS_BITS, K_ZERO_REPS_DEPTH,
    store_static_code_length_code, store_static_command_huffman_tree,
    store_static_distance_huffman_tree,
};
use super::fast_log::log2_floor_non_zero;
use super::histogram::{
    BROTLI_NUM_HISTOGRAM_DISTANCE_SYMBOLS, ContextType, Histogram, HistogramCommand,
    HistogramDistance, HistogramLiteral, brotli_context,
};
use super::memory::{EncBuf, EncMemoryManager};
use super::metablock::MetaBlockSplit;
use super::params::BrotliEncoderParams;
use super::write_bits::{brotli_write_bits, brotli_write_bits_prepare_storage};

pub(crate) const MAX_HUFFMAN_TREE_SIZE: usize = 2 * (BROTLI_NUM_COMMAND_SYMBOLS as usize) + 1;
pub(crate) const MAX_SIMPLE_DISTANCE_ALPHABET_SIZE: usize =
    brotli_distance_alphabet_size(0, 0, BROTLI_LARGE_MAX_DISTANCE_BITS) as usize;

#[inline]
fn block_length_prefix_code(len: u32) -> u32 {
    let mut code = if len >= 177 {
        if len >= 753 { 20 } else { 14 }
    } else if len >= 41 {
        7
    } else {
        0
    };
    while code < (BROTLI_NUM_BLOCK_LEN_SYMBOLS - 1)
        && len >= u32::from(BROTLI_PREFIX_CODE_RANGES[(code + 1) as usize].offset)
    {
        code += 1;
    }
    code
}

#[inline]
fn get_block_length_prefix_code(len: u32) -> (usize, u32, u32) {
    let code = block_length_prefix_code(len) as usize;
    let n_extra = u32::from(BROTLI_PREFIX_CODE_RANGES[code].nbits);
    let extra = len - u32::from(BROTLI_PREFIX_CODE_RANGES[code].offset);
    (code, n_extra, extra)
}

#[derive(Clone, Copy)]
struct BlockTypeCodeCalculator {
    last_type: usize,
    second_last_type: usize,
}

impl BlockTypeCodeCalculator {
    fn new() -> Self {
        Self {
            last_type: 1,
            second_last_type: 0,
        }
    }

    #[inline]
    fn next_block_type_code(&mut self, block_type: u8) -> usize {
        let bt = block_type as usize;
        let type_code = if bt == self.last_type + 1 {
            1
        } else if bt == self.second_last_type {
            0
        } else {
            bt + 2
        };
        self.second_last_type = self.last_type;
        self.last_type = bt;
        type_code
    }
}

fn brotli_encode_mlen(length: usize) -> (u64, usize, u64) {
    let lg = if length == 1 {
        1usize
    } else {
        (log2_floor_non_zero(length - 1) + 1) as usize
    };
    let mnibbles = (if lg < 16 { 16 } else { lg + 3 }) / 4;
    debug_assert!(length > 0 && length <= (1 << 24) && lg <= 24);
    ((length - 1) as u64, mnibbles * 4, (mnibbles - 4) as u64)
}

#[inline]
fn store_command_extra(cmd: &Command, storage_ix: &mut usize, storage: &mut [u8]) {
    let copylen_code = cmd.copy_len_code();
    let inscode = get_insert_length_code(cmd.insert_len as usize);
    let copycode = get_copy_length_code(copylen_code as usize);
    let insnumextra = get_insert_extra(inscode);
    let insextraval = u64::from(cmd.insert_len - get_insert_base(inscode));
    let copyextraval = u64::from(copylen_code - get_copy_base(copycode));
    let bits = (copyextraval << insnumextra) | insextraval;
    brotli_write_bits(
        (insnumextra + get_copy_extra(copycode)) as usize,
        bits,
        storage_ix,
        storage,
    );
}

#[derive(Clone, Copy)]
struct BlockSplitCode {
    type_code_calculator: BlockTypeCodeCalculator,
    type_depths: [u8; BROTLI_MAX_BLOCK_TYPE_SYMBOLS as usize],
    type_bits: [u16; BROTLI_MAX_BLOCK_TYPE_SYMBOLS as usize],
    length_depths: [u8; BROTLI_NUM_BLOCK_LEN_SYMBOLS as usize],
    length_bits: [u16; BROTLI_NUM_BLOCK_LEN_SYMBOLS as usize],
}

impl BlockSplitCode {
    fn new() -> Self {
        Self {
            type_code_calculator: BlockTypeCodeCalculator::new(),
            type_depths: [0; BROTLI_MAX_BLOCK_TYPE_SYMBOLS as usize],
            type_bits: [0; BROTLI_MAX_BLOCK_TYPE_SYMBOLS as usize],
            length_depths: [0; BROTLI_NUM_BLOCK_LEN_SYMBOLS as usize],
            length_bits: [0; BROTLI_NUM_BLOCK_LEN_SYMBOLS as usize],
        }
    }
}

fn store_var_len_uint8(n: usize, storage_ix: &mut usize, storage: &mut [u8]) {
    if n == 0 {
        brotli_write_bits(1, 0, storage_ix, storage);
    } else {
        let nbits = log2_floor_non_zero(n) as usize;
        brotli_write_bits(1, 1, storage_ix, storage);
        brotli_write_bits(3, nbits as u64, storage_ix, storage);
        brotli_write_bits(nbits, (n - (1usize << nbits)) as u64, storage_ix, storage);
    }
}

fn store_compressed_meta_block_header(
    is_final_block: bool,
    length: usize,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    brotli_write_bits(1, u64::from(is_final_block), storage_ix, storage);
    if is_final_block {
        brotli_write_bits(1, 0, storage_ix, storage);
    }
    let (lenbits, nlenbits, nibblesbits) = brotli_encode_mlen(length);
    brotli_write_bits(2, nibblesbits, storage_ix, storage);
    brotli_write_bits(nlenbits, lenbits, storage_ix, storage);
    if !is_final_block {
        brotli_write_bits(1, 0, storage_ix, storage);
    }
}

fn brotli_store_uncompressed_meta_block_header(
    length: usize,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    brotli_write_bits(1, 0, storage_ix, storage);
    let (lenbits, nlenbits, nibblesbits) = brotli_encode_mlen(length);
    brotli_write_bits(2, nibblesbits, storage_ix, storage);
    brotli_write_bits(nlenbits, lenbits, storage_ix, storage);
    brotli_write_bits(1, 1, storage_ix, storage);
}

fn brotli_store_huffman_tree_of_huffman_tree_to_bit_mask(
    num_codes: i32,
    code_length_bitdepth: &[u8],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    const K_STORAGE_ORDER: [usize; BROTLI_CODE_LENGTH_CODES as usize] =
        [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    const K_HUFFMAN_BIT_LENGTH_SYMBOLS: [u8; 6] = [0, 7, 3, 2, 1, 15];
    const K_HUFFMAN_BIT_LENGTH_BIT_LENGTHS: [u8; 6] = [2, 4, 3, 2, 2, 4];

    let mut skip_some = 0usize;
    let mut codes_to_store = BROTLI_CODE_LENGTH_CODES as usize;
    if num_codes > 1 {
        while codes_to_store > 0 {
            if code_length_bitdepth[K_STORAGE_ORDER[codes_to_store - 1]] != 0 {
                break;
            }
            codes_to_store -= 1;
        }
    }
    if code_length_bitdepth[K_STORAGE_ORDER[0]] == 0
        && code_length_bitdepth[K_STORAGE_ORDER[1]] == 0
    {
        skip_some = 2;
        if code_length_bitdepth[K_STORAGE_ORDER[2]] == 0 {
            skip_some = 3;
        }
    }
    brotli_write_bits(2, skip_some as u64, storage_ix, storage);
    for &order_idx in &K_STORAGE_ORDER[skip_some..codes_to_store] {
        let l = code_length_bitdepth[order_idx] as usize;
        brotli_write_bits(
            K_HUFFMAN_BIT_LENGTH_BIT_LENGTHS[l] as usize,
            u64::from(K_HUFFMAN_BIT_LENGTH_SYMBOLS[l]),
            storage_ix,
            storage,
        );
    }
}

fn brotli_store_huffman_tree_to_bit_mask(
    huffman_tree_size: usize,
    huffman_tree: &[u8],
    huffman_tree_extra_bits: &[u8],
    code_length_bitdepth: &[u8],
    code_length_bitdepth_symbols: &[u16],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    for i in 0..huffman_tree_size {
        let ix = huffman_tree[i] as usize;
        brotli_write_bits(
            code_length_bitdepth[ix] as usize,
            u64::from(code_length_bitdepth_symbols[ix]),
            storage_ix,
            storage,
        );
        if ix == BROTLI_REPEAT_PREVIOUS_CODE_LENGTH as usize {
            brotli_write_bits(
                2,
                u64::from(huffman_tree_extra_bits[i]),
                storage_ix,
                storage,
            );
        } else if ix == BROTLI_REPEAT_ZERO_CODE_LENGTH as usize {
            brotli_write_bits(
                3,
                u64::from(huffman_tree_extra_bits[i]),
                storage_ix,
                storage,
            );
        }
    }
}

fn store_simple_huffman_tree(
    depths: &[u8],
    symbols: &mut [usize; 4],
    num_symbols: usize,
    max_bits: usize,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    brotli_write_bits(2, 1, storage_ix, storage);
    brotli_write_bits(2, (num_symbols - 1) as u64, storage_ix, storage);

    for i in 0..num_symbols {
        for j in (i + 1)..num_symbols {
            if depths[symbols[j]] < depths[symbols[i]] {
                symbols.swap(j, i);
            }
        }
    }

    if num_symbols == 2 {
        brotli_write_bits(max_bits, symbols[0] as u64, storage_ix, storage);
        brotli_write_bits(max_bits, symbols[1] as u64, storage_ix, storage);
    } else if num_symbols == 3 {
        brotli_write_bits(max_bits, symbols[0] as u64, storage_ix, storage);
        brotli_write_bits(max_bits, symbols[1] as u64, storage_ix, storage);
        brotli_write_bits(max_bits, symbols[2] as u64, storage_ix, storage);
    } else {
        brotli_write_bits(max_bits, symbols[0] as u64, storage_ix, storage);
        brotli_write_bits(max_bits, symbols[1] as u64, storage_ix, storage);
        brotli_write_bits(max_bits, symbols[2] as u64, storage_ix, storage);
        brotli_write_bits(max_bits, symbols[3] as u64, storage_ix, storage);
        brotli_write_bits(
            1,
            if depths[symbols[0]] == 1 { 1 } else { 0 },
            storage_ix,
            storage,
        );
    }
}

pub(crate) fn brotli_store_huffman_tree(
    depths: &[u8],
    num: usize,
    tree: &mut [HuffmanTree],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let mut huffman_tree = [0u8; BROTLI_NUM_COMMAND_SYMBOLS as usize];
    let mut huffman_tree_extra_bits = [0u8; BROTLI_NUM_COMMAND_SYMBOLS as usize];
    let mut huffman_tree_size = 0usize;
    let mut code_length_bitdepth = [0u8; BROTLI_CODE_LENGTH_CODES as usize];
    let mut code_length_bitdepth_symbols = [0u16; BROTLI_CODE_LENGTH_CODES as usize];
    let mut huffman_tree_histogram = [0u32; BROTLI_CODE_LENGTH_CODES as usize];
    let mut num_codes = 0i32;
    let mut code = 0usize;

    debug_assert!(num <= BROTLI_NUM_COMMAND_SYMBOLS as usize);

    brotli_write_huffman_tree(
        depths,
        num,
        &mut huffman_tree_size,
        &mut huffman_tree,
        &mut huffman_tree_extra_bits,
    );

    for &sym in &huffman_tree[..huffman_tree_size] {
        huffman_tree_histogram[sym as usize] += 1;
    }

    for (i, &h) in huffman_tree_histogram.iter().enumerate() {
        if h != 0 {
            if num_codes == 0 {
                code = i;
                num_codes = 1;
            } else if num_codes == 1 {
                num_codes = 2;
                break;
            }
        }
    }

    brotli_create_huffman_tree(
        &huffman_tree_histogram,
        BROTLI_CODE_LENGTH_CODES as usize,
        5,
        tree,
        &mut code_length_bitdepth,
    );
    brotli_convert_bit_depths_to_symbols(
        &code_length_bitdepth,
        BROTLI_CODE_LENGTH_CODES as usize,
        &mut code_length_bitdepth_symbols,
    );

    brotli_store_huffman_tree_of_huffman_tree_to_bit_mask(
        num_codes,
        &code_length_bitdepth,
        storage_ix,
        storage,
    );

    if num_codes == 1 {
        code_length_bitdepth[code] = 0;
    }

    brotli_store_huffman_tree_to_bit_mask(
        huffman_tree_size,
        &huffman_tree,
        &huffman_tree_extra_bits,
        &code_length_bitdepth,
        &code_length_bitdepth_symbols,
        storage_ix,
        storage,
    );
}

#[allow(clippy::too_many_arguments)]
fn build_and_store_huffman_tree(
    histogram: &[u32],
    histogram_length: usize,
    alphabet_size: usize,
    tree: &mut [HuffmanTree],
    depth: &mut [u8],
    bits: &mut [u16],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let mut count = 0usize;
    let mut s4 = [0usize; 4];
    for (i, &h) in histogram[..histogram_length].iter().enumerate() {
        if h != 0 {
            if count < 4 {
                s4[count] = i;
            } else if count > 4 {
                break;
            }
            count += 1;
        }
    }

    let mut max_bits = 0usize;
    let mut max_bits_counter = alphabet_size - 1;
    while max_bits_counter != 0 {
        max_bits_counter >>= 1;
        max_bits += 1;
    }

    if count <= 1 {
        brotli_write_bits(4, 1, storage_ix, storage);
        brotli_write_bits(max_bits, s4[0] as u64, storage_ix, storage);
        depth[s4[0]] = 0;
        bits[s4[0]] = 0;
        return;
    }

    depth[..histogram_length].fill(0);
    brotli_create_huffman_tree(histogram, histogram_length, 15, tree, depth);
    brotli_convert_bit_depths_to_symbols(depth, histogram_length, bits);

    if count <= 4 {
        store_simple_huffman_tree(depth, &mut s4, count, max_bits, storage_ix, storage);
    } else {
        brotli_store_huffman_tree(depth, histogram_length, tree, storage_ix, storage);
    }
}

#[inline]
fn sort_huffman_tree_fast(v0: &HuffmanTree, v1: &HuffmanTree) -> bool {
    v0.total_count < v1.total_count
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_build_and_store_huffman_tree_fast(
    tree: &mut [HuffmanTree],
    histogram: &[u32],
    histogram_total: usize,
    max_bits: usize,
    depth: &mut [u8],
    bits: &mut [u16],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let mut count = 0usize;
    let mut symbols = [0usize; 4];
    let mut length = 0usize;
    let mut total = histogram_total;
    while total != 0 {
        if histogram[length] != 0 {
            if count < 4 {
                symbols[count] = length;
            }
            count += 1;
            total -= histogram[length] as usize;
        }
        length += 1;
    }

    if count <= 1 {
        brotli_write_bits(4, 1, storage_ix, storage);
        brotli_write_bits(max_bits, symbols[0] as u64, storage_ix, storage);
        depth[symbols[0]] = 0;
        bits[symbols[0]] = 0;
        return;
    }

    depth[..length].fill(0);
    let sentinel = HuffmanTree::new(u32::MAX, -1, -1);
    let mut count_limit = 1u32;
    loop {
        let mut n = 0usize;
        let mut l = length;
        while l != 0 {
            l -= 1;
            if histogram[l] != 0 {
                let c = if histogram[l] >= count_limit {
                    histogram[l]
                } else {
                    count_limit
                };
                tree[n] = HuffmanTree::new(c, -1, l as i16);
                n += 1;
            }
        }
        sort_huffman_tree_items(&mut tree[..n], sort_huffman_tree_fast);
        tree[n] = sentinel;
        tree[n + 1] = sentinel;
        let mut i = 0usize;
        let mut j = n + 1;
        for node_idx in (n + 2)..(2 * n + 1) {
            let left = if tree[i].total_count <= tree[j].total_count {
                let r = i;
                i += 1;
                r
            } else {
                let r = j;
                j += 1;
                r
            };
            let right = if tree[i].total_count <= tree[j].total_count {
                let r = i;
                i += 1;
                r
            } else {
                let r = j;
                j += 1;
                r
            };
            tree[node_idx - 1].total_count =
                tree[left].total_count.wrapping_add(tree[right].total_count);
            tree[node_idx - 1].index_left = left as i16;
            tree[node_idx - 1].index_right_or_value = right as i16;
            tree[node_idx] = sentinel;
        }
        if brotli_set_depth((2 * n - 1) as i32, tree, depth, 14) {
            break;
        }
        count_limit = count_limit.wrapping_mul(2);
    }

    brotli_convert_bit_depths_to_symbols(depth, length, bits);
    if count <= 4 {
        brotli_write_bits(2, 1, storage_ix, storage);
        brotli_write_bits(2, (count - 1) as u64, storage_ix, storage);
        for i in 0..count {
            for j in (i + 1)..count {
                if depth[symbols[j]] < depth[symbols[i]] {
                    symbols.swap(j, i);
                }
            }
        }
        if count == 2 {
            brotli_write_bits(max_bits, symbols[0] as u64, storage_ix, storage);
            brotli_write_bits(max_bits, symbols[1] as u64, storage_ix, storage);
        } else if count == 3 {
            brotli_write_bits(max_bits, symbols[0] as u64, storage_ix, storage);
            brotli_write_bits(max_bits, symbols[1] as u64, storage_ix, storage);
            brotli_write_bits(max_bits, symbols[2] as u64, storage_ix, storage);
        } else {
            brotli_write_bits(max_bits, symbols[0] as u64, storage_ix, storage);
            brotli_write_bits(max_bits, symbols[1] as u64, storage_ix, storage);
            brotli_write_bits(max_bits, symbols[2] as u64, storage_ix, storage);
            brotli_write_bits(max_bits, symbols[3] as u64, storage_ix, storage);
            brotli_write_bits(
                1,
                if depth[symbols[0]] == 1 { 1 } else { 0 },
                storage_ix,
                storage,
            );
        }
    } else {
        let mut previous_value = 8u8;
        store_static_code_length_code(storage_ix, storage);
        let mut i = 0usize;
        while i < length {
            let value = depth[i];
            let mut reps = 1usize;
            let mut k = i + 1;
            while k < length && depth[k] == value {
                reps += 1;
                k += 1;
            }
            i += reps;
            if value == 0 {
                brotli_write_bits(
                    K_ZERO_REPS_DEPTH[reps] as usize,
                    K_ZERO_REPS_BITS[reps],
                    storage_ix,
                    storage,
                );
            } else {
                if previous_value != value {
                    brotli_write_bits(
                        K_CODE_LENGTH_DEPTH[value as usize] as usize,
                        u64::from(K_CODE_LENGTH_BITS[value as usize]),
                        storage_ix,
                        storage,
                    );
                    reps -= 1;
                }
                if reps < 3 {
                    while reps != 0 {
                        reps -= 1;
                        brotli_write_bits(
                            K_CODE_LENGTH_DEPTH[value as usize] as usize,
                            u64::from(K_CODE_LENGTH_BITS[value as usize]),
                            storage_ix,
                            storage,
                        );
                    }
                } else {
                    reps -= 3;
                    brotli_write_bits(
                        K_NON_ZERO_REPS_DEPTH[reps] as usize,
                        K_NON_ZERO_REPS_BITS[reps],
                        storage_ix,
                        storage,
                    );
                }
                previous_value = value;
            }
        }
    }
}

fn index_of(v: &[u8], value: u8) -> usize {
    for (i, &b) in v.iter().enumerate() {
        if b == value {
            return i;
        }
    }
    v.len()
}

fn move_to_front(v: &mut [u8], index: usize) {
    let value = v[index];
    for i in (1..=index).rev() {
        v[i] = v[i - 1];
    }
    v[0] = value;
}

fn move_to_front_transform(v_in: &[u32], v_out: &mut [u32]) {
    let v_size = v_in.len();
    if v_size == 0 {
        return;
    }
    let mut mtf = [0u8; 256];
    let mut max_value = v_in[0];
    for &val in &v_in[1..] {
        if val > max_value {
            max_value = val;
        }
    }
    debug_assert!(max_value < 256);
    let mtf_size = (max_value as usize) + 1;
    for (i, slot) in mtf[..mtf_size].iter_mut().enumerate() {
        *slot = i as u8;
    }
    for i in 0..v_size {
        let index = index_of(&mtf[..mtf_size], v_in[i] as u8);
        debug_assert!(index < mtf_size);
        v_out[i] = index as u32;
        move_to_front(&mut mtf[..mtf_size], index);
    }
}

fn run_length_code_zeros(
    in_size: usize,
    v: &mut [u32],
    out_size: &mut usize,
    max_run_length_prefix: &mut u32,
) {
    let mut max_reps = 0u32;
    let mut i = 0usize;
    while i < in_size {
        let mut reps = 0u32;
        while i < in_size && v[i] != 0 {
            i += 1;
        }
        while i < in_size && v[i] == 0 {
            reps += 1;
            i += 1;
        }
        max_reps = max_reps.max(reps);
    }
    let mut max_prefix = if max_reps > 0 {
        log2_floor_non_zero(max_reps as usize)
    } else {
        0
    };
    max_prefix = max_prefix.min(*max_run_length_prefix);
    *max_run_length_prefix = max_prefix;
    *out_size = 0;
    i = 0;
    while i < in_size {
        debug_assert!(*out_size <= i);
        if v[i] != 0 {
            v[*out_size] = v[i] + *max_run_length_prefix;
            i += 1;
            *out_size += 1;
        } else {
            let mut reps = 1u32;
            let mut k = i + 1;
            while k < in_size && v[k] == 0 {
                reps += 1;
                k += 1;
            }
            i += reps as usize;
            while reps != 0 {
                if reps < (2u32 << max_prefix) {
                    let run_length_prefix = log2_floor_non_zero(reps as usize);
                    let extra_bits = reps - (1u32 << run_length_prefix);
                    v[*out_size] = run_length_prefix + (extra_bits << 9);
                    *out_size += 1;
                    break;
                } else {
                    let extra_bits = (1u32 << max_prefix) - 1;
                    v[*out_size] = max_prefix + (extra_bits << 9);
                    reps -= (2u32 << max_prefix) - 1;
                    *out_size += 1;
                }
            }
        }
    }
}

const SYMBOL_BITS: u32 = 9;

struct EncodeContextMapArena {
    histogram: [u32; BROTLI_MAX_CONTEXT_MAP_SYMBOLS as usize],
    depths: [u8; BROTLI_MAX_CONTEXT_MAP_SYMBOLS as usize],
    bits: [u16; BROTLI_MAX_CONTEXT_MAP_SYMBOLS as usize],
}

impl EncodeContextMapArena {
    fn new() -> Self {
        Self {
            histogram: [0; BROTLI_MAX_CONTEXT_MAP_SYMBOLS as usize],
            depths: [0; BROTLI_MAX_CONTEXT_MAP_SYMBOLS as usize],
            bits: [0; BROTLI_MAX_CONTEXT_MAP_SYMBOLS as usize],
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn encode_context_map(
    m: &mut EncMemoryManager,
    arena: &mut EncodeContextMapArena,
    context_map: &[u32],
    num_clusters: usize,
    tree: &mut [HuffmanTree],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let context_map_size = context_map.len();
    let mut max_run_length_prefix = 6u32;
    let mut num_rle_symbols = 0usize;
    const K_SYMBOL_MASK: u32 = (1u32 << SYMBOL_BITS) - 1;

    store_var_len_uint8(num_clusters - 1, storage_ix, storage);
    if num_clusters == 1 {
        return;
    }

    let mut rle_symbols = m.alloc::<u32>(context_map_size);
    if m.is_oom() {
        return;
    }
    move_to_front_transform(context_map, rle_symbols.as_mut_slice());
    run_length_code_zeros(
        context_map_size,
        rle_symbols.as_mut_slice(),
        &mut num_rle_symbols,
        &mut max_run_length_prefix,
    );
    arena.histogram.fill(0);
    for &sym in &rle_symbols.as_slice()[..num_rle_symbols] {
        arena.histogram[(sym & K_SYMBOL_MASK) as usize] += 1;
    }
    let use_rle = max_run_length_prefix > 0;
    brotli_write_bits(1, u64::from(use_rle), storage_ix, storage);
    if use_rle {
        brotli_write_bits(4, u64::from(max_run_length_prefix - 1), storage_ix, storage);
    }
    let alpha = num_clusters + (max_run_length_prefix as usize);
    build_and_store_huffman_tree(
        &arena.histogram,
        alpha,
        alpha,
        tree,
        &mut arena.depths,
        &mut arena.bits,
        storage_ix,
        storage,
    );
    for &sym in &rle_symbols.as_slice()[..num_rle_symbols] {
        let rle_symbol = sym & K_SYMBOL_MASK;
        let extra_bits_val = sym >> SYMBOL_BITS;
        brotli_write_bits(
            arena.depths[rle_symbol as usize] as usize,
            u64::from(arena.bits[rle_symbol as usize]),
            storage_ix,
            storage,
        );
        if rle_symbol > 0 && rle_symbol <= max_run_length_prefix {
            brotli_write_bits(
                rle_symbol as usize,
                u64::from(extra_bits_val),
                storage_ix,
                storage,
            );
        }
    }
    brotli_write_bits(1, 1, storage_ix, storage);
    m.free(&mut rle_symbols);
}

#[inline]
fn store_block_switch(
    code: &mut BlockSplitCode,
    block_len: u32,
    block_type: u8,
    is_first_block: bool,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let typecode = code.type_code_calculator.next_block_type_code(block_type);
    if !is_first_block {
        brotli_write_bits(
            code.type_depths[typecode] as usize,
            u64::from(code.type_bits[typecode]),
            storage_ix,
            storage,
        );
    }
    let (lencode, len_nextra, len_extra) = get_block_length_prefix_code(block_len);
    brotli_write_bits(
        code.length_depths[lencode] as usize,
        u64::from(code.length_bits[lencode]),
        storage_ix,
        storage,
    );
    brotli_write_bits(
        len_nextra as usize,
        u64::from(len_extra),
        storage_ix,
        storage,
    );
}

#[allow(clippy::too_many_arguments)]
fn build_and_store_block_split_code(
    types: &[u8],
    lengths: &[u32],
    num_blocks: usize,
    num_types: usize,
    tree: &mut [HuffmanTree],
    code: &mut BlockSplitCode,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let mut type_histo = [0u32; BROTLI_MAX_BLOCK_TYPE_SYMBOLS as usize];
    let mut length_histo = [0u32; BROTLI_NUM_BLOCK_LEN_SYMBOLS as usize];
    let mut calc = BlockTypeCodeCalculator::new();
    for i in 0..num_blocks {
        let type_code = calc.next_block_type_code(types[i]);
        if i != 0 {
            type_histo[type_code] += 1;
        }
        length_histo[block_length_prefix_code(lengths[i]) as usize] += 1;
    }
    store_var_len_uint8(num_types - 1, storage_ix, storage);
    if num_types > 1 {
        build_and_store_huffman_tree(
            &type_histo,
            num_types + 2,
            num_types + 2,
            tree,
            &mut code.type_depths,
            &mut code.type_bits,
            storage_ix,
            storage,
        );
        build_and_store_huffman_tree(
            &length_histo,
            BROTLI_NUM_BLOCK_LEN_SYMBOLS as usize,
            BROTLI_NUM_BLOCK_LEN_SYMBOLS as usize,
            tree,
            &mut code.length_depths,
            &mut code.length_bits,
            storage_ix,
            storage,
        );
        store_block_switch(code, lengths[0], types[0], true, storage_ix, storage);
    }
}

fn store_trivial_context_map(
    arena: &mut EncodeContextMapArena,
    num_types: usize,
    context_bits: usize,
    tree: &mut [HuffmanTree],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    store_var_len_uint8(num_types - 1, storage_ix, storage);
    if num_types > 1 {
        let repeat_code = context_bits - 1;
        let repeat_bits = (1usize << repeat_code) - 1;
        let alphabet_size = num_types + repeat_code;
        arena.histogram[..alphabet_size].fill(0);
        brotli_write_bits(1, 1, storage_ix, storage);
        brotli_write_bits(4, (repeat_code - 1) as u64, storage_ix, storage);
        arena.histogram[repeat_code] = num_types as u32;
        arena.histogram[0] = 1;
        for h in &mut arena.histogram[context_bits..alphabet_size] {
            *h = 1;
        }
        build_and_store_huffman_tree(
            &arena.histogram,
            alphabet_size,
            alphabet_size,
            tree,
            &mut arena.depths,
            &mut arena.bits,
            storage_ix,
            storage,
        );
        for i in 0..num_types {
            let code = if i == 0 { 0 } else { i + context_bits - 1 };
            brotli_write_bits(
                arena.depths[code] as usize,
                u64::from(arena.bits[code]),
                storage_ix,
                storage,
            );
            brotli_write_bits(
                arena.depths[repeat_code] as usize,
                u64::from(arena.bits[repeat_code]),
                storage_ix,
                storage,
            );
            brotli_write_bits(repeat_code, repeat_bits as u64, storage_ix, storage);
        }
        brotli_write_bits(1, 1, storage_ix, storage);
    }
}

struct BlockEncoder<'a> {
    histogram_length: usize,
    num_block_types: usize,
    block_types: &'a [u8],
    block_lengths: &'a [u32],
    num_blocks: usize,
    block_split_code: BlockSplitCode,
    block_ix: usize,
    block_len: usize,
    entropy_ix: usize,
    depths: EncBuf<u8>,
    bits: EncBuf<u16>,
}

impl<'a> BlockEncoder<'a> {
    fn new(
        histogram_length: usize,
        num_block_types: usize,
        block_types: &'a [u8],
        block_lengths: &'a [u32],
        num_blocks: usize,
    ) -> Self {
        Self {
            histogram_length,
            num_block_types,
            block_types,
            block_lengths,
            num_blocks,
            block_split_code: BlockSplitCode::new(),
            block_ix: 0,
            block_len: if num_blocks == 0 {
                0
            } else {
                block_lengths[0] as usize
            },
            entropy_ix: 0,
            depths: EncBuf::empty(),
            bits: EncBuf::empty(),
        }
    }

    fn cleanup(&mut self, m: &mut EncMemoryManager) {
        m.free(&mut self.depths);
        m.free(&mut self.bits);
    }

    fn build_and_store_block_switch_entropy_codes(
        &mut self,
        tree: &mut [HuffmanTree],
        storage_ix: &mut usize,
        storage: &mut [u8],
    ) {
        build_and_store_block_split_code(
            self.block_types,
            self.block_lengths,
            self.num_blocks,
            self.num_block_types,
            tree,
            &mut self.block_split_code,
            storage_ix,
            storage,
        );
    }

    fn build_and_store_entropy_codes<const N: usize>(
        &mut self,
        m: &mut EncMemoryManager,
        histograms: &[Histogram<N>],
        alphabet_size: usize,
        tree: &mut [HuffmanTree],
        storage_ix: &mut usize,
        storage: &mut [u8],
    ) {
        let histograms_size = histograms.len();
        let table_size = histograms_size * self.histogram_length;
        self.depths = m.alloc::<u8>(table_size);
        self.bits = m.alloc::<u16>(table_size);
        if m.is_oom() {
            return;
        }
        for (i, histo) in histograms.iter().enumerate() {
            let ix = i * self.histogram_length;
            build_and_store_huffman_tree(
                &histo.data,
                self.histogram_length,
                alphabet_size,
                tree,
                &mut self.depths[ix..ix + self.histogram_length],
                &mut self.bits[ix..ix + self.histogram_length],
                storage_ix,
                storage,
            );
        }
    }

    #[inline]
    fn store_symbol(&mut self, symbol: usize, storage_ix: &mut usize, storage: &mut [u8]) {
        if self.block_len == 0 {
            self.block_ix += 1;
            let block_len = self.block_lengths[self.block_ix];
            let block_type = self.block_types[self.block_ix];
            self.block_len = block_len as usize;
            self.entropy_ix = (block_type as usize) * self.histogram_length;
            store_block_switch(
                &mut self.block_split_code,
                block_len,
                block_type,
                false,
                storage_ix,
                storage,
            );
        }
        self.block_len -= 1;
        let ix = self.entropy_ix + symbol;
        brotli_write_bits(
            self.depths[ix] as usize,
            u64::from(self.bits[ix]),
            storage_ix,
            storage,
        );
    }

    #[inline]
    fn store_symbol_with_context(
        &mut self,
        symbol: usize,
        context: usize,
        context_map: &[u32],
        storage_ix: &mut usize,
        storage: &mut [u8],
        context_bits: usize,
    ) {
        if self.block_len == 0 {
            self.block_ix += 1;
            let block_len = self.block_lengths[self.block_ix];
            let block_type = self.block_types[self.block_ix];
            self.block_len = block_len as usize;
            self.entropy_ix = (block_type as usize) << context_bits;
            store_block_switch(
                &mut self.block_split_code,
                block_len,
                block_type,
                false,
                storage_ix,
                storage,
            );
        }
        self.block_len -= 1;
        let histo_ix = context_map[self.entropy_ix + context] as usize;
        let ix = histo_ix * self.histogram_length + symbol;
        brotli_write_bits(
            self.depths[ix] as usize,
            u64::from(self.bits[ix]),
            storage_ix,
            storage,
        );
    }
}

#[inline]
fn jump_to_byte_boundary(storage_ix: &mut usize, storage: &mut [u8]) {
    *storage_ix = (*storage_ix + 7) & !7;
    storage[*storage_ix >> 3] = 0;
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_store_meta_block(
    m: &mut EncMemoryManager,
    input: &[u8],
    start_pos: usize,
    length: usize,
    mask: usize,
    mut prev_byte: u8,
    mut prev_byte2: u8,
    is_last: bool,
    params: &BrotliEncoderParams,
    literal_context_mode: ContextType,
    commands: &[Command],
    mb: &MetaBlockSplit,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let mut pos = start_pos;
    let num_distance_symbols = params.dist.alphabet_size_max as usize;
    let num_effective_distance_symbols = params.dist.alphabet_size_limit as usize;
    debug_assert!(num_effective_distance_symbols <= BROTLI_NUM_HISTOGRAM_DISTANCE_SYMBOLS);

    store_compressed_meta_block_header(is_last, length, storage_ix, storage);

    let mut tree = m.alloc::<HuffmanTree>(MAX_HUFFMAN_TREE_SIZE);
    if m.is_oom() {
        return;
    }

    let mut literal_enc = BlockEncoder::new(
        BROTLI_NUM_LITERAL_SYMBOLS as usize,
        mb.literal_split.num_types,
        mb.literal_split.types.as_slice(),
        mb.literal_split.lengths.as_slice(),
        mb.literal_split.num_blocks,
    );
    let mut command_enc = BlockEncoder::new(
        BROTLI_NUM_COMMAND_SYMBOLS as usize,
        mb.command_split.num_types,
        mb.command_split.types.as_slice(),
        mb.command_split.lengths.as_slice(),
        mb.command_split.num_blocks,
    );
    let mut distance_enc = BlockEncoder::new(
        num_effective_distance_symbols,
        mb.distance_split.num_types,
        mb.distance_split.types.as_slice(),
        mb.distance_split.lengths.as_slice(),
        mb.distance_split.num_blocks,
    );
    let mut context_map_arena = EncodeContextMapArena::new();

    literal_enc.build_and_store_block_switch_entropy_codes(
        tree.as_mut_slice(),
        storage_ix,
        storage,
    );
    command_enc.build_and_store_block_switch_entropy_codes(
        tree.as_mut_slice(),
        storage_ix,
        storage,
    );
    distance_enc.build_and_store_block_switch_entropy_codes(
        tree.as_mut_slice(),
        storage_ix,
        storage,
    );

    brotli_write_bits(
        2,
        u64::from(params.dist.distance_postfix_bits),
        storage_ix,
        storage,
    );
    brotli_write_bits(
        4,
        u64::from(params.dist.num_direct_distance_codes >> params.dist.distance_postfix_bits),
        storage_ix,
        storage,
    );
    for _ in 0..mb.literal_split.num_types {
        brotli_write_bits(2, literal_context_mode as u64, storage_ix, storage);
    }

    if mb.literal_context_map_size == 0 {
        store_trivial_context_map(
            &mut context_map_arena,
            mb.literal_histograms_size,
            BROTLI_LITERAL_CONTEXT_BITS as usize,
            tree.as_mut_slice(),
            storage_ix,
            storage,
        );
    } else {
        encode_context_map(
            m,
            &mut context_map_arena,
            &mb.literal_context_map.as_slice()[..mb.literal_context_map_size],
            mb.literal_histograms_size,
            tree.as_mut_slice(),
            storage_ix,
            storage,
        );
        if m.is_oom() {
            return;
        }
    }

    if mb.distance_context_map_size == 0 {
        store_trivial_context_map(
            &mut context_map_arena,
            mb.distance_histograms_size,
            BROTLI_DISTANCE_CONTEXT_BITS as usize,
            tree.as_mut_slice(),
            storage_ix,
            storage,
        );
    } else {
        encode_context_map(
            m,
            &mut context_map_arena,
            &mb.distance_context_map.as_slice()[..mb.distance_context_map_size],
            mb.distance_histograms_size,
            tree.as_mut_slice(),
            storage_ix,
            storage,
        );
        if m.is_oom() {
            return;
        }
    }

    literal_enc.build_and_store_entropy_codes(
        m,
        &mb.literal_histograms.as_slice()[..mb.literal_histograms_size],
        BROTLI_NUM_LITERAL_SYMBOLS as usize,
        tree.as_mut_slice(),
        storage_ix,
        storage,
    );
    if m.is_oom() {
        return;
    }
    command_enc.build_and_store_entropy_codes(
        m,
        &mb.command_histograms.as_slice()[..mb.command_histograms_size],
        BROTLI_NUM_COMMAND_SYMBOLS as usize,
        tree.as_mut_slice(),
        storage_ix,
        storage,
    );
    if m.is_oom() {
        return;
    }
    distance_enc.build_and_store_entropy_codes(
        m,
        &mb.distance_histograms.as_slice()[..mb.distance_histograms_size],
        num_distance_symbols,
        tree.as_mut_slice(),
        storage_ix,
        storage,
    );
    if m.is_oom() {
        return;
    }
    m.free(&mut tree);

    for cmd in commands {
        let cmd_code = cmd.cmd_prefix as usize;
        command_enc.store_symbol(cmd_code, storage_ix, storage);
        store_command_extra(cmd, storage_ix, storage);
        if mb.literal_context_map_size == 0 {
            for _ in 0..cmd.insert_len {
                literal_enc.store_symbol(input[pos & mask] as usize, storage_ix, storage);
                pos += 1;
            }
        } else {
            let lit_ctx_map = &mb.literal_context_map.as_slice()[..mb.literal_context_map_size];
            for _ in 0..cmd.insert_len {
                let context = brotli_context(prev_byte, prev_byte2, literal_context_mode);
                let literal = input[pos & mask];
                literal_enc.store_symbol_with_context(
                    literal as usize,
                    context,
                    lit_ctx_map,
                    storage_ix,
                    storage,
                    BROTLI_LITERAL_CONTEXT_BITS as usize,
                );
                prev_byte2 = prev_byte;
                prev_byte = literal;
                pos += 1;
            }
        }
        let copy_len = cmd.copy_len() as usize;
        pos += copy_len;
        if copy_len != 0 {
            prev_byte2 = input[pos.wrapping_sub(2) & mask];
            prev_byte = input[pos.wrapping_sub(1) & mask];
            if cmd.cmd_prefix >= 128 {
                let dist_code = (cmd.dist_prefix & 0x3FF) as usize;
                let distnumextra = (cmd.dist_prefix >> 10) as usize;
                let distextra = u64::from(cmd.dist_extra);
                if mb.distance_context_map_size == 0 {
                    distance_enc.store_symbol(dist_code, storage_ix, storage);
                } else {
                    let context = cmd.distance_context() as usize;
                    distance_enc.store_symbol_with_context(
                        dist_code,
                        context,
                        &mb.distance_context_map.as_slice()[..mb.distance_context_map_size],
                        storage_ix,
                        storage,
                        BROTLI_DISTANCE_CONTEXT_BITS as usize,
                    );
                }
                brotli_write_bits(distnumextra, distextra, storage_ix, storage);
            }
        }
    }

    distance_enc.cleanup(m);
    command_enc.cleanup(m);
    literal_enc.cleanup(m);
    if is_last {
        jump_to_byte_boundary(storage_ix, storage);
    }
}

#[allow(clippy::too_many_arguments)]
fn build_histograms(
    input: &[u8],
    start_pos: usize,
    mask: usize,
    commands: &[Command],
    lit_histo: &mut HistogramLiteral,
    cmd_histo: &mut HistogramCommand,
    dist_histo: &mut HistogramDistance,
) {
    let mut pos = start_pos;
    for cmd in commands {
        cmd_histo.add(cmd.cmd_prefix as usize);
        for _ in 0..cmd.insert_len {
            lit_histo.add(input[pos & mask] as usize);
            pos += 1;
        }
        let copy_len = cmd.copy_len() as usize;
        pos += copy_len;
        if copy_len != 0 && cmd.cmd_prefix >= 128 {
            dist_histo.add((cmd.dist_prefix & 0x3FF) as usize);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn store_data_with_huffman_codes(
    input: &[u8],
    start_pos: usize,
    mask: usize,
    commands: &[Command],
    lit_depth: &[u8],
    lit_bits: &[u16],
    cmd_depth: &[u8],
    cmd_bits: &[u16],
    dist_depth: &[u8],
    dist_bits: &[u16],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let mut pos = start_pos;
    for cmd in commands {
        let cmd_code = cmd.cmd_prefix as usize;
        brotli_write_bits(
            cmd_depth[cmd_code] as usize,
            u64::from(cmd_bits[cmd_code]),
            storage_ix,
            storage,
        );
        store_command_extra(cmd, storage_ix, storage);
        for _ in 0..cmd.insert_len {
            let literal = input[pos & mask] as usize;
            brotli_write_bits(
                lit_depth[literal] as usize,
                u64::from(lit_bits[literal]),
                storage_ix,
                storage,
            );
            pos += 1;
        }
        let copy_len = cmd.copy_len() as usize;
        pos += copy_len;
        if copy_len != 0 && cmd.cmd_prefix >= 128 {
            let dist_code = (cmd.dist_prefix & 0x3FF) as usize;
            let distnumextra = (cmd.dist_prefix >> 10) as usize;
            let distextra = u64::from(cmd.dist_extra);
            brotli_write_bits(
                dist_depth[dist_code] as usize,
                u64::from(dist_bits[dist_code]),
                storage_ix,
                storage,
            );
            brotli_write_bits(distnumextra, distextra, storage_ix, storage);
        }
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct MetablockArena {
    lit_histo: HistogramLiteral,
    cmd_histo: HistogramCommand,
    dist_histo: HistogramDistance,
    lit_depth: [u8; BROTLI_NUM_LITERAL_SYMBOLS as usize],
    lit_bits: [u16; BROTLI_NUM_LITERAL_SYMBOLS as usize],
    cmd_depth: [u8; BROTLI_NUM_COMMAND_SYMBOLS as usize],
    cmd_bits: [u16; BROTLI_NUM_COMMAND_SYMBOLS as usize],
    dist_depth: [u8; MAX_SIMPLE_DISTANCE_ALPHABET_SIZE],
    dist_bits: [u16; MAX_SIMPLE_DISTANCE_ALPHABET_SIZE],
    tree: [HuffmanTree; MAX_HUFFMAN_TREE_SIZE],
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_store_meta_block_trivial(
    m: &mut EncMemoryManager,
    input: &[u8],
    start_pos: usize,
    length: usize,
    mask: usize,
    is_last: bool,
    params: &BrotliEncoderParams,
    commands: &[Command],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let Some(mut arena) = m.alloc_one::<MetablockArena>() else {
        return;
    };
    let num_distance_symbols = params.dist.alphabet_size_max as usize;

    store_compressed_meta_block_header(is_last, length, storage_ix, storage);

    arena.lit_histo.clear();
    arena.cmd_histo.clear();
    arena.dist_histo.clear();

    let a = &mut *arena;
    build_histograms(
        input,
        start_pos,
        mask,
        commands,
        &mut a.lit_histo,
        &mut a.cmd_histo,
        &mut a.dist_histo,
    );

    brotli_write_bits(13, 0, storage_ix, storage);

    build_and_store_huffman_tree(
        &a.lit_histo.data,
        BROTLI_NUM_LITERAL_SYMBOLS as usize,
        BROTLI_NUM_LITERAL_SYMBOLS as usize,
        &mut a.tree,
        &mut a.lit_depth,
        &mut a.lit_bits,
        storage_ix,
        storage,
    );
    build_and_store_huffman_tree(
        &a.cmd_histo.data,
        BROTLI_NUM_COMMAND_SYMBOLS as usize,
        BROTLI_NUM_COMMAND_SYMBOLS as usize,
        &mut a.tree,
        &mut a.cmd_depth,
        &mut a.cmd_bits,
        storage_ix,
        storage,
    );
    build_and_store_huffman_tree(
        &a.dist_histo.data,
        MAX_SIMPLE_DISTANCE_ALPHABET_SIZE,
        num_distance_symbols,
        &mut a.tree,
        &mut a.dist_depth,
        &mut a.dist_bits,
        storage_ix,
        storage,
    );
    store_data_with_huffman_codes(
        input,
        start_pos,
        mask,
        commands,
        &a.lit_depth,
        &a.lit_bits,
        &a.cmd_depth,
        &a.cmd_bits,
        &a.dist_depth,
        &a.dist_bits,
        storage_ix,
        storage,
    );
    drop(arena);
    if is_last {
        jump_to_byte_boundary(storage_ix, storage);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_store_meta_block_fast(
    m: &mut EncMemoryManager,
    input: &[u8],
    start_pos: usize,
    length: usize,
    mask: usize,
    is_last: bool,
    params: &BrotliEncoderParams,
    commands: &[Command],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let Some(mut arena) = m.alloc_one::<MetablockArena>() else {
        return;
    };
    let num_distance_symbols = params.dist.alphabet_size_max as usize;
    let distance_alphabet_bits = (log2_floor_non_zero(num_distance_symbols - 1) + 1) as usize;

    store_compressed_meta_block_header(is_last, length, storage_ix, storage);
    brotli_write_bits(13, 0, storage_ix, storage);

    let a = &mut *arena;
    if commands.len() <= 128 {
        let mut histogram = [0u32; BROTLI_NUM_LITERAL_SYMBOLS as usize];
        let mut pos = start_pos;
        let mut num_literals = 0usize;
        for cmd in commands {
            for _ in 0..cmd.insert_len {
                histogram[input[pos & mask] as usize] += 1;
                pos += 1;
            }
            num_literals += cmd.insert_len as usize;
            pos += cmd.copy_len() as usize;
        }
        brotli_build_and_store_huffman_tree_fast(
            &mut a.tree,
            &histogram,
            num_literals,
            8,
            &mut a.lit_depth,
            &mut a.lit_bits,
            storage_ix,
            storage,
        );
        store_static_command_huffman_tree(storage_ix, storage);
        store_static_distance_huffman_tree(storage_ix, storage);
        store_data_with_huffman_codes(
            input,
            start_pos,
            mask,
            commands,
            &a.lit_depth,
            &a.lit_bits,
            &K_STATIC_COMMAND_CODE_DEPTH,
            &K_STATIC_COMMAND_CODE_BITS,
            &K_STATIC_DISTANCE_CODE_DEPTH,
            &K_STATIC_DISTANCE_CODE_BITS,
            storage_ix,
            storage,
        );
    } else {
        a.lit_histo.clear();
        a.cmd_histo.clear();
        a.dist_histo.clear();
        build_histograms(
            input,
            start_pos,
            mask,
            commands,
            &mut a.lit_histo,
            &mut a.cmd_histo,
            &mut a.dist_histo,
        );
        brotli_build_and_store_huffman_tree_fast(
            &mut a.tree,
            &a.lit_histo.data,
            a.lit_histo.total_count,
            8,
            &mut a.lit_depth,
            &mut a.lit_bits,
            storage_ix,
            storage,
        );
        brotli_build_and_store_huffman_tree_fast(
            &mut a.tree,
            &a.cmd_histo.data,
            a.cmd_histo.total_count,
            10,
            &mut a.cmd_depth,
            &mut a.cmd_bits,
            storage_ix,
            storage,
        );
        brotli_build_and_store_huffman_tree_fast(
            &mut a.tree,
            &a.dist_histo.data,
            a.dist_histo.total_count,
            distance_alphabet_bits,
            &mut a.dist_depth,
            &mut a.dist_bits,
            storage_ix,
            storage,
        );
        store_data_with_huffman_codes(
            input,
            start_pos,
            mask,
            commands,
            &a.lit_depth,
            &a.lit_bits,
            &a.cmd_depth,
            &a.cmd_bits,
            &a.dist_depth,
            &a.dist_bits,
            storage_ix,
            storage,
        );
    }

    drop(arena);
    if is_last {
        jump_to_byte_boundary(storage_ix, storage);
    }
}

pub(crate) fn brotli_store_uncompressed_meta_block(
    is_final_block: bool,
    input: &[u8],
    position: usize,
    mask: usize,
    mut len: usize,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let mut masked_pos = position & mask;
    brotli_store_uncompressed_meta_block_header(len, storage_ix, storage);
    jump_to_byte_boundary(storage_ix, storage);

    if masked_pos + len > mask + 1 {
        let len1 = mask + 1 - masked_pos;
        let out_pos = *storage_ix >> 3;
        storage[out_pos..out_pos + len1].copy_from_slice(&input[masked_pos..masked_pos + len1]);
        *storage_ix += len1 << 3;
        len -= len1;
        masked_pos = 0;
    }
    let out_pos = *storage_ix >> 3;
    storage[out_pos..out_pos + len].copy_from_slice(&input[masked_pos..masked_pos + len]);
    *storage_ix += len << 3;

    brotli_write_bits_prepare_storage(*storage_ix, storage);

    if is_final_block {
        brotli_write_bits(1, 1, storage_ix, storage);
        brotli_write_bits(1, 1, storage_ix, storage);
        jump_to_byte_boundary(storage_ix, storage);
    }
}
