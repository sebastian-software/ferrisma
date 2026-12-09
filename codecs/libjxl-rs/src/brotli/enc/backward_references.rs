// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/backward_references.{h,c} and
// c/enc/backward_references_inc.h.

#![forbid(unsafe_code)]

use super::super::constants::{BROTLI_NUM_DISTANCE_SHORT_CODES, brotli_max_backward_limit};
use super::command::Command;
use super::hash::{BROTLI_SCORE_BASE, Hasher, HasherSearchResult};
use super::params::{
    BrotliEncoderParams, MIN_QUALITY_FOR_EXTENSIVE_REFERENCE_SEARCH,
    literal_spree_length_for_sparse_search,
};

#[inline]
fn compute_distance_code(distance: usize, max_distance: usize, dist_cache: &[i32]) -> usize {
    if distance <= max_distance {
        let distance_plus_3 = distance + 3;
        let d0 = dist_cache[0] as isize as usize;
        let d1 = dist_cache[1] as isize as usize;
        let offset0 = distance_plus_3.wrapping_sub(d0);
        let offset1 = distance_plus_3.wrapping_sub(d1);
        if distance == d0 {
            return 0;
        } else if distance == d1 {
            return 1;
        } else if offset0 < 7 {
            return (0x9750468usize >> (4 * offset0)) & 0xF;
        } else if offset1 < 7 {
            return (0xFDB1ACEusize >> (4 * offset1)) & 0xF;
        } else if distance == (dist_cache[2] as isize as usize) {
            return 2;
        } else if distance == (dist_cache[3] as isize as usize) {
            return 3;
        }
    }
    distance + (BROTLI_NUM_DISTANCE_SHORT_CODES as usize) - 1
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_create_backward_references(
    num_bytes: usize,
    mut position: usize,
    ringbuffer: &[u8],
    ringbuffer_mask: usize,
    params: &BrotliEncoderParams,
    hasher: &mut Hasher,
    dist_cache: &mut [i32],
    last_insert_len: &mut usize,
    commands: &mut [Command],
    num_commands: &mut usize,
    num_literals: &mut usize,
) {
    let max_backward_limit = brotli_max_backward_limit(params.lgwin as u32);
    let position_offset = params.stream_offset;
    let hash_type_len = hasher.hash_type_length();
    let store_lookahead = hasher.store_lookahead();

    let mut cmd_idx = 0usize;
    let mut insert_length = *last_insert_len;
    let pos_end = position + num_bytes;
    let store_end = if num_bytes >= store_lookahead {
        position + num_bytes - store_lookahead + 1
    } else {
        position
    };

    let random_heuristics_window_size = literal_spree_length_for_sparse_search(params);
    let mut apply_random_heuristics = position + random_heuristics_window_size;
    let k_min_score = BROTLI_SCORE_BASE + 100;

    hasher.prepare_distance_cache(dist_cache);

    while position + hash_type_len < pos_end {
        let mut max_length = pos_end - position;
        let mut max_distance = position.min(max_backward_limit);
        let mut dictionary_start = (position + position_offset).min(max_backward_limit);
        let mut sr = HasherSearchResult {
            len: 0,
            distance: 0,
            score: k_min_score,
            len_code_delta: 0,
        };
        hasher.find_longest_match(
            ringbuffer,
            ringbuffer_mask,
            dist_cache,
            position,
            max_length,
            max_distance,
            dictionary_start,
            params.dist.max_distance,
            &mut sr,
        );
        if sr.score > k_min_score {
            let mut delayed_backward_references_in_row = 0i32;
            max_length -= 1;
            loop {
                const COST_DIFF_LAZY: usize = 175;
                let mut sr2 = HasherSearchResult {
                    len: if params.quality < MIN_QUALITY_FOR_EXTENSIVE_REFERENCE_SEARCH {
                        (sr.len - 1).min(max_length)
                    } else {
                        0
                    },
                    distance: 0,
                    score: k_min_score,
                    len_code_delta: 0,
                };
                max_distance = (position + 1).min(max_backward_limit);
                dictionary_start = (position + 1 + position_offset).min(max_backward_limit);
                hasher.find_longest_match(
                    ringbuffer,
                    ringbuffer_mask,
                    dist_cache,
                    position + 1,
                    max_length,
                    max_distance,
                    dictionary_start,
                    params.dist.max_distance,
                    &mut sr2,
                );
                if sr2.score >= sr.score + COST_DIFF_LAZY {
                    position += 1;
                    insert_length += 1;
                    sr = sr2;
                    delayed_backward_references_in_row += 1;
                    if delayed_backward_references_in_row < 4 && position + hash_type_len < pos_end
                    {
                        max_length -= 1;
                        continue;
                    }
                }
                break;
            }
            apply_random_heuristics = position + 2 * sr.len + random_heuristics_window_size;
            dictionary_start = (position + position_offset).min(max_backward_limit);
            {
                let distance_code =
                    compute_distance_code(sr.distance, dictionary_start, dist_cache);
                if sr.distance <= dictionary_start && distance_code > 0 {
                    dist_cache[3] = dist_cache[2];
                    dist_cache[2] = dist_cache[1];
                    dist_cache[1] = dist_cache[0];
                    dist_cache[0] = sr.distance as i32;
                    hasher.prepare_distance_cache(dist_cache);
                }
                commands[cmd_idx] = Command::init(
                    &params.dist,
                    insert_length,
                    sr.len,
                    sr.len_code_delta,
                    distance_code,
                );
                cmd_idx += 1;
            }
            *num_literals += insert_length;
            insert_length = 0;
            {
                let mut range_start = position + 2;
                let range_end = (position + sr.len).min(store_end);
                if sr.distance < (sr.len >> 2) {
                    range_start =
                        range_end.min(range_start.max(position + sr.len - (sr.distance << 2)));
                }
                hasher.store_range(ringbuffer, ringbuffer_mask, range_start, range_end);
            }
            position += sr.len;
        } else {
            insert_length += 1;
            position += 1;
            if position > apply_random_heuristics {
                if position > apply_random_heuristics + 4 * random_heuristics_window_size {
                    let k_margin = (store_lookahead - 1).max(4);
                    let pos_jump = (position + 16).min(pos_end - k_margin);
                    while position < pos_jump {
                        hasher.store(ringbuffer, ringbuffer_mask, position);
                        position += 4;
                        insert_length += 4;
                    }
                } else {
                    let k_margin = (store_lookahead - 1).max(2);
                    let pos_jump = (position + 8).min(pos_end - k_margin);
                    while position < pos_jump {
                        hasher.store(ringbuffer, ringbuffer_mask, position);
                        position += 2;
                        insert_length += 2;
                    }
                }
            }
        }
    }
    insert_length += pos_end - position;
    *last_insert_len = insert_length;
    *num_commands += cmd_idx;
}
