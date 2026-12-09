// Copyright 2015 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/compress_fragment.{h,c}.

#![forbid(unsafe_code)]

use super::super::constants::{
    BROTLI_NUM_COMMAND_SYMBOLS, BROTLI_NUM_LITERAL_SYMBOLS, BROTLI_WINDOW_GAP,
    brotli_max_backward_limit,
};
use super::bit_stream::{brotli_build_and_store_huffman_tree_fast, brotli_store_huffman_tree};
use super::entropy_encode::{
    HuffmanTree, brotli_convert_bit_depths_to_symbols, brotli_create_huffman_tree,
};
use super::fast_log::{fast_log2, log2_floor_non_zero};
use super::static_dict::{K_HASH_MUL_32, find_match_length_with_limit, load_u32_le, load_u64_le};
use super::write_bits::brotli_write_bits;

const MAX_DISTANCE: usize = brotli_max_backward_limit(18);
const MIN_RATIO: usize = 980;

const K_CMD_HISTO_SEED: [u32; 128] = [
    0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0,
];

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct BrotliOnePassArena {
    pub(crate) lit_depth: [u8; 256],
    pub(crate) lit_bits: [u16; 256],
    pub(crate) cmd_depth: [u8; 128],
    pub(crate) cmd_bits: [u16; 128],
    pub(crate) cmd_histo: [u32; 128],
    pub(crate) cmd_code: [u8; 512],
    pub(crate) cmd_code_numbits: usize,
    pub(crate) tree: [HuffmanTree; 2 * (BROTLI_NUM_LITERAL_SYMBOLS as usize) + 1],
    pub(crate) histogram: [u32; 256],
    pub(crate) tmp_depth: [u8; BROTLI_NUM_COMMAND_SYMBOLS as usize],
    pub(crate) tmp_bits: [u16; 64],
}

#[inline]
fn hash(input: &[u8], pos: usize, shift: usize) -> u32 {
    let h = (load_u64_le(&input[pos..]) << 24).wrapping_mul(u64::from(K_HASH_MUL_32));
    (h >> shift) as u32
}

#[inline]
fn hash_bytes_at_offset(v: u64, offset: usize, shift: usize) -> u32 {
    debug_assert!(offset <= 3);
    let h = ((v >> (8 * offset)) << 24).wrapping_mul(u64::from(K_HASH_MUL_32));
    (h >> shift) as u32
}

#[inline]
fn is_match(input: &[u8], p1: usize, p2: usize) -> bool {
    load_u32_le(&input[p1..]) == load_u32_le(&input[p2..]) && input[p1 + 4] == input[p2 + 4]
}

fn build_and_store_literal_prefix_code(
    s: &mut BrotliOnePassArena,
    input: &[u8],
    storage_ix: &mut usize,
    storage: &mut [u8],
) -> usize {
    let input_size = input.len();
    let histogram = &mut s.histogram;
    histogram.fill(0);
    let mut histogram_total: usize;

    if input_size < (1 << 15) {
        for &b in input {
            histogram[b as usize] += 1;
        }
        histogram_total = input_size;
        for h in histogram.iter_mut() {
            let adjust = 2 * (*h).min(11);
            *h += adjust;
            histogram_total += adjust as usize;
        }
    } else {
        const K_SAMPLE_RATE: usize = 29;
        let mut i = 0usize;
        while i < input_size {
            histogram[input[i] as usize] += 1;
            i += K_SAMPLE_RATE;
        }
        histogram_total = input_size.div_ceil(K_SAMPLE_RATE);
        for h in histogram.iter_mut() {
            let adjust = 1 + 2 * (*h).min(11);
            *h += adjust;
            histogram_total += adjust as usize;
        }
    }

    brotli_build_and_store_huffman_tree_fast(
        &mut s.tree,
        &s.histogram,
        histogram_total,
        8,
        &mut s.lit_depth,
        &mut s.lit_bits,
        storage_ix,
        storage,
    );

    let mut literal_ratio = 0usize;
    for i in 0..256 {
        if s.histogram[i] != 0 {
            literal_ratio += (s.histogram[i] as usize) * (s.lit_depth[i] as usize);
        }
    }
    (literal_ratio * 125) / histogram_total
}

