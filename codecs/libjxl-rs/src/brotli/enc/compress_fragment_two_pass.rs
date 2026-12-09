// Copyright 2015 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/compress_fragment_two_pass.{h,c}.

#![forbid(unsafe_code)]

use super::super::constants::{
    BROTLI_NUM_COMMAND_SYMBOLS, BROTLI_NUM_LITERAL_SYMBOLS, BROTLI_WINDOW_GAP,
    brotli_max_backward_limit,
};
use super::bit_cost::brotli_bits_entropy;
use super::bit_stream::{brotli_build_and_store_huffman_tree_fast, brotli_store_huffman_tree};
use super::entropy_encode::{
    HuffmanTree, brotli_convert_bit_depths_to_symbols, brotli_create_huffman_tree,
};
use super::fast_log::log2_floor_non_zero;
use super::static_dict::{K_HASH_MUL_32, find_match_length_with_limit, load_u32_le, load_u64_le};
use super::write_bits::brotli_write_bits;

pub(crate) const K_COMPRESS_FRAGMENT_TWO_PASS_BLOCK_SIZE: usize = 1 << 17;

const MAX_DISTANCE: usize = brotli_max_backward_limit(18);
const MIN_RATIO: f64 = 0.98;
const SAMPLE_RATE: usize = 43;

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct BrotliTwoPassArena {
    pub(crate) lit_histo: [u32; 256],
    pub(crate) lit_depth: [u8; 256],
    pub(crate) lit_bits: [u16; 256],
    pub(crate) cmd_histo: [u32; 128],
    pub(crate) cmd_depth: [u8; 128],
    pub(crate) cmd_bits: [u16; 128],
    pub(crate) tmp_tree: [HuffmanTree; 2 * (BROTLI_NUM_LITERAL_SYMBOLS as usize) + 1],
    pub(crate) tmp_depth: [u8; BROTLI_NUM_COMMAND_SYMBOLS as usize],
    pub(crate) tmp_bits: [u16; 64],
}

#[inline]
fn hash(input: &[u8], pos: usize, shift: usize, length: usize) -> u32 {
    let h =
        (load_u64_le(&input[pos..]) << ((8 - length) * 8)).wrapping_mul(u64::from(K_HASH_MUL_32));
    (h >> shift) as u32
}

#[inline]
fn hash_bytes_at_offset(v: u64, offset: usize, shift: usize, length: usize) -> u32 {
    debug_assert!(offset <= 8 - length);
    let h = ((v >> (8 * offset)) << ((8 - length) * 8)).wrapping_mul(u64::from(K_HASH_MUL_32));
    (h >> shift) as u32
}

#[inline]
fn is_match(input: &[u8], p1: usize, p2: usize, length: usize) -> bool {
    if load_u32_le(&input[p1..]) == load_u32_le(&input[p2..]) {
        if length == 4 {
            return true;
        }
        return input[p1 + 4] == input[p2 + 4] && input[p1 + 5] == input[p2 + 5];
    }
    false
}

