// Copyright 2010, 2016, 2018 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/hash.h,
// matching_tag_mask.h, and all hash_*_inc.h hasher templates.

#![forbid(unsafe_code)]

use super::super::constants::BROTLI_WINDOW_GAP;
use super::super::dictionary::brotli_get_dictionary;
use super::fast_log::log2_floor_non_zero;
use super::memory::{EncBuf, EncMemoryManager};
use super::params::{
    BrotliEncoderParams, BrotliHasherParams, HQ_ZOPFLIFICATION_QUALITY, choose_hasher,
};
use super::static_dict::{
    BROTLI_MAX_STATIC_DICTIONARY_MATCH_LEN, K_CUTOFF_TRANSFORMS, K_CUTOFF_TRANSFORMS_COUNT,
    K_HASH_MUL_32, K_HASH_MUL_64, K_INVALID_MATCH, find_all_static_dictionary_matches,
    find_match_length_with_limit, hash14, load_u32_le, load_u64_le, static_encoder_tables,
};

pub(crate) type Score = usize;

pub(crate) const BROTLI_LITERAL_BYTE_SCORE: usize = 135;
pub(crate) const BROTLI_DISTANCE_BIT_PENALTY: usize = 30;
pub(crate) const BROTLI_SCORE_BASE: usize =
    BROTLI_DISTANCE_BIT_PENALTY * 8 * std::mem::size_of::<usize>();