#[allow(clippy::too_many_arguments)]
fn build_and_store_command_prefix_code_parts(
    histogram: &[u32; 128],
    depth: &mut [u8; 128],
    bits: &mut [u16; 128],
    tmp_depth: &mut [u8; BROTLI_NUM_COMMAND_SYMBOLS as usize],
    tmp_bits: &mut [u16; 64],
    tree: &mut [HuffmanTree],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    tmp_depth.fill(0);

    brotli_create_huffman_tree(&histogram[..64], 64, 15, tree, &mut depth[..64]);
    brotli_create_huffman_tree(&histogram[64..128], 64, 14, tree, &mut depth[64..128]);

    tmp_depth[0..24].copy_from_slice(&depth[0..24]);
    tmp_depth[24..32].copy_from_slice(&depth[40..48]);
    tmp_depth[32..40].copy_from_slice(&depth[24..32]);
    tmp_depth[40..48].copy_from_slice(&depth[48..56]);
    tmp_depth[48..56].copy_from_slice(&depth[32..40]);
    tmp_depth[56..64].copy_from_slice(&depth[56..64]);
    brotli_convert_bit_depths_to_symbols(&tmp_depth[..64], 64, tmp_bits);
    bits[0..24].copy_from_slice(&tmp_bits[0..24]);
    bits[24..32].copy_from_slice(&tmp_bits[32..40]);
    bits[32..40].copy_from_slice(&tmp_bits[48..56]);
    bits[40..48].copy_from_slice(&tmp_bits[24..32]);
    bits[48..56].copy_from_slice(&tmp_bits[40..48]);
    bits[56..64].copy_from_slice(&tmp_bits[56..64]);
    brotli_convert_bit_depths_to_symbols(&depth[64..128], 64, &mut bits[64..128]);

    tmp_depth[..64].fill(0);
    tmp_depth[0..8].copy_from_slice(&depth[0..8]);
    tmp_depth[64..72].copy_from_slice(&depth[8..16]);
    tmp_depth[128..136].copy_from_slice(&depth[16..24]);
    tmp_depth[192..200].copy_from_slice(&depth[24..32]);
    tmp_depth[384..392].copy_from_slice(&depth[32..40]);
    for i in 0..8 {
        tmp_depth[128 + 8 * i] = depth[40 + i];
        tmp_depth[256 + 8 * i] = depth[48 + i];
        tmp_depth[448 + 8 * i] = depth[56 + i];
    }
    brotli_store_huffman_tree(
        tmp_depth,
        BROTLI_NUM_COMMAND_SYMBOLS as usize,
        tree,
        storage_ix,
        storage,
    );
    brotli_store_huffman_tree(&depth[64..128], 64, tree, storage_ix, storage);
}

#[inline]
fn emit_insert_len(
    insertlen: usize,
    depth: &[u8; 128],
    bits: &[u16; 128],
    histo: &mut [u32; 128],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    if insertlen < 6 {
        let code = insertlen + 40;
        brotli_write_bits(
            depth[code] as usize,
            u64::from(bits[code]),
            storage_ix,
            storage,
        );
        histo[code] += 1;
    } else if insertlen < 130 {
        let tail = insertlen - 2;
        let nbits = (log2_floor_non_zero(tail) - 1) as usize;
        let prefix = tail >> nbits;
        let inscode = (nbits << 1) + prefix + 42;
        brotli_write_bits(
            depth[inscode] as usize,
            u64::from(bits[inscode]),
            storage_ix,
            storage,
        );
        brotli_write_bits(
            nbits,
            (tail - (prefix << nbits)) as u64,
            storage_ix,
            storage,
        );
        histo[inscode] += 1;
    } else if insertlen < 2114 {
        let tail = insertlen - 66;
        let nbits = log2_floor_non_zero(tail) as usize;
        let code = nbits + 50;
        brotli_write_bits(
            depth[code] as usize,
            u64::from(bits[code]),
            storage_ix,
            storage,
        );
        brotli_write_bits(
            nbits,
            (tail - (1usize << nbits)) as u64,
            storage_ix,
            storage,
        );
        histo[code] += 1;
    } else {
        brotli_write_bits(depth[61] as usize, u64::from(bits[61]), storage_ix, storage);
        brotli_write_bits(12, (insertlen - 2114) as u64, storage_ix, storage);
        histo[61] += 1;
    }
}