fn build_and_store_command_prefix_code(
    s: &mut BrotliTwoPassArena,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    s.tmp_depth.fill(0);
    brotli_create_huffman_tree(
        &s.cmd_histo[..64],
        64,
        15,
        &mut s.tmp_tree,
        &mut s.cmd_depth[..64],
    );
    brotli_create_huffman_tree(
        &s.cmd_histo[64..128],
        64,
        14,
        &mut s.tmp_tree,
        &mut s.cmd_depth[64..128],
    );

    s.tmp_depth[0..24].copy_from_slice(&s.cmd_depth[24..48]);
    s.tmp_depth[24..32].copy_from_slice(&s.cmd_depth[0..8]);
    s.tmp_depth[32..40].copy_from_slice(&s.cmd_depth[48..56]);
    s.tmp_depth[40..48].copy_from_slice(&s.cmd_depth[8..16]);
    s.tmp_depth[48..56].copy_from_slice(&s.cmd_depth[56..64]);
    s.tmp_depth[56..64].copy_from_slice(&s.cmd_depth[16..24]);
    brotli_convert_bit_depths_to_symbols(&s.tmp_depth[..64], 64, &mut s.tmp_bits);
    s.cmd_bits[0..8].copy_from_slice(&s.tmp_bits[24..32]);
    s.cmd_bits[8..16].copy_from_slice(&s.tmp_bits[40..48]);
    s.cmd_bits[16..24].copy_from_slice(&s.tmp_bits[56..64]);
    s.cmd_bits[24..48].copy_from_slice(&s.tmp_bits[0..24]);
    s.cmd_bits[48..56].copy_from_slice(&s.tmp_bits[32..40]);
    s.cmd_bits[56..64].copy_from_slice(&s.tmp_bits[48..56]);
    brotli_convert_bit_depths_to_symbols(&s.cmd_depth[64..128], 64, &mut s.cmd_bits[64..128]);

    s.tmp_depth[..64].fill(0);
    s.tmp_depth[0..8].copy_from_slice(&s.cmd_depth[24..32]);
    s.tmp_depth[64..72].copy_from_slice(&s.cmd_depth[32..40]);
    s.tmp_depth[128..136].copy_from_slice(&s.cmd_depth[40..48]);
    s.tmp_depth[192..200].copy_from_slice(&s.cmd_depth[48..56]);
    s.tmp_depth[384..392].copy_from_slice(&s.cmd_depth[56..64]);
    for i in 0..8 {
        s.tmp_depth[128 + 8 * i] = s.cmd_depth[i];
        s.tmp_depth[256 + 8 * i] = s.cmd_depth[8 + i];
        s.tmp_depth[448 + 8 * i] = s.cmd_depth[16 + i];
    }
    brotli_store_huffman_tree(
        &s.tmp_depth,
        BROTLI_NUM_COMMAND_SYMBOLS as usize,
        &mut s.tmp_tree,
        storage_ix,
        storage,
    );
    brotli_store_huffman_tree(
        &s.cmd_depth[64..128],
        64,
        &mut s.tmp_tree,
        storage_ix,
        storage,
    );
}

#[inline]
fn emit_insert_len(insertlen: u32, commands: &mut [u32], cmd_pos: &mut usize) {
    let val = if insertlen < 6 {
        insertlen
    } else if insertlen < 130 {
        let tail = insertlen - 2;
        let nbits = log2_floor_non_zero(tail as usize) - 1;
        let prefix = tail >> nbits;
        let inscode = (nbits << 1) + prefix + 2;
        let extra = tail - (prefix << nbits);
        inscode | (extra << 8)
    } else if insertlen < 2114 {
        let tail = insertlen - 66;
        let nbits = log2_floor_non_zero(tail as usize);
        let code = nbits + 10;
        let extra = tail - (1u32 << nbits);
        code | (extra << 8)
    } else if insertlen < 6210 {
        let extra = insertlen - 2114;
        21 | (extra << 8)
    } else if insertlen < 22594 {
        let extra = insertlen - 6210;
        22 | (extra << 8)
    } else {
        let extra = insertlen - 22594;
        23 | (extra << 8)
    };
    commands[*cmd_pos] = val;
    *cmd_pos += 1;
}

#[inline]
fn emit_copy_len(copylen: usize, commands: &mut [u32], cmd_pos: &mut usize) {
    let val = if copylen < 10 {
        (copylen + 38) as u32
    } else if copylen < 134 {
        let tail = copylen - 6;
        let nbits = (log2_floor_non_zero(tail) - 1) as usize;
        let prefix = tail >> nbits;
        let code = (nbits << 1) + prefix + 44;
        let extra = tail - (prefix << nbits);
        (code | (extra << 8)) as u32
    } else if copylen < 2118 {
        let tail = copylen - 70;
        let nbits = log2_floor_non_zero(tail) as usize;
        let code = nbits + 52;
        let extra = tail - (1usize << nbits);
        (code | (extra << 8)) as u32
    } else {
        let extra = copylen - 2118;
        (63 | (extra << 8)) as u32
    };
    commands[*cmd_pos] = val;
    *cmd_pos += 1;
}