pub(crate) const MAX_NUM_MATCHES_H10: usize = 128;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct HasherSearchResult {
    pub(crate) len: usize,
    pub(crate) distance: usize,
    pub(crate) score: Score,
    pub(crate) len_code_delta: i32,
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct BackwardMatch {
    pub(crate) distance: u32,
    pub(crate) length_and_code: u32,
}

impl BackwardMatch {
    #[inline]
    pub(crate) fn new(dist: usize, len: usize) -> Self {
        Self {
            distance: dist as u32,
            length_and_code: (len as u32) << 5,
        }
    }

    #[inline]
    pub(crate) fn new_dictionary(dist: usize, len: usize, len_code: usize) -> Self {
        Self {
            distance: dist as u32,
            length_and_code: ((len as u32) << 5)
                | if len == len_code { 0 } else { len_code as u32 },
        }
    }

    #[inline]
    pub(crate) fn length(&self) -> usize {
        (self.length_and_code >> 5) as usize
    }

    #[inline]
    pub(crate) fn length_code(&self) -> usize {
        let code = (self.length_and_code & 31) as usize;
        if code != 0 { code } else { self.length() }
    }
}

#[inline]
pub(crate) fn prepare_distance_cache(distance_cache: &mut [i32], num_distances: i32) {
    if num_distances > 4 {
        let last_distance = distance_cache[0];
        distance_cache[4] = last_distance.wrapping_sub(1);
        distance_cache[5] = last_distance.wrapping_add(1);
        distance_cache[6] = last_distance.wrapping_sub(2);
        distance_cache[7] = last_distance.wrapping_add(2);
        distance_cache[8] = last_distance.wrapping_sub(3);
        distance_cache[9] = last_distance.wrapping_add(3);
        if num_distances > 10 {
            let next_last_distance = distance_cache[1];
            distance_cache[10] = next_last_distance.wrapping_sub(1);
            distance_cache[11] = next_last_distance.wrapping_add(1);
            distance_cache[12] = next_last_distance.wrapping_sub(2);
            distance_cache[13] = next_last_distance.wrapping_add(2);
            distance_cache[14] = next_last_distance.wrapping_sub(3);
            distance_cache[15] = next_last_distance.wrapping_add(3);
        }
    }
}

#[inline]
fn backward_reference_score(copy_length: usize, backward_reference_offset: usize) -> Score {
    BROTLI_SCORE_BASE + BROTLI_LITERAL_BYTE_SCORE * copy_length
        - BROTLI_DISTANCE_BIT_PENALTY * (log2_floor_non_zero(backward_reference_offset) as usize)
}

#[inline]
fn backward_reference_score_using_last_distance(copy_length: usize) -> Score {
    BROTLI_LITERAL_BYTE_SCORE * copy_length + BROTLI_SCORE_BASE + 15
}

#[inline]
fn backward_reference_penalty_using_last_distance(distance_short_code: usize) -> Score {
    39 + ((0x1CA10usize >> (distance_short_code & 0xE)) & 0xE)
}

#[inline]
fn test_static_dictionary_item(
    len: usize,
    word_idx: usize,
    data: &[u8],
    max_length: usize,
    max_backward: usize,
    max_distance: usize,
    out: &mut HasherSearchResult,
) -> bool {
    if len > max_length {
        return false;
    }
    let words = brotli_get_dictionary();
    let offset = (words.offsets_by_length[len] as usize) + len * word_idx;
    let matchlen = find_match_length_with_limit(data, &words.data[offset..], len);
    if matchlen + (K_CUTOFF_TRANSFORMS_COUNT as usize) <= len || matchlen == 0 {
        return false;
    }
    let cut = len - matchlen;
    let transform_id = (cut << 2) + (((K_CUTOFF_TRANSFORMS >> (cut * 6)) & 0x3F) as usize);
    let backward = max_backward + 1 + word_idx + (transform_id << words.size_bits_by_length[len]);
    if backward > max_distance {
        return false;
    }
    let score = backward_reference_score(matchlen, backward);
    if score < out.score {
        return false;
    }
    out.len = matchlen;
    out.len_code_delta = (len as i32) - (matchlen as i32);
    out.distance = backward;
    out.score = score;
    true
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn search_in_static_dictionary(
    dict_num_lookups: &mut usize,
    dict_num_matches: &mut usize,
    data: &[u8],
    max_length: usize,
    max_backward: usize,
    max_distance: usize,
    out: &mut HasherSearchResult,
    shallow: bool,
) {
    if *dict_num_matches < (*dict_num_lookups >> 7) {
        return;
    }
    let tables = static_encoder_tables();
    let base_key = (hash14(data) as usize) << 1;
    let iters = if shallow { 1usize } else { 2usize };
    for key in base_key..(base_key + iters) {
        *dict_num_lookups += 1;
        let len = tables.hash_lengths[key] as usize;
        if len != 0 {
            let word_idx = tables.hash_words[key] as usize;
            if test_static_dictionary_item(
                len,
                word_idx,
                data,
                max_length,
                max_backward,
                max_distance,
                out,
            ) {
                *dict_num_matches += 1;
            }
        }
    }
}

/// Safe, portable equivalent of `GetMatchingTagMask` in `c/enc/matching_tag_mask.h`.
#[inline]
fn get_matching_tag_mask(chunk_count: usize, tag: u8, tag_bucket: &[u8], head: usize) -> u64 {
    let mut matches = 0u64;
    let total = chunk_count.min(4) * 16;
    for (i, &t) in tag_bucket[..total].iter().enumerate() {
        if t == tag {
            matches |= 1u64 << i;
        }
    }
    if chunk_count == 1 {
        u64::from((matches as u16).rotate_right((head & 0x0F) as u32))
    } else if chunk_count == 2 {
        u64::from((matches as u32).rotate_right((head & 0x1F) as u32))
    } else {
        matches.rotate_right((head & 0x3F) as u32)
    }
}

// ============================================================================
// HashLongestMatchQuickly (H2, H3, H4, H54)
// ============================================================================

pub(crate) struct HashLongestMatchQuickly {
    bucket_bits: u32,
    bucket_size: usize,
    bucket_mask: usize,
    bucket_sweep: usize,
    bucket_sweep_mask: usize,
    hash_len: u32,
    use_dictionary: bool,
    buckets: EncBuf<u32>,
}

impl HashLongestMatchQuickly {
    fn new(
        m: &mut EncMemoryManager,
        bucket_bits: u32,
        bucket_sweep_bits: u32,
        hash_len: u32,
        use_dictionary: bool,
    ) -> Self {
        let bucket_size = 1usize << bucket_bits;
        let bucket_sweep = 1usize << bucket_sweep_bits;
        let buckets = m.alloc::<u32>(bucket_size);
        Self {
            bucket_bits,
            bucket_size,
            bucket_mask: bucket_size - 1,
            bucket_sweep,
            bucket_sweep_mask: (bucket_sweep - 1) << 3,
            hash_len,
            use_dictionary,
            buckets,
        }
    }

    #[inline]
    fn hash_bytes(&self, data: &[u8]) -> usize {
        let h = (load_u64_le(data) << (64 - 8 * self.hash_len)).wrapping_mul(K_HASH_MUL_64);
        (h >> (64 - self.bucket_bits)) as usize
    }

    fn prepare(&mut self, one_shot: bool, input_size: usize, data: &[u8]) {
        let partial_prepare_threshold = self.bucket_size >> 5;
        if one_shot && input_size <= partial_prepare_threshold {
            for i in 0..input_size {
                let key = self.hash_bytes(&data[i..]);
                if self.bucket_sweep == 1 {
                    self.buckets[key] = 0;
                } else {
                    for j in 0..self.bucket_sweep {
                        self.buckets[(key + (j << 3)) & self.bucket_mask] = 0;
                    }
                }
            }
        } else {
            self.buckets.as_mut_slice().fill(0);
        }
    }

    #[inline]
    fn store(&mut self, data: &[u8], mask: usize, ix: usize) {
        let key = self.hash_bytes(&data[ix & mask..]);
        if self.bucket_sweep == 1 {
            self.buckets[key] = ix as u32;
        } else {
            let off = ix & self.bucket_sweep_mask;
            self.buckets[(key + off) & self.bucket_mask] = ix as u32;
        }
    }

    #[inline]
    fn store_range(&mut self, data: &[u8], mask: usize, ix_start: usize, ix_end: usize) {
        for i in ix_start..ix_end {
            self.store(data, mask, i);
        }
    }

    #[inline]
    fn stitch_to_previous_block(
        &mut self,
        num_bytes: usize,
        position: usize,
        ringbuffer: &[u8],
        ringbuffer_mask: usize,
    ) {
        if num_bytes >= 7 && position >= 3 {
            self.store(ringbuffer, ringbuffer_mask, position - 3);
            self.store(ringbuffer, ringbuffer_mask, position - 2);
            self.store(ringbuffer, ringbuffer_mask, position - 1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn find_longest_match(
        &mut self,
        dict_num_lookups: &mut usize,
        dict_num_matches: &mut usize,
        data: &[u8],
        ring_buffer_mask: usize,
        distance_cache: &[i32],
        cur_ix: usize,
        max_length: usize,
        max_backward: usize,
        dictionary_distance: usize,
        max_distance: usize,
        out: &mut HasherSearchResult,
    ) {
        let best_len_in = out.len;
        let cur_ix_masked = cur_ix & ring_buffer_mask;
        let mut compare_char = data[cur_ix_masked + best_len_in];
        let key = self.hash_bytes(&data[cur_ix_masked..]);
        let min_score = out.score;
        let mut best_score = out.score;
        let mut best_len = best_len_in;
        let cached_backward = distance_cache[0] as isize as usize;
        let mut prev_ix = cur_ix.wrapping_sub(cached_backward);

        out.len_code_delta = 0;
        if prev_ix < cur_ix {
            prev_ix &= ring_buffer_mask;
            if compare_char == data[prev_ix + best_len] {
                let len = find_match_length_with_limit(
                    &data[prev_ix..],
                    &data[cur_ix_masked..],
                    max_length,
                );
                if len >= 4 {
                    let score = backward_reference_score_using_last_distance(len);
                    if best_score < score {
                        out.len = len;
                        out.distance = cached_backward;
                        out.score = score;
                        if self.bucket_sweep == 1 {
                            self.buckets[key] = cur_ix as u32;
                            return;
                        } else {
                            best_len = len;
                            best_score = score;
                            compare_char = data[cur_ix_masked + len];
                        }
                    }
                }
            }
        }

        let mut key_out = 0usize;
        if self.bucket_sweep == 1 {
            prev_ix = self.buckets[key] as usize;
            self.buckets[key] = cur_ix as u32;
            let backward = cur_ix.wrapping_sub(prev_ix);
            prev_ix &= ring_buffer_mask;
            if compare_char != data[prev_ix + best_len_in] {
                return;
            }
            if backward == 0 || backward > max_backward {
                return;
            }
            let len =
                find_match_length_with_limit(&data[prev_ix..], &data[cur_ix_masked..], max_length);
            if len >= 4 {
                let score = backward_reference_score(len, backward);
                if best_score < score {
                    out.len = len;
                    out.distance = backward;
                    out.score = score;
                    return;
                }
            }
        } else {
            let mut keys = [0usize; 4];
            for (i, k) in keys[..self.bucket_sweep].iter_mut().enumerate() {
                *k = (key + (i << 3)) & self.bucket_mask;
            }
            key_out = keys[(cur_ix & self.bucket_sweep_mask) >> 3];
            for &k in &keys[..self.bucket_sweep] {
                prev_ix = self.buckets[k] as usize;
                let backward = cur_ix.wrapping_sub(prev_ix);
                prev_ix &= ring_buffer_mask;
                if compare_char != data[prev_ix + best_len] {
                    continue;
                }
                if backward == 0 || backward > max_backward {
                    continue;
                }
                let len = find_match_length_with_limit(
                    &data[prev_ix..],
                    &data[cur_ix_masked..],
                    max_length,
                );
                if len >= 4 {
                    let score = backward_reference_score(len, backward);
                    if best_score < score {
                        best_len = len;
                        out.len = len;
                        compare_char = data[cur_ix_masked + len];
                        best_score = score;
                        out.score = score;
                        out.distance = backward;
                    }
                }
            }
        }

        if self.use_dictionary && min_score == out.score {
            search_in_static_dictionary(
                dict_num_lookups,
                dict_num_matches,
                &data[cur_ix_masked..],
                max_length,
                dictionary_distance,
                max_distance,
                out,
                true,
            );
        }
        if self.bucket_sweep != 1 {
            self.buckets[key_out] = cur_ix as u32;
        }
    }
}

// ============================================================================
// HashLongestMatch (H5) & HashLongestMatch64 (H6)
// ============================================================================

pub(crate) struct HashLongestMatch {
    is_64: bool,
    bucket_size: usize,
    block_size: usize,
    hash_shift: u32,
    hash_mul: u64,
    block_mask: usize,
    block_bits: u32,
    num_last_distances_to_check: i32,
    num: EncBuf<u16>,
    buckets: EncBuf<u32>,
}

impl HashLongestMatch {
    fn new(m: &mut EncMemoryManager, params: &BrotliHasherParams, is_64: bool) -> Self {
        let bucket_size = 1usize << params.bucket_bits;
        let block_size = 1usize << params.block_bits;
        let num = m.alloc::<u16>(bucket_size);
        let buckets = m.alloc::<u32>(bucket_size * block_size);
        Self {
            is_64,
            bucket_size,
            block_size,
            hash_shift: (32 - params.bucket_bits) as u32,
            hash_mul: K_HASH_MUL_64 << (64 - 5 * 8),
            block_mask: block_size - 1,
            block_bits: params.block_bits as u32,
            num_last_distances_to_check: params.num_last_distances_to_check,
            num,
            buckets,
        }
    }

    #[inline]
    fn hash_type_length(&self) -> usize {
        if self.is_64 { 8 } else { 4 }
    }

    #[inline]
    fn hash_bytes(&self, data: &[u8]) -> usize {
        if self.is_64 {
            let h = load_u64_le(data).wrapping_mul(self.hash_mul);
            (h >> (64 - 15)) as usize
        } else {
            let h = load_u32_le(data).wrapping_mul(K_HASH_MUL_32);
            (h >> self.hash_shift) as usize
        }
    }

    fn prepare(&mut self, one_shot: bool, input_size: usize, data: &[u8]) {
        let partial_prepare_threshold = self.bucket_size >> 6;
        if one_shot && input_size <= partial_prepare_threshold {
            for i in 0..input_size {
                let key = self.hash_bytes(&data[i..]);
                self.num[key] = 0;
            }
        } else {
            self.num.as_mut_slice().fill(0);
        }
    }

    #[inline]
    fn store(&mut self, data: &[u8], mask: usize, ix: usize) {
        let key = self.hash_bytes(&data[ix & mask..]);
        let minor_ix = (self.num[key] as usize) & self.block_mask;
        let offset = minor_ix + (key << self.block_bits);
        self.num[key] = self.num[key].wrapping_add(1);
        self.buckets[offset] = ix as u32;
    }

    #[inline]
    fn store_range(&mut self, data: &[u8], mask: usize, ix_start: usize, ix_end: usize) {
        for i in ix_start..ix_end {
            self.store(data, mask, i);
        }
    }

    #[inline]
    fn stitch_to_previous_block(
        &mut self,
        num_bytes: usize,
        position: usize,
        ringbuffer: &[u8],
        ringbuffer_mask: usize,
    ) {
        if num_bytes >= self.hash_type_length() - 1 && position >= 3 {
            self.store(ringbuffer, ringbuffer_mask, position - 3);
            self.store(ringbuffer, ringbuffer_mask, position - 2);
            self.store(ringbuffer, ringbuffer_mask, position - 1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn find_longest_match(
        &mut self,
        dict_num_lookups: &mut usize,
        dict_num_matches: &mut usize,
        data: &[u8],
        ring_buffer_mask: usize,
        distance_cache: &[i32],
        cur_ix: usize,
        max_length: usize,
        max_backward: usize,
        dictionary_distance: usize,
        max_distance: usize,
        out: &mut HasherSearchResult,
    ) {
        let cur_ix_masked = cur_ix & ring_buffer_mask;
        let min_score = out.score;
        let mut best_score = out.score;
        let mut best_len = out.len;
        let key = self.hash_bytes(&data[cur_ix_masked..]);
        let bucket_base = key << self.block_bits;
        out.len = 0;
        out.len_code_delta = 0;

        for (i, &dc) in distance_cache[..self.num_last_distances_to_check as usize]
            .iter()
            .enumerate()
        {
            let backward = dc as isize as usize;
            let mut prev_ix = cur_ix.wrapping_sub(backward);
            if prev_ix >= cur_ix || backward > max_backward {
                continue;
            }
            prev_ix &= ring_buffer_mask;
            if cur_ix_masked + best_len > ring_buffer_mask {
                break;
            }
            if prev_ix + best_len > ring_buffer_mask
                || data[cur_ix_masked + best_len] != data[prev_ix + best_len]
            {
                continue;
            }
            let len =
                find_match_length_with_limit(&data[prev_ix..], &data[cur_ix_masked..], max_length);
            if len >= 3 || (len == 2 && i < 2) {
                let mut score = backward_reference_score_using_last_distance(len);
                if best_score < score {
                    if i != 0 {
                        score -= backward_reference_penalty_using_last_distance(i);
                    }
                    if best_score < score {
                        best_score = score;
                        best_len = len;
                        out.len = best_len;
                        out.distance = backward;
                        out.score = best_score;
                    }
                }
            }
        }

        if best_len < 3 {
            best_len = 3;
        }

        let num_key = self.num[key] as usize;
        let down = num_key.saturating_sub(self.block_size);
        let first4 = if self.is_64 {
            load_u32_le(&data[cur_ix_masked..])
        } else {
            0
        };
        let max_length_m4 = max_length.saturating_sub(4);
        let mut i = num_key;
        while i > down {
            i -= 1;
            let mut prev_ix = self.buckets[bucket_base + (i & self.block_mask)] as usize;
            let backward = cur_ix.wrapping_sub(prev_ix);
            if backward > max_backward {
                break;
            }
            prev_ix &= ring_buffer_mask;
            if cur_ix_masked + best_len > ring_buffer_mask {
                break;
            }
            if prev_ix + best_len > ring_buffer_mask
                || load_u32_le(&data[cur_ix_masked + best_len - 3..])
                    != load_u32_le(&data[prev_ix + best_len - 3..])
            {
                continue;
            }
            if self.is_64 {
                if first4 != load_u32_le(&data[prev_ix..]) {
                    continue;
                }
                let len = find_match_length_with_limit(
                    &data[prev_ix + 4..],
                    &data[cur_ix_masked + 4..],
                    max_length_m4,
                ) + 4;
                let score = backward_reference_score(len, backward);
                if best_score < score {
                    best_score = score;
                    best_len = len;
                    out.len = best_len;
                    out.distance = backward;
                    out.score = best_score;
                }
            } else {
                let len = find_match_length_with_limit(
                    &data[prev_ix..],
                    &data[cur_ix_masked..],
                    max_length,
                );
                if len >= 4 {
                    let score = backward_reference_score(len, backward);
                    if best_score < score {
                        best_score = score;
                        best_len = len;
                        out.len = best_len;
                        out.distance = backward;
                        out.score = best_score;
                    }
                }
            }
        }
        self.buckets[bucket_base + (num_key & self.block_mask)] = cur_ix as u32;
        self.num[key] = self.num[key].wrapping_add(1);

        if min_score == out.score {
            search_in_static_dictionary(
                dict_num_lookups,
                dict_num_matches,
                &data[cur_ix_masked..],
                max_length,
                dictionary_distance,
                max_distance,
                out,
                false,
            );
        }
    }
}

// ============================================================================
// HashLongestMatchSimd (H58) & HashLongestMatch64Simd (H68)
// ============================================================================

const TAG_HASH_BITS: u32 = 8;
const TAG_HASH_MASK: usize = (1 << TAG_HASH_BITS) - 1;

pub(crate) struct HashLongestMatchSimd {
    is_64: bool,
    bucket_size: usize,
    block_size: usize,
    hash_shift: u32,
    hash_mul: u64,
    block_mask: usize,
    block_bits: u32,
    num_last_distances_to_check: i32,
    num: EncBuf<u16>,
    tags: EncBuf<u8>,
    buckets: EncBuf<u32>,
}

impl HashLongestMatchSimd {
    fn new(m: &mut EncMemoryManager, params: &BrotliHasherParams, is_64: bool) -> Self {
        let bucket_size = 1usize << params.bucket_bits;
        let block_size = 1usize << params.block_bits;
        let num = m.alloc::<u16>(bucket_size);
        let tags = m.alloc::<u8>(bucket_size * block_size);
        let buckets = m.alloc::<u32>(bucket_size * block_size);
        Self {
            is_64,
            bucket_size,
            block_size,
            hash_shift: (32 - params.bucket_bits - (TAG_HASH_BITS as i32)) as u32,
            hash_mul: K_HASH_MUL_64 << (64 - 5 * 8),
            block_mask: block_size - 1,
            block_bits: params.block_bits as u32,
            num_last_distances_to_check: params.num_last_distances_to_check,
            num,
            tags,
            buckets,
        }
    }

    #[inline]
    fn hash_type_length(&self) -> usize {
        if self.is_64 { 8 } else { 4 }
    }

    #[inline]
    fn hash_bytes(&self, data: &[u8]) -> usize {
        if self.is_64 {
            let h = load_u64_le(data).wrapping_mul(self.hash_mul);
            (h >> (64 - 15 - TAG_HASH_BITS)) as usize
        } else {
            let h = load_u32_le(data).wrapping_mul(K_HASH_MUL_32);
            (h >> self.hash_shift) as usize
        }
    }

    fn prepare(&mut self, one_shot: bool, input_size: usize, data: &[u8]) {
        let partial_prepare_threshold = self.bucket_size >> 6;
        if one_shot && input_size <= partial_prepare_threshold {
            for i in 0..input_size {
                let hash = self.hash_bytes(&data[i..]);
                let key = hash >> TAG_HASH_BITS;
                self.num[key] = 65535;
            }
        } else {
            self.num.as_mut_slice().fill(65535);
        }
    }

    #[inline]
    fn store(&mut self, data: &[u8], mask: usize, ix: usize) {
        let hash = self.hash_bytes(&data[ix & mask..]);
        let key = hash >> TAG_HASH_BITS;
        let tag = (hash & TAG_HASH_MASK) as u8;
        let minor_ix = (self.num[key] as usize) & self.block_mask;
        let offset = minor_ix + (key << self.block_bits);
        self.num[key] = self.num[key].wrapping_sub(1);
        self.buckets[offset] = ix as u32;
        self.tags[offset] = tag;
    }

    #[inline]
    fn store_range(&mut self, data: &[u8], mask: usize, ix_start: usize, ix_end: usize) {
        for i in ix_start..ix_end {
            self.store(data, mask, i);
        }
    }

    #[inline]
    fn stitch_to_previous_block(
        &mut self,
        num_bytes: usize,
        position: usize,
        ringbuffer: &[u8],
        ringbuffer_mask: usize,
    ) {
        if num_bytes >= self.hash_type_length() - 1 && position >= 3 {
            self.store(ringbuffer, ringbuffer_mask, position - 3);
            self.store(ringbuffer, ringbuffer_mask, position - 2);
            self.store(ringbuffer, ringbuffer_mask, position - 1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn find_longest_match(
        &mut self,
        dict_num_lookups: &mut usize,
        dict_num_matches: &mut usize,
        data: &[u8],
        ring_buffer_mask: usize,
        distance_cache: &[i32],
        cur_ix: usize,
        max_length: usize,
        max_backward: usize,
        dictionary_distance: usize,
        max_distance: usize,
        out: &mut HasherSearchResult,
    ) {
        let cur_ix_masked = cur_ix & ring_buffer_mask;
        let min_score = out.score;
        let mut best_score = out.score;
        let mut best_len = out.len;
        let hash = self.hash_bytes(&data[cur_ix_masked..]);
        let key = hash >> TAG_HASH_BITS;
        let bucket_base = key << self.block_bits;
        out.len = 0;
        out.len_code_delta = 0;

        for (i, &dc) in distance_cache[..self.num_last_distances_to_check as usize]
            .iter()
            .enumerate()
        {
            let backward = dc as isize as usize;
            let mut prev_ix = cur_ix.wrapping_sub(backward);
            if prev_ix >= cur_ix || backward > max_backward {
                continue;
            }
            prev_ix &= ring_buffer_mask;
            if cur_ix_masked + best_len > ring_buffer_mask {
                break;
            }
            if prev_ix + best_len > ring_buffer_mask
                || data[cur_ix_masked + best_len] != data[prev_ix + best_len]
            {
                continue;
            }
            let len =
                find_match_length_with_limit(&data[prev_ix..], &data[cur_ix_masked..], max_length);
            if len >= 3 || (len == 2 && i < 2) {
                let mut score = backward_reference_score_using_last_distance(len);
                if best_score < score {
                    if i != 0 {
                        score -= backward_reference_penalty_using_last_distance(i);
                    }
                    if best_score < score {
                        best_score = score;
                        best_len = len;
                        out.len = best_len;
                        out.distance = backward;
                        out.score = best_score;
                    }
                }
            }
        }

        if best_len < 3 {
            best_len = 3;
        }

        let tag = (hash & TAG_HASH_MASK) as u8;
        let num_key = self.num[key];
        let head = ((num_key as usize) + 1) & self.block_mask;
        let mut matches = get_matching_tag_mask(
            self.block_size / 16,
            tag,
            &self.tags.as_slice()[bucket_base..bucket_base + self.block_size],
            head,
        );
        let n = 65535u16.wrapping_sub(num_key);
        let block_has_unused_slots = u64::from(self.block_size > (n as usize));
        let mask = (block_has_unused_slots << (n & 63)).wrapping_sub(1);
        matches &= mask;

        let first4 = if self.is_64 {
            load_u32_le(&data[cur_ix_masked..])
        } else {
            0
        };
        let max_length_m4 = max_length.saturating_sub(4);

        while matches > 0 {
            let rb_index = (head + (matches.trailing_zeros() as usize)) & self.block_mask;
            matches &= matches - 1;
            let mut prev_ix = self.buckets[bucket_base + rb_index] as usize;
            let backward = cur_ix.wrapping_sub(prev_ix);
            if backward > max_backward {
                break;
            }
            prev_ix &= ring_buffer_mask;
            if cur_ix_masked + best_len > ring_buffer_mask {
                break;
            }
            if prev_ix + best_len > ring_buffer_mask
                || load_u32_le(&data[cur_ix_masked + best_len - 3..])
                    != load_u32_le(&data[prev_ix + best_len - 3..])
            {
                continue;
            }
            if self.is_64 {
                if first4 != load_u32_le(&data[prev_ix..]) {
                    continue;
                }
                let len = find_match_length_with_limit(
                    &data[prev_ix + 4..],
                    &data[cur_ix_masked + 4..],
                    max_length_m4,
                ) + 4;
                let score = backward_reference_score(len, backward);
                if best_score < score {
                    best_score = score;
                    best_len = len;
                    out.len = best_len;
                    out.distance = backward;
                    out.score = best_score;
                }
            } else {
                let len = find_match_length_with_limit(
                    &data[prev_ix..],
                    &data[cur_ix_masked..],
                    max_length,
                );
                if len >= 4 {
                    let score = backward_reference_score(len, backward);
                    if best_score < score {
                        best_score = score;
                        best_len = len;
                        out.len = best_len;
                        out.distance = backward;
                        out.score = best_score;
                    }
                }
            }
        }

        let store_slot = bucket_base + ((num_key as usize) & self.block_mask);
        self.buckets[store_slot] = cur_ix as u32;
        self.tags[store_slot] = tag;
        self.num[key] = num_key.wrapping_sub(1);

        if min_score == out.score {
            search_in_static_dictionary(
                dict_num_lookups,
                dict_num_matches,
                &data[cur_ix_masked..],
                max_length,
                dictionary_distance,
                max_distance,
                out,
                false,
            );
        }
    }
}

// ============================================================================
// HashForgetfulChain (H40, H41, H42)
// ============================================================================

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct ChainSlot {
    pub(crate) delta: u16,
    pub(crate) next: u16,
}

pub(crate) struct HashForgetfulChain {
    bucket_bits: u32,
    bucket_size: usize,
    num_banks: usize,
    bank_bits: u32,
    bank_size: usize,
    num_last_distances_to_check: usize,
    max_hops: usize,
    free_slot_idx: [u16; 512],
    addr: EncBuf<u32>,
    head: EncBuf<u16>,
    tiny_hash: EncBuf<u8>,
    banks: EncBuf<ChainSlot>,
}

impl HashForgetfulChain {
    fn new(
        m: &mut EncMemoryManager,
        params: &BrotliEncoderParams,
        bucket_bits: u32,
        num_banks: usize,
        bank_bits: u32,
        num_last_distances_to_check: usize,
    ) -> Self {
        let bucket_size = 1usize << bucket_bits;
        let bank_size = 1usize << bank_bits;
        let addr = m.alloc::<u32>(bucket_size);
        let head = m.alloc::<u16>(bucket_size);
        let tiny_hash = m.alloc::<u8>(65536);
        let banks = m.alloc::<ChainSlot>(num_banks * bank_size);
        let max_hops = (if params.quality > 6 { 7usize } else { 8usize }) << (params.quality - 4);
        Self {
            bucket_bits,
            bucket_size,
            num_banks,
            bank_bits,
            bank_size,
            num_last_distances_to_check,
            max_hops,
            free_slot_idx: [0; 512],
            addr,
            head,
            tiny_hash,
            banks,
        }
    }

    #[inline]
    fn hash_bytes(&self, data: &[u8]) -> usize {
        let h = load_u32_le(data).wrapping_mul(K_HASH_MUL_32);
        (h >> (32 - self.bucket_bits)) as usize
    }

    fn prepare(&mut self, one_shot: bool, input_size: usize, data: &[u8]) {
        let partial_prepare_threshold = self.bucket_size >> 6;
        if one_shot && input_size <= partial_prepare_threshold {
            for i in 0..input_size {
                let bucket = self.hash_bytes(&data[i..]);
                self.addr[bucket] = 0xCCCC_CCCC;
                self.head[bucket] = 0xCCCC;
            }
        } else {
            self.addr.as_mut_slice().fill(0xCCCC_CCCC);
            self.head.as_mut_slice().fill(0);
        }
        self.tiny_hash.as_mut_slice().fill(0);
        self.free_slot_idx[..self.num_banks].fill(0);
    }

    #[inline]
    fn store(&mut self, data: &[u8], mask: usize, ix: usize) {
        let key = self.hash_bytes(&data[ix & mask..]);
        let bank = key & (self.num_banks - 1);
        let idx = (self.free_slot_idx[bank] as usize) & (self.bank_size - 1);
        self.free_slot_idx[bank] = self.free_slot_idx[bank].wrapping_add(1);
        let mut delta = ix.wrapping_sub(self.addr[key] as usize);
        self.tiny_hash[(ix as u16) as usize] = key as u8;
        if delta > 0xFFFF {
            delta = 0xFFFF;
        }
        let bank_offset = (bank << self.bank_bits) + idx;
        self.banks[bank_offset] = ChainSlot {
            delta: delta as u16,
            next: self.head[key],
        };
        self.addr[key] = ix as u32;
        self.head[key] = idx as u16;
    }

    #[inline]
    fn store_range(&mut self, data: &[u8], mask: usize, ix_start: usize, ix_end: usize) {
        for i in ix_start..ix_end {
            self.store(data, mask, i);
        }
    }

    #[inline]
    fn stitch_to_previous_block(
        &mut self,
        num_bytes: usize,
        position: usize,
        ringbuffer: &[u8],
        ringbuffer_mask: usize,
    ) {
        if num_bytes >= 3 && position >= 3 {
            self.store(ringbuffer, ringbuffer_mask, position - 3);
            self.store(ringbuffer, ringbuffer_mask, position - 2);
            self.store(ringbuffer, ringbuffer_mask, position - 1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn find_longest_match(
        &mut self,
        dict_num_lookups: &mut usize,
        dict_num_matches: &mut usize,
        data: &[u8],
        ring_buffer_mask: usize,
        distance_cache: &[i32],
        cur_ix: usize,
        max_length: usize,
        max_backward: usize,
        dictionary_distance: usize,
        max_distance: usize,
        out: &mut HasherSearchResult,
    ) {
        let cur_ix_masked = cur_ix & ring_buffer_mask;
        let min_score = out.score;
        let mut best_score = out.score;
        let mut best_len = out.len;
        let key = self.hash_bytes(&data[cur_ix_masked..]);
        let tiny_hash = key as u8;
        out.len = 0;
        out.len_code_delta = 0;

        for (i, &dc) in distance_cache[..self.num_last_distances_to_check]
            .iter()
            .enumerate()
        {
            let backward = dc as isize as usize;
            let mut prev_ix = cur_ix.wrapping_sub(backward);
            if i > 0 && self.tiny_hash[(prev_ix as u16) as usize] != tiny_hash {
                continue;
            }
            if prev_ix >= cur_ix || backward > max_backward {
                continue;
            }
            prev_ix &= ring_buffer_mask;
            let len =
                find_match_length_with_limit(&data[prev_ix..], &data[cur_ix_masked..], max_length);
            if len >= 2 {
                let mut score = backward_reference_score_using_last_distance(len);
                if best_score < score {
                    if i != 0 {
                        score -= backward_reference_penalty_using_last_distance(i);
                    }
                    if best_score < score {
                        best_score = score;
                        best_len = len;
                        out.len = best_len;
                        out.distance = backward;
                        out.score = best_score;
                    }
                }
            }
        }

        if best_len < 3 {
            best_len = 3;
        }

        {
            let bank = key & (self.num_banks - 1);
            let bank_base = bank << self.bank_bits;
            let mut backward = 0usize;
            let mut hops = self.max_hops;
            let mut delta = cur_ix.wrapping_sub(self.addr[key] as usize);
            let mut slot = self.head[key] as usize;
            while hops > 0 {
                hops -= 1;
                let last = slot;
                backward = backward.wrapping_add(delta);
                if backward > max_backward {
                    break;
                }
                let prev_ix = cur_ix.wrapping_sub(backward) & ring_buffer_mask;
                let s = self.banks[bank_base + last];
                slot = s.next as usize;
                delta = s.delta as usize;
                if cur_ix_masked + best_len > ring_buffer_mask
                    || prev_ix + best_len > ring_buffer_mask
                    || load_u32_le(&data[cur_ix_masked + best_len - 3..])
                        != load_u32_le(&data[prev_ix + best_len - 3..])
                {
                    continue;
                }
                let len = find_match_length_with_limit(
                    &data[prev_ix..],
                    &data[cur_ix_masked..],
                    max_length,
                );
                if len >= 4 {
                    let score = backward_reference_score(len, backward);
                    if best_score < score {
                        best_score = score;
                        best_len = len;
                        out.len = best_len;
                        out.distance = backward;
                        out.score = best_score;
                    }
                }
            }
            self.store(data, ring_buffer_mask, cur_ix);
        }

        if out.score == min_score {
            search_in_static_dictionary(
                dict_num_lookups,
                dict_num_matches,
                &data[cur_ix_masked..],
                max_length,
                dictionary_distance,
                max_distance,
                out,
                false,
            );
        }
    }
}

// ============================================================================
// HashToBinaryTree (H10)
// ============================================================================

const H10_BUCKET_BITS: u32 = 17;
const H10_BUCKET_SIZE: usize = 1 << H10_BUCKET_BITS;
const H10_MAX_TREE_SEARCH_DEPTH: usize = 64;
const H10_MAX_TREE_COMP_LENGTH: usize = 128;

pub(crate) struct HashToBinaryTree {
    window_mask: usize,
    invalid_pos: u32,
    buckets: EncBuf<u32>,
    forest: EncBuf<u32>,
}

impl HashToBinaryTree {
    fn new(
        m: &mut EncMemoryManager,
        params: &BrotliEncoderParams,
        one_shot: bool,
        input_size: usize,
    ) -> Self {
        let mut num_nodes = 1usize << params.lgwin;
        if one_shot && input_size < num_nodes {
            num_nodes = input_size;
        }
        let buckets = m.alloc::<u32>(H10_BUCKET_SIZE);
        let forest = m.alloc::<u32>(2 * num_nodes);
        let window_mask = (1usize << params.lgwin) - 1;
        let invalid_pos = 0u32.wrapping_sub(window_mask as u32);
        Self {
            window_mask,
            invalid_pos,
            buckets,
            forest,
        }
    }

    #[inline]
    pub(crate) const fn hash_type_length() -> usize {
        4
    }

    #[inline]
    pub(crate) const fn store_lookahead() -> usize {
        H10_MAX_TREE_COMP_LENGTH
    }

    #[inline]
    fn hash_bytes(data: &[u8]) -> usize {
        let h = load_u32_le(data).wrapping_mul(K_HASH_MUL_32);
        (h >> (32 - H10_BUCKET_BITS)) as usize
    }

    fn prepare(&mut self) {
        self.buckets.as_mut_slice().fill(self.invalid_pos);
    }

    #[inline]
    fn left_child_index(&self, pos: usize) -> usize {
        2 * (pos & self.window_mask)
    }

    #[inline]
    fn right_child_index(&self, pos: usize) -> usize {
        2 * (pos & self.window_mask) + 1
    }

    #[allow(clippy::too_many_arguments)]
    fn store_and_find_matches(
        &mut self,
        data: &[u8],
        cur_ix: usize,
        ring_buffer_mask: usize,
        max_length: usize,
        max_backward: usize,
        mut best_len: Option<&mut usize>,
        mut matches: Option<&mut [BackwardMatch]>,
    ) -> usize {
        let cur_ix_masked = cur_ix & ring_buffer_mask;
        let max_comp_len = max_length.min(H10_MAX_TREE_COMP_LENGTH);
        let should_reroot_tree = max_length >= H10_MAX_TREE_COMP_LENGTH;
        let key = Self::hash_bytes(&data[cur_ix_masked..]);
        let mut prev_ix = self.buckets[key] as usize;
        let mut node_left = self.left_child_index(cur_ix);
        let mut node_right = self.right_child_index(cur_ix);
        let mut best_len_left = 0usize;
        let mut best_len_right = 0usize;
        let mut num_written = 0usize;

        if should_reroot_tree {
            self.buckets[key] = cur_ix as u32;
        }

        let mut depth_remaining = H10_MAX_TREE_SEARCH_DEPTH;
        loop {
            let backward = cur_ix.wrapping_sub(prev_ix);
            let prev_ix_masked = prev_ix & ring_buffer_mask;
            if backward == 0 || backward > max_backward || depth_remaining == 0 {
                if should_reroot_tree {
                    self.forest[node_left] = self.invalid_pos;
                    self.forest[node_right] = self.invalid_pos;
                }
                break;
            }
            let cur_len = best_len_left.min(best_len_right);
            let len = cur_len
                + find_match_length_with_limit(
                    &data[cur_ix_masked + cur_len..],
                    &data[prev_ix_masked + cur_len..],
                    max_length - cur_len,
                );
            if let (Some(bl), Some(out_matches)) = (best_len.as_deref_mut(), matches.as_deref_mut())
                && len > *bl
            {
                *bl = len;
                out_matches[num_written] = BackwardMatch::new(backward, len);
                num_written += 1;
            }
            if len >= max_comp_len {
                if should_reroot_tree {
                    let lc = self.left_child_index(prev_ix);
                    let rc = self.right_child_index(prev_ix);
                    self.forest[node_left] = self.forest[lc];
                    self.forest[node_right] = self.forest[rc];
                }
                break;
            }
            if data[cur_ix_masked + len] > data[prev_ix_masked + len] {
                best_len_left = len;
                if should_reroot_tree {
                    self.forest[node_left] = prev_ix as u32;
                }
                node_left = self.right_child_index(prev_ix);
                prev_ix = self.forest[node_left] as usize;
            } else {
                best_len_right = len;
                if should_reroot_tree {
                    self.forest[node_right] = prev_ix as u32;
                }
                node_right = self.left_child_index(prev_ix);
                prev_ix = self.forest[node_right] as usize;
            }
            depth_remaining -= 1;
        }
        num_written
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn find_all_matches(
        &mut self,
        data: &[u8],
        ring_buffer_mask: usize,
        cur_ix: usize,
        max_length: usize,
        max_backward: usize,
        dictionary_distance: usize,
        params: &BrotliEncoderParams,
        matches: &mut [BackwardMatch],
    ) -> usize {
        let mut count = 0usize;
        let cur_ix_masked = cur_ix & ring_buffer_mask;
        let mut best_len = 1usize;
        let short_match_max_backward = if params.quality != HQ_ZOPFLIFICATION_QUALITY {
            16
        } else {
            64
        };
        let stop = cur_ix.saturating_sub(short_match_max_backward);
        let mut i = cur_ix.wrapping_sub(1);
        while i > stop && best_len <= 2 && cur_ix > 0 {
            let mut prev_ix = i;
            let backward = cur_ix - prev_ix;
            if backward > max_backward {
                break;
            }
            prev_ix &= ring_buffer_mask;
            if data[cur_ix_masked] == data[prev_ix] && data[cur_ix_masked + 1] == data[prev_ix + 1]
            {
                let len = find_match_length_with_limit(
                    &data[prev_ix..],
                    &data[cur_ix_masked..],
                    max_length,
                );
                if len > best_len {
                    best_len = len;
                    matches[count] = BackwardMatch::new(backward, len);
                    count += 1;
                }
            }
            i -= 1;
        }
        if best_len < max_length {
            let added = self.store_and_find_matches(
                data,
                cur_ix,
                ring_buffer_mask,
                max_length,
                max_backward,
                Some(&mut best_len),
                Some(&mut matches[count..]),
            );
            count += added;
        }
        let mut dict_matches = [K_INVALID_MATCH; BROTLI_MAX_STATIC_DICTIONARY_MATCH_LEN + 1];
        let minlen = 4usize.max(best_len + 1);
        if find_all_static_dictionary_matches(
            &data[cur_ix_masked..],
            minlen,
            max_length,
            &mut dict_matches,
        ) {
            let maxlen = BROTLI_MAX_STATIC_DICTIONARY_MATCH_LEN.min(max_length);
            for (l, &dict_id) in dict_matches
                .iter()
                .enumerate()
                .take(maxlen + 1)
                .skip(minlen)
            {
                if dict_id < K_INVALID_MATCH {
                    let distance = dictionary_distance + ((dict_id >> 5) as usize) + 1;
                    if distance <= params.dist.max_distance {
                        matches[count] =
                            BackwardMatch::new_dictionary(distance, l, (dict_id & 31) as usize);
                        count += 1;
                    }
                }
            }
        }
        count
    }

    #[inline]
    fn store(&mut self, data: &[u8], mask: usize, ix: usize) {
        let max_backward = self.window_mask - BROTLI_WINDOW_GAP + 1;
        self.store_and_find_matches(
            data,
            ix,
            mask,
            H10_MAX_TREE_COMP_LENGTH,
            max_backward,
            None,
            None,
        );
    }

    #[inline]
    pub(crate) fn store_range(&mut self, data: &[u8], mask: usize, ix_start: usize, ix_end: usize) {
        let mut i = ix_start;
        let mut j = ix_start;
        if ix_start + 63 <= ix_end {
            i = ix_end - 63;
        }
        if ix_start + 512 <= i {
            while j < i {
                self.store(data, mask, j);
                j += 8;
            }
        }
        while i < ix_end {
            self.store(data, mask, i);
            i += 1;
        }
    }

    fn stitch_to_previous_block(
        &mut self,
        num_bytes: usize,
        position: usize,
        ringbuffer: &[u8],
        ringbuffer_mask: usize,
    ) {
        if num_bytes >= 3 && position >= H10_MAX_TREE_COMP_LENGTH {
            let i_start = position - H10_MAX_TREE_COMP_LENGTH + 1;
            let i_end = position.min(i_start + num_bytes);
            for i in i_start..i_end {
                let max_backward = self.window_mask - (BROTLI_WINDOW_GAP - 1).max(position - i);
                self.store_and_find_matches(
                    ringbuffer,
                    i,
                    ringbuffer_mask,
                    H10_MAX_TREE_COMP_LENGTH,
                    max_backward,
                    None,
                    None,
                );
            }
        }
    }
}

// ============================================================================
// HashRolling (HROLLING_FAST, HROLLING)
// ============================================================================

const ROLLING_CHUNK_LEN: usize = 32;
const ROLLING_NUM_BUCKETS: usize = 16_777_216;
const ROLLING_MASK: u32 = ((ROLLING_NUM_BUCKETS as u32) * 64) - 1;
const ROLLING_MUL_32: u32 = 69069;
const ROLLING_INVALID_POS: u32 = 0xFFFF_FFFF;

pub(crate) struct HashRolling {
    jump: usize,
    state: u32,
    next_ix: usize,
    factor: u32,
    factor_remove: u32,
    table: EncBuf<u32>,
}

impl HashRolling {
    fn new(m: &mut EncMemoryManager, jump: usize) -> Self {
        let mut factor_remove = 1u32;
        let mut i = 0usize;
        while i < ROLLING_CHUNK_LEN {
            factor_remove = factor_remove.wrapping_mul(ROLLING_MUL_32);
            i += jump;
        }
        let mut table = m.alloc::<u32>(ROLLING_NUM_BUCKETS);
        if !m.is_oom() {
            table.as_mut_slice().fill(ROLLING_INVALID_POS);
        }
        Self {
            jump,
            state: 0,
            next_ix: 0,
            factor: ROLLING_MUL_32,
            factor_remove,
            table,
        }
    }

    #[inline]
    fn hash_byte(byte: u8) -> u32 {
        u32::from(byte) + 1
    }

    fn prepare(&mut self, input_size: usize, data: &[u8]) {
        if input_size < ROLLING_CHUNK_LEN {
            return;
        }
        self.state = 0;
        let mut i = 0usize;
        while i < ROLLING_CHUNK_LEN {
            self.state = self
                .factor
                .wrapping_mul(self.state)
                .wrapping_add(Self::hash_byte(data[i]));
            i += self.jump;
        }
    }

    fn stitch_to_previous_block(
        &mut self,
        num_bytes: usize,
        mut position: usize,
        ringbuffer: &[u8],
        ring_buffer_mask: usize,
    ) {
        let mut available = num_bytes;
        if (position & (self.jump - 1)) != 0 {
            let diff = self.jump - (position & (self.jump - 1));
            available = available.saturating_sub(diff);
            position += diff;
        }
        let position_masked = position & ring_buffer_mask;
        if available > ring_buffer_mask - position_masked {
            available = ring_buffer_mask - position_masked;
        }
        self.prepare(available, &ringbuffer[position_masked..]);
        self.next_ix = position;
    }

    #[allow(clippy::too_many_arguments)]
    fn find_longest_match(
        &mut self,
        data: &[u8],
        ring_buffer_mask: usize,
        cur_ix: usize,
        max_length: usize,
        max_backward: usize,
        out: &mut HasherSearchResult,
    ) {
        let cur_ix_masked = cur_ix & ring_buffer_mask;
        if (cur_ix & (self.jump - 1)) != 0 || max_length < ROLLING_CHUNK_LEN {
            return;
        }
        let mut pos = self.next_ix;
        while pos <= cur_ix {
            let code = (self.state & ROLLING_MASK) as usize;
            let rem = data[pos & ring_buffer_mask];
            let add = data[(pos + ROLLING_CHUNK_LEN) & ring_buffer_mask];
            self.state = self
                .factor
                .wrapping_mul(self.state)
                .wrapping_add(Self::hash_byte(add))
                .wrapping_sub(self.factor_remove.wrapping_mul(Self::hash_byte(rem)));

            if code < ROLLING_NUM_BUCKETS {
                let found_ix = self.table[code];
                self.table[code] = pos as u32;
                if pos == cur_ix && found_ix != ROLLING_INVALID_POS {
                    let backward = (cur_ix as u32).wrapping_sub(found_ix) as usize;
                    if backward <= max_backward {
                        let found_ix_masked = (found_ix as usize) & ring_buffer_mask;
                        let len = find_match_length_with_limit(
                            &data[found_ix_masked..],
                            &data[cur_ix_masked..],
                            max_length,
                        );
                        if len >= 4 && len > out.len {
                            let score = backward_reference_score(len, backward);
                            if score > out.score {
                                out.len = len;
                                out.distance = backward;
                                out.score = score;
                                out.len_code_delta = 0;
                            }
                        }
                    }
                }
            }
            pos += self.jump;
        }
        self.next_ix = cur_ix + self.jump;
    }
}

// ============================================================================
// Unified Hasher wrapper
// ============================================================================

#[allow(clippy::large_enum_variant)]
pub(crate) enum HasherImpl {
    Uninitialized,
    Quickly(HashLongestMatchQuickly),
    Longest(HashLongestMatch),
    LongestSimd(HashLongestMatchSimd),
    ForgetfulChain(HashForgetfulChain),
    BinaryTree(HashToBinaryTree),
    CompositeQuickly(HashLongestMatchQuickly, HashRolling),
    CompositeLongest(HashLongestMatch, HashRolling),
}

pub(crate) struct Hasher {
    pub(crate) is_setup: bool,
    pub(crate) is_prepared: bool,
    pub(crate) dict_num_lookups: usize,
    pub(crate) dict_num_matches: usize,
    pub(crate) params: BrotliHasherParams,
    pub(crate) inner: HasherImpl,
}

impl Hasher {
    pub(crate) fn new() -> Self {
        Self {
            is_setup: false,
            is_prepared: false,
            dict_num_lookups: 0,
            dict_num_matches: 0,
            params: BrotliHasherParams::default(),
            inner: HasherImpl::Uninitialized,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn destroy(&mut self) {
        self.inner = HasherImpl::Uninitialized;
        self.is_setup = false;
        self.is_prepared = false;
    }

    #[inline]
    pub(crate) fn reset(&mut self) {
        self.is_prepared = false;
    }

    #[inline]
    pub(crate) fn hash_type_length(&self) -> usize {
        match &self.inner {
            HasherImpl::Quickly(_) | HasherImpl::CompositeQuickly(_, _) => 8,
            HasherImpl::Longest(h) | HasherImpl::CompositeLongest(h, _) => h.hash_type_length(),
            HasherImpl::LongestSimd(h) => h.hash_type_length(),
            HasherImpl::ForgetfulChain(_) | HasherImpl::BinaryTree(_) => 4,
            HasherImpl::Uninitialized => 4,
        }
    }

    #[inline]
    pub(crate) fn store_lookahead(&self) -> usize {
        match &self.inner {
            HasherImpl::Quickly(_) | HasherImpl::CompositeQuickly(_, _) => 8,
            HasherImpl::Longest(h) | HasherImpl::CompositeLongest(h, _) => h.hash_type_length(),
            HasherImpl::LongestSimd(h) => h.hash_type_length(),
            HasherImpl::ForgetfulChain(_) => 4,
            HasherImpl::BinaryTree(_) => HashToBinaryTree::store_lookahead(),
            HasherImpl::Uninitialized => 4,
        }
    }

    #[inline]
    pub(crate) fn prepare_distance_cache(&self, distance_cache: &mut [i32]) {
        match &self.inner {
            HasherImpl::Longest(h) | HasherImpl::CompositeLongest(h, _) => {
                prepare_distance_cache(distance_cache, h.num_last_distances_to_check);
            }
            HasherImpl::LongestSimd(h) => {
                prepare_distance_cache(distance_cache, h.num_last_distances_to_check);
            }
            HasherImpl::ForgetfulChain(h) => {
                prepare_distance_cache(distance_cache, h.num_last_distances_to_check as i32);
            }
            _ => {}
        }
    }

    #[inline]
    pub(crate) fn store(&mut self, data: &[u8], mask: usize, ix: usize) {
        match &mut self.inner {
            HasherImpl::Quickly(h) | HasherImpl::CompositeQuickly(h, _) => h.store(data, mask, ix),
            HasherImpl::Longest(h) | HasherImpl::CompositeLongest(h, _) => h.store(data, mask, ix),
            HasherImpl::LongestSimd(h) => h.store(data, mask, ix),
            HasherImpl::ForgetfulChain(h) => h.store(data, mask, ix),
            HasherImpl::BinaryTree(h) => h.store(data, mask, ix),
            HasherImpl::Uninitialized => {}
        }
    }

    #[inline]
    pub(crate) fn store_range(&mut self, data: &[u8], mask: usize, ix_start: usize, ix_end: usize) {
        match &mut self.inner {
            HasherImpl::Quickly(h) | HasherImpl::CompositeQuickly(h, _) => {
                h.store_range(data, mask, ix_start, ix_end)
            }
            HasherImpl::Longest(h) | HasherImpl::CompositeLongest(h, _) => {
                h.store_range(data, mask, ix_start, ix_end)
            }
            HasherImpl::LongestSimd(h) => h.store_range(data, mask, ix_start, ix_end),
            HasherImpl::ForgetfulChain(h) => h.store_range(data, mask, ix_start, ix_end),
            HasherImpl::BinaryTree(h) => h.store_range(data, mask, ix_start, ix_end),
            HasherImpl::Uninitialized => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(crate) fn find_longest_match(
        &mut self,
        data: &[u8],
        ring_buffer_mask: usize,
        distance_cache: &[i32],
        cur_ix: usize,
        max_length: usize,
        max_backward: usize,
        dictionary_distance: usize,
        max_distance: usize,
        out: &mut HasherSearchResult,
    ) {
        match &mut self.inner {
            HasherImpl::Quickly(h) => h.find_longest_match(
                &mut self.dict_num_lookups,
                &mut self.dict_num_matches,
                data,
                ring_buffer_mask,
                distance_cache,
                cur_ix,
                max_length,
                max_backward,
                dictionary_distance,
                max_distance,
                out,
            ),
            HasherImpl::Longest(h) => h.find_longest_match(
                &mut self.dict_num_lookups,
                &mut self.dict_num_matches,
                data,
                ring_buffer_mask,
                distance_cache,
                cur_ix,
                max_length,
                max_backward,
                dictionary_distance,
                max_distance,
                out,
            ),
            HasherImpl::LongestSimd(h) => h.find_longest_match(
                &mut self.dict_num_lookups,
                &mut self.dict_num_matches,
                data,
                ring_buffer_mask,
                distance_cache,
                cur_ix,
                max_length,
                max_backward,
                dictionary_distance,
                max_distance,
                out,
            ),
            HasherImpl::ForgetfulChain(h) => h.find_longest_match(
                &mut self.dict_num_lookups,
                &mut self.dict_num_matches,
                data,
                ring_buffer_mask,
                distance_cache,
                cur_ix,
                max_length,
                max_backward,
                dictionary_distance,
                max_distance,
                out,
            ),
            HasherImpl::CompositeQuickly(ha, hb) => {
                ha.find_longest_match(
                    &mut self.dict_num_lookups,
                    &mut self.dict_num_matches,
                    data,
                    ring_buffer_mask,
                    distance_cache,
                    cur_ix,
                    max_length,
                    max_backward,
                    dictionary_distance,
                    max_distance,
                    out,
                );
                hb.find_longest_match(
                    data,
                    ring_buffer_mask,
                    cur_ix,
                    max_length,
                    max_backward,
                    out,
                );
            }
            HasherImpl::CompositeLongest(ha, hb) => {
                ha.find_longest_match(
                    &mut self.dict_num_lookups,
                    &mut self.dict_num_matches,
                    data,
                    ring_buffer_mask,
                    distance_cache,
                    cur_ix,
                    max_length,
                    max_backward,
                    dictionary_distance,
                    max_distance,
                    out,
                );
                hb.find_longest_match(
                    data,
                    ring_buffer_mask,
                    cur_ix,
                    max_length,
                    max_backward,
                    out,
                );
            }
            HasherImpl::BinaryTree(_) | HasherImpl::Uninitialized => {}
        }
    }

    pub(crate) fn as_h10_mut(&mut self) -> &mut HashToBinaryTree {
        match &mut self.inner {
            HasherImpl::BinaryTree(h) => h,
            _ => unreachable!("H10 hasher required for Zopfli"),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn setup(
        &mut self,
        m: &mut EncMemoryManager,
        params: &mut BrotliEncoderParams,
        data: &[u8],
        position: usize,
        input_size: usize,
        is_last: bool,
    ) {
        let one_shot = position == 0 && is_last;
        if !self.is_setup {
            let mut hparams = params.hasher;
            choose_hasher(params, &mut hparams);
            params.hasher = hparams;
            self.params = params.hasher;
            self.dict_num_lookups = 0;
            self.dict_num_matches = 0;
            self.inner = match self.params.hasher_type {
                2 => HasherImpl::Quickly(HashLongestMatchQuickly::new(m, 16, 0, 5, true)),
                3 => HasherImpl::Quickly(HashLongestMatchQuickly::new(m, 16, 1, 5, false)),
                4 => HasherImpl::Quickly(HashLongestMatchQuickly::new(m, 17, 2, 5, true)),
                54 => HasherImpl::Quickly(HashLongestMatchQuickly::new(m, 20, 2, 7, false)),
                5 => HasherImpl::Longest(HashLongestMatch::new(m, &self.params, false)),
                6 => HasherImpl::Longest(HashLongestMatch::new(m, &self.params, true)),
                58 => HasherImpl::LongestSimd(HashLongestMatchSimd::new(m, &self.params, false)),
                68 => HasherImpl::LongestSimd(HashLongestMatchSimd::new(m, &self.params, true)),
                40 => HasherImpl::ForgetfulChain(HashForgetfulChain::new(m, params, 15, 1, 16, 4)),
                41 => HasherImpl::ForgetfulChain(HashForgetfulChain::new(m, params, 15, 1, 16, 10)),
                42 => {
                    HasherImpl::ForgetfulChain(HashForgetfulChain::new(m, params, 15, 512, 9, 16))
                }
                10 => {
                    HasherImpl::BinaryTree(HashToBinaryTree::new(m, params, one_shot, input_size))
                }
                35 => {
                    let ha = HashLongestMatchQuickly::new(m, 16, 1, 5, false);
                    let hb = HashRolling::new(m, 4);
                    HasherImpl::CompositeQuickly(ha, hb)
                }
                55 => {
                    let ha = HashLongestMatchQuickly::new(m, 20, 2, 7, false);
                    let hb = HashRolling::new(m, 4);
                    HasherImpl::CompositeQuickly(ha, hb)
                }
                65 => {
                    let ha = HashLongestMatch::new(m, &self.params, true);
                    let hb = HashRolling::new(m, 1);
                    HasherImpl::CompositeLongest(ha, hb)
                }
                _ => HasherImpl::Uninitialized,
            };
            if m.is_oom() {
                self.inner = HasherImpl::Uninitialized;
                return;
            }
            self.reset();
            self.is_setup = true;
        }

        if !self.is_prepared {
            match &mut self.inner {
                HasherImpl::Quickly(h) => h.prepare(one_shot, input_size, data),
                HasherImpl::Longest(h) => h.prepare(one_shot, input_size, data),
                HasherImpl::LongestSimd(h) => h.prepare(one_shot, input_size, data),
                HasherImpl::ForgetfulChain(h) => h.prepare(one_shot, input_size, data),
                HasherImpl::BinaryTree(h) => h.prepare(),
                HasherImpl::CompositeQuickly(ha, hb) => {
                    ha.prepare(one_shot, input_size, data);
                    hb.prepare(input_size, data);
                }
                HasherImpl::CompositeLongest(ha, hb) => {
                    ha.prepare(one_shot, input_size, data);
                    hb.prepare(input_size, data);
                }
                HasherImpl::Uninitialized => {}
            }
            self.is_prepared = true;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn init_or_stitch_to_previous_block(
        &mut self,
        m: &mut EncMemoryManager,
        data: &[u8],
        mask: usize,
        params: &mut BrotliEncoderParams,
        position: usize,
        input_size: usize,
        is_last: bool,
    ) {
        self.setup(m, params, data, position, input_size, is_last);
        if m.is_oom() {
            return;
        }
        match &mut self.inner {
            HasherImpl::Quickly(h) => h.stitch_to_previous_block(input_size, position, data, mask),
            HasherImpl::Longest(h) => h.stitch_to_previous_block(input_size, position, data, mask),
            HasherImpl::LongestSimd(h) => {
                h.stitch_to_previous_block(input_size, position, data, mask)
            }
            HasherImpl::ForgetfulChain(h) => {
                h.stitch_to_previous_block(input_size, position, data, mask)
            }
            HasherImpl::BinaryTree(h) => {
                h.stitch_to_previous_block(input_size, position, data, mask)
            }
            HasherImpl::CompositeQuickly(ha, hb) => {
                ha.stitch_to_previous_block(input_size, position, data, mask);
                hb.stitch_to_previous_block(input_size, position, data, mask);
            }
            HasherImpl::CompositeLongest(ha, hb) => {
                ha.stitch_to_previous_block(input_size, position, data, mask);
                hb.stitch_to_previous_block(input_size, position, data, mask);
            }
            HasherImpl::Uninitialized => {}
        }
    }
}