#[inline]
fn emit_long_insert_len(
    insertlen: usize,
    depth: &[u8; 128],
    bits: &[u16; 128],
    histo: &mut [u32; 128],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    if insertlen < 22594 {
        brotli_write_bits(depth[62] as usize, u64::from(bits[62]), storage_ix, storage);
        brotli_write_bits(14, (insertlen - 6210) as u64, storage_ix, storage);
        histo[62] += 1;
    } else {
        brotli_write_bits(depth[63] as usize, u64::from(bits[63]), storage_ix, storage);
        brotli_write_bits(24, (insertlen - 22594) as u64, storage_ix, storage);
        histo[63] += 1;
    }
}

#[inline]
fn emit_copy_len(
    copylen: usize,
    depth: &[u8; 128],
    bits: &[u16; 128],
    histo: &mut [u32; 128],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    if copylen < 10 {
        let code = copylen + 14;
        brotli_write_bits(
            depth[code] as usize,
            u64::from(bits[code]),
            storage_ix,
            storage,
        );
        histo[code] += 1;
    } else if copylen < 134 {
        let tail = copylen - 6;
        let nbits = (log2_floor_non_zero(tail) - 1) as usize;
        let prefix = tail >> nbits;
        let code = (nbits << 1) + prefix + 20;
        brotli_write_bits(
            depth[code] as usize,
            u64::from(bits[code]),
            storage_ix,
            storage,
        );
        brotli_write_bits(
            nbits,
            (tail - (prefix << nbits)) as u64,
            storage_ix,
            storage,
        );
        histo[code] += 1;
    } else if copylen < 2118 {
        let tail = copylen - 70;
        let nbits = log2_floor_non_zero(tail) as usize;
        let code = nbits + 28;
        brotli_write_bits(
            depth[code] as usize,
            u64::from(bits[code]),
            storage_ix,
            storage,
        );
        brotli_write_bits(
            nbits,
            (tail - (1usize << nbits)) as u64,
            storage_ix,
            storage,
        );
        histo[code] += 1;
    } else {
        brotli_write_bits(depth[39] as usize, u64::from(bits[39]), storage_ix, storage);
        brotli_write_bits(24, (copylen - 2118) as u64, storage_ix, storage);
        histo[39] += 1;
    }
}

#[inline]
fn emit_copy_len_last_distance(
    copylen: usize,
    depth: &[u8; 128],
    bits: &[u16; 128],
    histo: &mut [u32; 128],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    if copylen < 12 {
        let code = copylen - 4;
        brotli_write_bits(
            depth[code] as usize,
            u64::from(bits[code]),
            storage_ix,
            storage,
        );
        histo[code] += 1;
    } else if copylen < 72 {
        let tail = copylen - 8;
        let nbits = (log2_floor_non_zero(tail) - 1) as usize;
        let prefix = tail >> nbits;
        let code = (nbits << 1) + prefix + 4;
        brotli_write_bits(
            depth[code] as usize,
            u64::from(bits[code]),
            storage_ix,
            storage,
        );
        brotli_write_bits(
            nbits,
            (tail - (prefix << nbits)) as u64,
            storage_ix,
            storage,
        );
        histo[code] += 1;
    } else if copylen < 136 {
        let tail = copylen - 8;
        let code = (tail >> 5) + 30;
        brotli_write_bits(
            depth[code] as usize,
            u64::from(bits[code]),
            storage_ix,
            storage,
        );
        brotli_write_bits(5, (tail & 31) as u64, storage_ix, storage);
        brotli_write_bits(depth[64] as usize, u64::from(bits[64]), storage_ix, storage);
        histo[code] += 1;
        histo[64] += 1;
    } else if copylen < 2120 {
        let tail = copylen - 72;
        let nbits = log2_floor_non_zero(tail) as usize;
        let code = nbits + 28;
        brotli_write_bits(
            depth[code] as usize,
            u64::from(bits[code]),
            storage_ix,
            storage,
        );
        brotli_write_bits(
            nbits,
            (tail - (1usize << nbits)) as u64,
            storage_ix,
            storage,
        );
        brotli_write_bits(depth[64] as usize, u64::from(bits[64]), storage_ix, storage);
        histo[code] += 1;
        histo[64] += 1;
    } else {
        brotli_write_bits(depth[39] as usize, u64::from(bits[39]), storage_ix, storage);
        brotli_write_bits(24, (copylen - 2120) as u64, storage_ix, storage);
        brotli_write_bits(depth[64] as usize, u64::from(bits[64]), storage_ix, storage);
        histo[39] += 1;
        histo[64] += 1;
    }
}