#[inline]
fn emit_copy_len_last_distance(copylen: usize, commands: &mut [u32], cmd_pos: &mut usize) {
    if copylen < 12 {
        commands[*cmd_pos] = (copylen + 20) as u32;
        *cmd_pos += 1;
    } else if copylen < 72 {
        let tail = copylen - 8;
        let nbits = (log2_floor_non_zero(tail) - 1) as usize;
        let prefix = tail >> nbits;
        let code = (nbits << 1) + prefix + 28;
        let extra = tail - (prefix << nbits);
        commands[*cmd_pos] = (code | (extra << 8)) as u32;
        *cmd_pos += 1;
    } else if copylen < 136 {
        let tail = copylen - 8;
        let code = (tail >> 5) + 54;
        let extra = tail & 31;
        commands[*cmd_pos] = (code | (extra << 8)) as u32;
        *cmd_pos += 1;
        commands[*cmd_pos] = 64;
        *cmd_pos += 1;
    } else if copylen < 2120 {
        let tail = copylen - 72;
        let nbits = log2_floor_non_zero(tail) as usize;
        let code = nbits + 52;
        let extra = tail - (1usize << nbits);
        commands[*cmd_pos] = (code | (extra << 8)) as u32;
        *cmd_pos += 1;
        commands[*cmd_pos] = 64;
        *cmd_pos += 1;
    } else {
        let extra = copylen - 2120;
        commands[*cmd_pos] = (63 | (extra << 8)) as u32;
        *cmd_pos += 1;
        commands[*cmd_pos] = 64;
        *cmd_pos += 1;
    }
}