#[inline]
fn emit_distance(
    distance: usize,
    depth: &[u8; 128],
    bits: &[u16; 128],
    histo: &mut [u32; 128],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let d = distance + 3;
    let nbits = (log2_floor_non_zero(d) - 1) as usize;
    let prefix = (d >> nbits) & 1;
    let offset = (2 + prefix) << nbits;
    let distcode = 2 * (nbits - 1) + prefix + 80;
    brotli_write_bits(
        depth[distcode] as usize,
        u64::from(bits[distcode]),
        storage_ix,
        storage,
    );
    brotli_write_bits(nbits, (d - offset) as u64, storage_ix, storage);
    histo[distcode] += 1;
}

#[inline]
fn emit_literals(
    input: &[u8],
    depth: &[u8; 256],
    bits: &[u16; 256],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    for &lit in input {
        brotli_write_bits(
            depth[lit as usize] as usize,
            u64::from(bits[lit as usize]),
            storage_ix,
            storage,
        );
    }
}

fn brotli_store_meta_block_header(
    len: usize,
    is_uncompressed: bool,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let nibbles = if len <= (1 << 16) {
        4
    } else if len <= (1 << 20) {
        5
    } else {
        6
    };
    brotli_write_bits(1, 0, storage_ix, storage);
    brotli_write_bits(2, (nibbles - 4) as u64, storage_ix, storage);
    brotli_write_bits(nibbles * 4, (len - 1) as u64, storage_ix, storage);
    brotli_write_bits(1, u64::from(is_uncompressed), storage_ix, storage);
}

fn update_bits(mut n_bits: usize, mut bits: u32, mut pos: usize, array: &mut [u8]) {
    while n_bits > 0 {
        let byte_pos = pos >> 3;
        let n_unchanged_bits = pos & 7;
        let n_changed_bits = n_bits.min(8 - n_unchanged_bits);
        let total_bits = n_unchanged_bits + n_changed_bits;
        let mask = (!((1u32 << total_bits) - 1)) | ((1u32 << n_unchanged_bits) - 1);
        let unchanged_bits = u32::from(array[byte_pos]) & mask;
        let changed_bits = bits & ((1u32 << n_changed_bits) - 1);
        array[byte_pos] = ((changed_bits << n_unchanged_bits) | unchanged_bits) as u8;
        n_bits -= n_changed_bits;
        bits >>= n_changed_bits;
        pos += n_changed_bits;
    }
}

fn rewind_bit_position(new_storage_ix: usize, storage_ix: &mut usize, storage: &mut [u8]) {
    let bitpos = new_storage_ix & 7;
    let mask = (1u8 << bitpos) - 1;
    storage[new_storage_ix >> 3] &= mask;
    *storage_ix = new_storage_ix;
}

fn should_merge_block(s: &mut BrotliOnePassArena, data: &[u8]) -> bool {
    const K_SAMPLE_RATE: usize = 43;
    let len = data.len();
    s.histogram.fill(0);
    let mut i = 0usize;
    while i < len {
        s.histogram[data[i] as usize] += 1;
        i += K_SAMPLE_RATE;
    }
    let total = len.div_ceil(K_SAMPLE_RATE);
    let mut r = (fast_log2(total) + 0.5) * (total as f64) + 200.0;
    for i in 0..256 {
        r -= f64::from(s.histogram[i])
            * (f64::from(s.lit_depth[i]) + fast_log2(s.histogram[i] as usize));
    }
    r >= 0.0
}

#[inline]
fn should_use_uncompressed_mode(
    metablock_start: usize,
    next_emit: usize,
    insertlen: usize,
    literal_ratio: usize,
) -> bool {
    let compressed = next_emit - metablock_start;
    if compressed * 50 > insertlen {
        false
    } else {
        literal_ratio > MIN_RATIO
    }
}

fn emit_uncompressed_meta_block(
    slice: &[u8],
    storage_ix_start: usize,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let len = slice.len();
    rewind_bit_position(storage_ix_start, storage_ix, storage);
    brotli_store_meta_block_header(len, true, storage_ix, storage);
    *storage_ix = (*storage_ix + 7) & !7;
    let out_pos = *storage_ix >> 3;
    storage[out_pos..out_pos + len].copy_from_slice(slice);
    *storage_ix += len << 3;
    storage[*storage_ix >> 3] = 0;
}

#[allow(clippy::too_many_arguments)]
fn brotli_compress_fragment_fast_impl(
    s: &mut BrotliOnePassArena,
    all_input: &[u8],
    is_last: bool,
    table: &mut [i32],
    table_bits: usize,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    const K_FIRST_BLOCK_SIZE: usize = 3 << 15;
    const K_MERGE_BLOCK_SIZE: usize = 1 << 16;
    const K_INPUT_MARGIN_BYTES: usize = BROTLI_WINDOW_GAP;
    const K_MIN_MATCH_LEN: usize = 5;

    let mut input_pos = 0usize;
    let mut input_size = all_input.len();
    let mut next_emit = 0usize;
    let mut metablock_start = 0usize;
    let mut block_size = input_size.min(K_FIRST_BLOCK_SIZE);
    let mut total_block_size = block_size;
    let mut mlen_storage_ix = *storage_ix + 3;
    let shift = 64 - table_bits;

    brotli_store_meta_block_header(block_size, false, storage_ix, storage);
    brotli_write_bits(13, 0, storage_ix, storage);

    let mut literal_ratio =
        build_and_store_literal_prefix_code(s, &all_input[..block_size], storage_ix, storage);

    {
        let mut i = 0usize;
        while i + 7 < s.cmd_code_numbits {
            brotli_write_bits(8, u64::from(s.cmd_code[i >> 3]), storage_ix, storage);
            i += 8;
        }
        brotli_write_bits(
            s.cmd_code_numbits & 7,
            u64::from(s.cmd_code[s.cmd_code_numbits >> 3]),
            storage_ix,
            storage,
        );
    }

    'emit_commands: loop {
        s.cmd_histo.copy_from_slice(&K_CMD_HISTO_SEED);

        let mut ip = input_pos;
        let mut last_distance: isize = -1;
        let ip_end = input_pos + block_size;
        let mut goto_next_block = false;

        if block_size >= K_INPUT_MARGIN_BYTES {
            let len_limit = (block_size - K_MIN_MATCH_LEN).min(input_size - K_INPUT_MARGIN_BYTES);
            let ip_limit = input_pos + len_limit;

            ip += 1;
            let mut next_hash = hash(all_input, ip, shift);

            'main_loop: loop {
                let mut skip = 32u32;
                let mut next_ip = ip;
                let mut candidate: usize;

                'trawl: loop {
                    loop {
                        let hash_val = next_hash;
                        let bytes_between_hash_lookups = (skip >> 5) as usize;
                        skip += 1;
                        ip = next_ip;
                        next_ip = ip + bytes_between_hash_lookups;
                        if next_ip > ip_limit {
                            break 'main_loop;
                        }
                        next_hash = hash(all_input, next_ip, shift);
                        if last_distance > 0 {
                            candidate = ip - (last_distance as usize);
                            if is_match(all_input, ip, candidate) {
                                table[hash_val as usize] = ip as i32;
                                break;
                            }
                        }
                        candidate = table[hash_val as usize] as usize;
                        table[hash_val as usize] = ip as i32;
                        if is_match(all_input, ip, candidate) {
                            break;
                        }
                    }

                    if ip - candidate > MAX_DISTANCE {
                        continue 'trawl;
                    }
                    break 'trawl;
                }

                // Step 2: Emit found match together with preceding literals.
                {
                    let base = ip;
                    let matched = 5 + find_match_length_with_limit(
                        &all_input[candidate + 5..],
                        &all_input[ip + 5..],
                        (ip_end - ip) - 5,
                    );
                    let distance = (base - candidate) as isize;
                    let insert = base - next_emit;
                    ip += matched;

                    if insert < 6210 {
                        emit_insert_len(
                            insert,
                            &s.cmd_depth,
                            &s.cmd_bits,
                            &mut s.cmd_histo,
                            storage_ix,
                            storage,
                        );
                    } else if should_use_uncompressed_mode(
                        metablock_start,
                        next_emit,
                        insert,
                        literal_ratio,
                    ) {
                        emit_uncompressed_meta_block(
                            &all_input[metablock_start..base],
                            mlen_storage_ix - 3,
                            storage_ix,
                            storage,
                        );
                        input_size -= base - input_pos;
                        input_pos = base;
                        next_emit = input_pos;
                        goto_next_block = true;
                        break 'main_loop;
                    } else {
                        emit_long_insert_len(
                            insert,
                            &s.cmd_depth,
                            &s.cmd_bits,
                            &mut s.cmd_histo,
                            storage_ix,
                            storage,
                        );
                    }
                    emit_literals(
                        &all_input[next_emit..next_emit + insert],
                        &s.lit_depth,
                        &s.lit_bits,
                        storage_ix,
                        storage,
                    );
                    if distance == last_distance {
                        brotli_write_bits(
                            s.cmd_depth[64] as usize,
                            u64::from(s.cmd_bits[64]),
                            storage_ix,
                            storage,
                        );
                        s.cmd_histo[64] += 1;
                    } else {
                        emit_distance(
                            distance as usize,
                            &s.cmd_depth,
                            &s.cmd_bits,
                            &mut s.cmd_histo,
                            storage_ix,
                            storage,
                        );
                        last_distance = distance;
                    }
                    emit_copy_len_last_distance(
                        matched,
                        &s.cmd_depth,
                        &s.cmd_bits,
                        &mut s.cmd_histo,
                        storage_ix,
                        storage,
                    );

                    next_emit = ip;
                    if ip >= ip_limit {
                        break 'main_loop;
                    }
                    let input_bytes = load_u64_le(&all_input[ip - 3..]);
                    let mut prev_hash = hash_bytes_at_offset(input_bytes, 0, shift);
                    let cur_hash = hash_bytes_at_offset(input_bytes, 3, shift);
                    table[prev_hash as usize] = (ip - 3) as i32;
                    prev_hash = hash_bytes_at_offset(input_bytes, 1, shift);
                    table[prev_hash as usize] = (ip - 2) as i32;
                    prev_hash = hash_bytes_at_offset(input_bytes, 2, shift);
                    table[prev_hash as usize] = (ip - 1) as i32;

                    candidate = table[cur_hash as usize] as usize;
                    table[cur_hash as usize] = ip as i32;
                }

                while is_match(all_input, ip, candidate) {
                    let base = ip;
                    let matched = 5 + find_match_length_with_limit(
                        &all_input[candidate + 5..],
                        &all_input[ip + 5..],
                        (ip_end - ip) - 5,
                    );
                    if ip - candidate > MAX_DISTANCE {
                        break;
                    }
                    ip += matched;
                    last_distance = (base - candidate) as isize;
                    emit_copy_len(
                        matched,
                        &s.cmd_depth,
                        &s.cmd_bits,
                        &mut s.cmd_histo,
                        storage_ix,
                        storage,
                    );
                    emit_distance(
                        last_distance as usize,
                        &s.cmd_depth,
                        &s.cmd_bits,
                        &mut s.cmd_histo,
                        storage_ix,
                        storage,
                    );

                    next_emit = ip;
                    if ip >= ip_limit {
                        break 'main_loop;
                    }
                    let input_bytes = load_u64_le(&all_input[ip - 3..]);
                    let mut prev_hash = hash_bytes_at_offset(input_bytes, 0, shift);
                    let cur_hash = hash_bytes_at_offset(input_bytes, 3, shift);
                    table[prev_hash as usize] = (ip - 3) as i32;
                    prev_hash = hash_bytes_at_offset(input_bytes, 1, shift);
                    table[prev_hash as usize] = (ip - 2) as i32;
                    prev_hash = hash_bytes_at_offset(input_bytes, 2, shift);
                    table[prev_hash as usize] = (ip - 1) as i32;

                    candidate = table[cur_hash as usize] as usize;
                    table[cur_hash as usize] = ip as i32;
                }

                ip += 1;
                next_hash = hash(all_input, ip, shift);
            }
        }

        if !goto_next_block {
            // emit_remainder:
            input_pos += block_size;
            input_size -= block_size;
            block_size = input_size.min(K_MERGE_BLOCK_SIZE);

            if input_size > 0
                && total_block_size + block_size <= (1 << 20)
                && should_merge_block(s, &all_input[input_pos..input_pos + block_size])
            {
                total_block_size += block_size;
                update_bits(20, (total_block_size - 1) as u32, mlen_storage_ix, storage);
                continue 'emit_commands;
            }

            if next_emit < ip_end {
                let insert = ip_end - next_emit;
                if insert < 6210 {
                    emit_insert_len(
                        insert,
                        &s.cmd_depth,
                        &s.cmd_bits,
                        &mut s.cmd_histo,
                        storage_ix,
                        storage,
                    );
                    emit_literals(
                        &all_input[next_emit..next_emit + insert],
                        &s.lit_depth,
                        &s.lit_bits,
                        storage_ix,
                        storage,
                    );
                } else if should_use_uncompressed_mode(
                    metablock_start,
                    next_emit,
                    insert,
                    literal_ratio,
                ) {
                    emit_uncompressed_meta_block(
                        &all_input[metablock_start..ip_end],
                        mlen_storage_ix - 3,
                        storage_ix,
                        storage,
                    );
                } else {
                    emit_long_insert_len(
                        insert,
                        &s.cmd_depth,
                        &s.cmd_bits,
                        &mut s.cmd_histo,
                        storage_ix,
                        storage,
                    );
                    emit_literals(
                        &all_input[next_emit..next_emit + insert],
                        &s.lit_depth,
                        &s.lit_bits,
                        storage_ix,
                        storage,
                    );
                }
            }
            next_emit = ip_end;
        }

        // next_block:
        if input_size > 0 {
            metablock_start = input_pos;
            block_size = input_size.min(K_FIRST_BLOCK_SIZE);
            total_block_size = block_size;
            mlen_storage_ix = *storage_ix + 3;
            brotli_store_meta_block_header(block_size, false, storage_ix, storage);
            brotli_write_bits(13, 0, storage_ix, storage);
            literal_ratio = build_and_store_literal_prefix_code(
                s,
                &all_input[input_pos..input_pos + block_size],
                storage_ix,
                storage,
            );
            build_and_store_command_prefix_code_parts(
                &s.cmd_histo,
                &mut s.cmd_depth,
                &mut s.cmd_bits,
                &mut s.tmp_depth,
                &mut s.tmp_bits,
                &mut s.tree,
                storage_ix,
                storage,
            );
            continue 'emit_commands;
        }

        break 'emit_commands;
    }

    if !is_last {
        s.cmd_code[0] = 0;
        s.cmd_code_numbits = 0;
        build_and_store_command_prefix_code_parts(
            &s.cmd_histo,
            &mut s.cmd_depth,
            &mut s.cmd_bits,
            &mut s.tmp_depth,
            &mut s.tmp_bits,
            &mut s.tree,
            &mut s.cmd_code_numbits,
            &mut s.cmd_code,
        );
    }
}

pub(crate) fn brotli_compress_fragment_fast(
    s: &mut BrotliOnePassArena,
    input: &[u8],
    is_last: bool,
    table: &mut [i32],
    table_size: usize,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let initial_storage_ix = *storage_ix;
    let table_bits = log2_floor_non_zero(table_size) as usize;
    let input_size = input.len();

    if input_size == 0 {
        debug_assert!(is_last);
        brotli_write_bits(1, 1, storage_ix, storage);
        brotli_write_bits(1, 1, storage_ix, storage);
        *storage_ix = (*storage_ix + 7) & !7;
        return;
    }

    debug_assert!(matches!(table_bits, 9 | 11 | 13 | 15));
    brotli_compress_fragment_fast_impl(s, input, is_last, table, table_bits, storage_ix, storage);

    if *storage_ix - initial_storage_ix > 31 + (input_size << 3) {
        emit_uncompressed_meta_block(input, initial_storage_ix, storage_ix, storage);
    }

    if is_last {
        brotli_write_bits(1, 1, storage_ix, storage);
        brotli_write_bits(1, 1, storage_ix, storage);
        *storage_ix = (*storage_ix + 7) & !7;
    }
}