#[inline]
fn emit_distance(distance: u32, commands: &mut [u32], cmd_pos: &mut usize) {
    let d = distance + 3;
    let nbits = log2_floor_non_zero(d as usize) - 1;
    let prefix = (d >> nbits) & 1;
    let offset = (2 + prefix) << nbits;
    let distcode = 2 * (nbits - 1) + prefix + 80;
    let extra = d - offset;
    commands[*cmd_pos] = distcode | (extra << 8);
    *cmd_pos += 1;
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

#[allow(clippy::too_many_arguments)]
fn create_commands(
    all_input: &[u8],
    input_pos: usize,
    block_size: usize,
    input_size: usize,
    table: &mut [i32],
    table_bits: usize,
    min_match: usize,
    literal_buf: &mut [u8],
    command_buf: &mut [u32],
) -> (usize, usize) {
    let mut ip = input_pos;
    let shift = 64 - table_bits;
    let ip_end = input_pos + block_size;
    let mut next_emit = input_pos;
    let mut lit_pos = 0usize;
    let mut cmd_pos = 0usize;

    let mut last_distance: isize = -1;
    const K_INPUT_MARGIN_BYTES: usize = BROTLI_WINDOW_GAP;

    if block_size >= K_INPUT_MARGIN_BYTES {
        let len_limit = (block_size - min_match).min(input_size - K_INPUT_MARGIN_BYTES);
        let ip_limit = input_pos + len_limit;

        ip += 1;
        let mut next_hash = hash(all_input, ip, shift, min_match);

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
                    next_hash = hash(all_input, next_ip, shift, min_match);
                    if last_distance > 0 {
                        candidate = ip - (last_distance as usize);
                        if is_match(all_input, ip, candidate, min_match) {
                            table[hash_val as usize] = ip as i32;
                            break;
                        }
                    }
                    candidate = table[hash_val as usize] as usize;
                    table[hash_val as usize] = ip as i32;
                    if is_match(all_input, ip, candidate, min_match) {
                        break;
                    }
                }

                if ip - candidate > MAX_DISTANCE {
                    continue 'trawl;
                }
                break 'trawl;
            }

            {
                let base = ip;
                let matched = min_match
                    + find_match_length_with_limit(
                        &all_input[candidate + min_match..],
                        &all_input[ip + min_match..],
                        (ip_end - ip) - min_match,
                    );
                let distance = (base - candidate) as isize;
                let insert = base - next_emit;
                ip += matched;
                emit_insert_len(insert as u32, command_buf, &mut cmd_pos);
                literal_buf[lit_pos..lit_pos + insert]
                    .copy_from_slice(&all_input[next_emit..next_emit + insert]);
                lit_pos += insert;
                if distance == last_distance {
                    command_buf[cmd_pos] = 64;
                    cmd_pos += 1;
                } else {
                    emit_distance(distance as u32, command_buf, &mut cmd_pos);
                    last_distance = distance;
                }
                emit_copy_len_last_distance(matched, command_buf, &mut cmd_pos);

                next_emit = ip;
                if ip >= ip_limit {
                    break 'main_loop;
                }

                let cur_hash;
                if min_match == 4 {
                    let input_bytes = load_u64_le(&all_input[ip - 3..]);
                    cur_hash = hash_bytes_at_offset(input_bytes, 3, shift, min_match);
                    let mut prev_hash = hash_bytes_at_offset(input_bytes, 0, shift, min_match);
                    table[prev_hash as usize] = (ip - 3) as i32;
                    prev_hash = hash_bytes_at_offset(input_bytes, 1, shift, min_match);
                    table[prev_hash as usize] = (ip - 2) as i32;
                    // Preserves upstream compress_fragment_two_pass.c line 359
                    // (offset 0 instead of 2) for byte-exact quality 1 parity.
                    prev_hash = hash_bytes_at_offset(input_bytes, 0, shift, min_match);
                    table[prev_hash as usize] = (ip - 1) as i32;
                } else {
                    let mut input_bytes = load_u64_le(&all_input[ip - 5..]);
                    let mut prev_hash = hash_bytes_at_offset(input_bytes, 0, shift, min_match);
                    table[prev_hash as usize] = (ip - 5) as i32;
                    prev_hash = hash_bytes_at_offset(input_bytes, 1, shift, min_match);
                    table[prev_hash as usize] = (ip - 4) as i32;
                    prev_hash = hash_bytes_at_offset(input_bytes, 2, shift, min_match);
                    table[prev_hash as usize] = (ip - 3) as i32;
                    input_bytes = load_u64_le(&all_input[ip - 2..]);
                    cur_hash = hash_bytes_at_offset(input_bytes, 2, shift, min_match);
                    prev_hash = hash_bytes_at_offset(input_bytes, 0, shift, min_match);
                    table[prev_hash as usize] = (ip - 2) as i32;
                    prev_hash = hash_bytes_at_offset(input_bytes, 1, shift, min_match);
                    table[prev_hash as usize] = (ip - 1) as i32;
                }
                candidate = table[cur_hash as usize] as usize;
                table[cur_hash as usize] = ip as i32;
            }

            while ip - candidate <= MAX_DISTANCE && is_match(all_input, ip, candidate, min_match) {
                let base = ip;
                let matched = min_match
                    + find_match_length_with_limit(
                        &all_input[candidate + min_match..],
                        &all_input[ip + min_match..],
                        (ip_end - ip) - min_match,
                    );
                ip += matched;
                last_distance = (base - candidate) as isize;
                emit_copy_len(matched, command_buf, &mut cmd_pos);
                emit_distance(last_distance as u32, command_buf, &mut cmd_pos);

                next_emit = ip;
                if ip >= ip_limit {
                    break 'main_loop;
                }

                let cur_hash;
                if min_match == 4 {
                    let input_bytes = load_u64_le(&all_input[ip - 3..]);
                    cur_hash = hash_bytes_at_offset(input_bytes, 3, shift, min_match);
                    let mut prev_hash = hash_bytes_at_offset(input_bytes, 0, shift, min_match);
                    table[prev_hash as usize] = (ip - 3) as i32;
                    prev_hash = hash_bytes_at_offset(input_bytes, 1, shift, min_match);
                    table[prev_hash as usize] = (ip - 2) as i32;
                    prev_hash = hash_bytes_at_offset(input_bytes, 2, shift, min_match);
                    table[prev_hash as usize] = (ip - 1) as i32;
                } else {
                    let mut input_bytes = load_u64_le(&all_input[ip - 5..]);
                    let mut prev_hash = hash_bytes_at_offset(input_bytes, 0, shift, min_match);
                    table[prev_hash as usize] = (ip - 5) as i32;
                    prev_hash = hash_bytes_at_offset(input_bytes, 1, shift, min_match);
                    table[prev_hash as usize] = (ip - 4) as i32;
                    prev_hash = hash_bytes_at_offset(input_bytes, 2, shift, min_match);
                    table[prev_hash as usize] = (ip - 3) as i32;
                    input_bytes = load_u64_le(&all_input[ip - 2..]);
                    cur_hash = hash_bytes_at_offset(input_bytes, 2, shift, min_match);
                    prev_hash = hash_bytes_at_offset(input_bytes, 0, shift, min_match);
                    table[prev_hash as usize] = (ip - 2) as i32;
                    prev_hash = hash_bytes_at_offset(input_bytes, 1, shift, min_match);
                    table[prev_hash as usize] = (ip - 1) as i32;
                }
                candidate = table[cur_hash as usize] as usize;
                table[cur_hash as usize] = ip as i32;
            }

            ip += 1;
            next_hash = hash(all_input, ip, shift, min_match);
        }
    }

    // emit_remainder:
    if next_emit < ip_end {
        let insert = ip_end - next_emit;
        emit_insert_len(insert as u32, command_buf, &mut cmd_pos);
        literal_buf[lit_pos..lit_pos + insert]
            .copy_from_slice(&all_input[next_emit..next_emit + insert]);
        lit_pos += insert;
    }

    (lit_pos, cmd_pos)
}

fn store_commands(
    s: &mut BrotliTwoPassArena,
    literals: &[u8],
    commands: &[u32],
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    const K_NUM_EXTRA_BITS: [u32; 128] = [
        0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 7, 8, 9, 10, 12, 14, 24, 0, 0, 0, 0, 0,
        0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6,
        7, 8, 9, 10, 24, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5,
        5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, 15, 16, 16, 17, 17,
        18, 18, 19, 19, 20, 20, 21, 21, 22, 22, 23, 23, 24, 24,
    ];
    const K_INSERT_OFFSET: [u32; 24] = [
        0, 1, 2, 3, 4, 5, 6, 8, 10, 14, 18, 26, 34, 50, 66, 98, 130, 194, 322, 578, 1090, 2114,
        6210, 22594,
    ];

    s.lit_histo.fill(0);
    s.cmd_depth.fill(0);
    s.cmd_bits.fill(0);
    s.cmd_histo.fill(0);

    for &lit in literals {
        s.lit_histo[lit as usize] += 1;
    }
    brotli_build_and_store_huffman_tree_fast(
        &mut s.tmp_tree,
        &s.lit_histo,
        literals.len(),
        8,
        &mut s.lit_depth,
        &mut s.lit_bits,
        storage_ix,
        storage,
    );

    for &cmd in commands {
        let code = (cmd & 0xFF) as usize;
        s.cmd_histo[code] += 1;
    }
    s.cmd_histo[1] += 1;
    s.cmd_histo[2] += 1;
    s.cmd_histo[64] += 1;
    s.cmd_histo[84] += 1;
    build_and_store_command_prefix_code(s, storage_ix, storage);

    let mut lit_ix = 0usize;
    for &cmd in commands {
        let code = (cmd & 0xFF) as usize;
        let extra = cmd >> 8;
        brotli_write_bits(
            s.cmd_depth[code] as usize,
            u64::from(s.cmd_bits[code]),
            storage_ix,
            storage,
        );
        brotli_write_bits(
            K_NUM_EXTRA_BITS[code] as usize,
            u64::from(extra),
            storage_ix,
            storage,
        );
        if code < 24 {
            let insert = (K_INSERT_OFFSET[code] + extra) as usize;
            for &lit in &literals[lit_ix..lit_ix + insert] {
                brotli_write_bits(
                    s.lit_depth[lit as usize] as usize,
                    u64::from(s.lit_bits[lit as usize]),
                    storage_ix,
                    storage,
                );
            }
            lit_ix += insert;
        }
    }
}

fn should_compress(s: &mut BrotliTwoPassArena, input: &[u8], num_literals: usize) -> bool {
    let input_size = input.len();
    let corpus_size = input_size as f64;
    if (num_literals as f64) < MIN_RATIO * corpus_size {
        true
    } else {
        let max_total_bit_cost = corpus_size * 8.0 * MIN_RATIO / (SAMPLE_RATE as f64);
        s.lit_histo.fill(0);
        let mut i = 0usize;
        while i < input_size {
            s.lit_histo[input[i] as usize] += 1;
            i += SAMPLE_RATE;
        }
        brotli_bits_entropy(&s.lit_histo, 256) < max_total_bit_cost
    }
}

fn rewind_bit_position(new_storage_ix: usize, storage_ix: &mut usize, storage: &mut [u8]) {
    let bitpos = new_storage_ix & 7;
    let mask = (1u8 << bitpos) - 1;
    storage[new_storage_ix >> 3] &= mask;
    *storage_ix = new_storage_ix;
}

fn emit_uncompressed_meta_block(input: &[u8], storage_ix: &mut usize, storage: &mut [u8]) {
    let input_size = input.len();
    brotli_store_meta_block_header(input_size, true, storage_ix, storage);
    *storage_ix = (*storage_ix + 7) & !7;
    let out_pos = *storage_ix >> 3;
    storage[out_pos..out_pos + input_size].copy_from_slice(input);
    *storage_ix += input_size << 3;
    storage[*storage_ix >> 3] = 0;
}

#[allow(clippy::too_many_arguments)]
fn brotli_compress_fragment_two_pass_impl(
    s: &mut BrotliTwoPassArena,
    all_input: &[u8],
    command_buf: &mut [u32],
    literal_buf: &mut [u8],
    table: &mut [i32],
    table_bits: usize,
    min_match: usize,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let mut input_pos = 0usize;
    let mut input_size = all_input.len();

    while input_size > 0 {
        let block_size = input_size.min(K_COMPRESS_FRAGMENT_TWO_PASS_BLOCK_SIZE);
        let (num_literals, num_commands) = create_commands(
            all_input,
            input_pos,
            block_size,
            input_size,
            table,
            table_bits,
            min_match,
            literal_buf,
            command_buf,
        );
        let block_slice = &all_input[input_pos..input_pos + block_size];
        if should_compress(s, block_slice, num_literals) {
            brotli_store_meta_block_header(block_size, false, storage_ix, storage);
            brotli_write_bits(13, 0, storage_ix, storage);
            store_commands(
                s,
                &literal_buf[..num_literals],
                &command_buf[..num_commands],
                storage_ix,
                storage,
            );
        } else {
            emit_uncompressed_meta_block(block_slice, storage_ix, storage);
        }
        input_pos += block_size;
        input_size -= block_size;
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_compress_fragment_two_pass(
    s: &mut BrotliTwoPassArena,
    input: &[u8],
    is_last: bool,
    command_buf: &mut [u32],
    literal_buf: &mut [u8],
    table: &mut [i32],
    table_size: usize,
    storage_ix: &mut usize,
    storage: &mut [u8],
) {
    let initial_storage_ix = *storage_ix;
    let table_bits = log2_floor_non_zero(table_size) as usize;
    let min_match = if table_bits <= 15 { 4 } else { 6 };

    debug_assert!((8..=17).contains(&table_bits));
    brotli_compress_fragment_two_pass_impl(
        s,
        input,
        command_buf,
        literal_buf,
        table,
        table_bits,
        min_match,
        storage_ix,
        storage,
    );

    if *storage_ix - initial_storage_ix > 31 + (input.len() << 3) {
        rewind_bit_position(initial_storage_ix, storage_ix, storage);
        emit_uncompressed_meta_block(input, storage_ix, storage);
    }

    if is_last {
        brotli_write_bits(1, 1, storage_ix, storage);
        brotli_write_bits(1, 1, storage_ix, storage);
        *storage_ix = (*storage_ix + 7) & !7;
    }
}
