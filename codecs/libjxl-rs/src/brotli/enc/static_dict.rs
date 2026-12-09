// Copyright 2013, 2015, 2025 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/hash_base.h,
// c/enc/find_match_length.h, c/enc/dictionary_hash.{h,c},
// c/enc/static_dict_lut.{h,c}, and c/enc/static_dict.{h,c}.

#![forbid(unsafe_code)]

use super::super::dictionary::{
    BROTLI_MAX_DICTIONARY_WORD_LENGTH, BROTLI_MIN_DICTIONARY_WORD_LENGTH, BrotliDictionary,
    brotli_get_dictionary,
};
use super::dictionary_hash_frozen::K_DICTIONARY_HASH_FROZEN_IDX;
use std::sync::OnceLock;

pub(crate) const K_HASH_MUL_32: u32 = 0x1E35_A7BD;
pub(crate) const K_HASH_MUL_64: u64 = (0x1FE3_5A7Bu64 << 32) | 0xD357_9BD3u64;

pub(crate) const BROTLI_ENC_NUM_HASH_BUCKETS: usize = 32768;
pub(crate) const BROTLI_ENC_STATIC_DICT_LUT_NUM_BUCKETS: usize = 32768;
pub(crate) const BROTLI_ENC_STATIC_DICT_LUT_NUM_ITEMS: usize = 31705;

pub(crate) const BROTLI_MAX_STATIC_DICTIONARY_MATCH_LEN: usize = 37;
pub(crate) const K_INVALID_MATCH: u32 = 0x0FFF_FFFF;

pub(crate) const K_CUTOFF_TRANSFORMS_COUNT: u32 = 10;
pub(crate) const K_CUTOFF_TRANSFORMS: u64 = (0x071B_520Au64 << 32) | 0xDA2D_3200u64;

const BROTLI_TRANSFORM_IDENTITY: u8 = 0;
const BROTLI_TRANSFORM_UPPERCASE_FIRST: u8 = 10;
const BROTLI_TRANSFORM_UPPERCASE_ALL: u8 = 11;

#[inline]
pub(crate) fn load_u32_le(data: &[u8]) -> u32 {
    u32::from_le_bytes([data[0], data[1], data[2], data[3]])
}

#[inline]
pub(crate) fn load_u64_le(data: &[u8]) -> u64 {
    u64::from_le_bytes([
        data[0], data[1], data[2], data[3], data[4], data[5], data[6], data[7],
    ])
}

#[inline]
pub(crate) fn hash14(data: &[u8]) -> u32 {
    let h = load_u32_le(data).wrapping_mul(K_HASH_MUL_32);
    h >> (32 - 14)
}

#[inline]
pub(crate) fn hash15(data: &[u8]) -> u32 {
    let h = load_u32_le(data).wrapping_mul(K_HASH_MUL_32);
    h >> (32 - 15)
}

/// Safe, portable equivalent of `FindMatchLengthWithLimit` in `c/enc/find_match_length.h`.
#[inline]
pub(crate) fn find_match_length_with_limit(s1: &[u8], s2: &[u8], limit: usize) -> usize {
    let mut matched = 0usize;
    let mut rem = limit;
    while rem >= 8 {
        let a = load_u64_le(&s1[matched..]);
        let b = load_u64_le(&s2[matched..]);
        let x = a ^ b;
        if x != 0 {
            return matched + ((x.trailing_zeros() as usize) >> 3);
        }
        matched += 8;
        rem -= 8;
    }
    while rem > 0 && s1[matched] == s2[matched] {
        matched += 1;
        rem -= 1;
    }
    matched
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(C)]
pub(crate) struct DictWord {
    /// Highest bit (`0x80`) indicates end of bucket.
    pub(crate) len: u8,
    pub(crate) transform: u8,
    pub(crate) idx: u16,
}

pub(crate) struct StaticEncoderTables {
    pub(crate) hash_words: Vec<u16>,
    pub(crate) hash_lengths: Vec<u8>,
    pub(crate) dict_buckets: Vec<u16>,
    pub(crate) dict_words: Vec<DictWord>,
}

static STATIC_ENCODER_TABLES: OnceLock<StaticEncoderTables> = OnceLock::new();

fn build_dictionary_hash(dict: &BrotliDictionary<'_>) -> (Vec<u16>, Vec<u8>) {
    let mut words = vec![0u16; BROTLI_ENC_NUM_HASH_BUCKETS];
    let mut lengths = vec![0u8; BROTLI_ENC_NUM_HASH_BUCKETS];
    let mut global_idx = 0usize;

    let mut len = BROTLI_MAX_DICTIONARY_WORD_LENGTH;
    while len >= BROTLI_MIN_DICTIONARY_WORD_LENGTH {
        let length_lt_8 = usize::from(len < 8);
        let n = 1usize << dict.size_bits_by_length[len];
        let base_offset = dict.offsets_by_length[len] as usize;
        for i in 0..n {
            let j = n - 1 - i;
            let word = &dict.data[base_offset + len * j..];
            let key = hash14(word) as usize;
            let idx = (key << 1) + length_lt_8;
            if (lengths[idx] & 0x80) == 0 {
                let is_final =
                    (K_DICTIONARY_HASH_FROZEN_IDX[global_idx / 8] & (1u8 << (global_idx % 8))) != 0;
                words[idx] = j as u16;
                lengths[idx] = (len as u8) + if is_final { 0x80 } else { 0 };
            }
            global_idx += 1;
        }
        len -= 1;
    }
    for l in &mut lengths {
        *l &= 0x7F;
    }
    (words, lengths)
}

fn build_static_dictionary_lut(dict: &BrotliDictionary<'_>) -> (Vec<u16>, Vec<DictWord>) {
    let mut slots = vec![DictWord::default(); BROTLI_ENC_STATIC_DICT_LUT_NUM_ITEMS];
    let mut heads = vec![0u16; BROTLI_ENC_STATIC_DICT_LUT_NUM_BUCKETS];
    let mut counts = vec![0u16; BROTLI_ENC_STATIC_DICT_LUT_NUM_BUCKETS];
    let mut prev = vec![0u16; BROTLI_ENC_STATIC_DICT_LUT_NUM_ITEMS];
    let mut next_slot = 0usize;
    let mut transformed_word = [0u8; 24];
    let mut transformed_other_word = [0u8; 24];

    for l in 4..=24usize {
        let n = 1usize << dict.size_bits_by_length[l];
        let base = dict.offsets_by_length[l] as usize;
        let dict_words = &dict.data[base..];

        for i in 0..n {
            let dict_word = &dict_words[l * i..l * i + l];
            let key = hash15(dict_word) as usize;
            slots[next_slot] = DictWord {
                len: l as u8,
                transform: BROTLI_TRANSFORM_IDENTITY,
                idx: i as u16,
            };
            prev[next_slot] = heads[key];
            heads[key] = next_slot as u16;
            counts[key] += 1;
            next_slot += 1;
        }

        for i in 0..n {
            let dict_word = &dict_words[l * i..l * i + l];
            if !dict_word[0].is_ascii_lowercase() {
                continue;
            }
            transformed_word[..l].copy_from_slice(dict_word);
            transformed_word[0] -= 32;
            let key = hash15(&transformed_word[..l]) as usize;
            let prefix = load_u32_le(&transformed_word[..4]) & !0x2020_2020u32;
            let mut found = false;
            let mut curr = heads[key] as usize;
            while curr != 0 {
                if (slots[curr].len as usize) != l {
                    break;
                }
                let other_start = l * (slots[curr].idx as usize);
                let other_word = &dict_words[other_start..other_start + l];
                let other_prefix = load_u32_le(&other_word[..4]) & !0x2020_2020u32;
                if prefix == other_prefix && transformed_word[..l] == other_word[..l] {
                    found = true;
                    break;
                }
                curr = prev[curr] as usize;
            }
            if found {
                continue;
            }
            slots[next_slot] = DictWord {
                len: l as u8,
                transform: BROTLI_TRANSFORM_UPPERCASE_FIRST,
                idx: i as u16,
            };
            prev[next_slot] = heads[key];
            heads[key] = next_slot as u16;
            counts[key] += 1;
            next_slot += 1;
        }

        for i in 0..n {
            let dict_word = &dict_words[l * i..l * i + l];
            let mut is_ascii = true;
            let mut has_lower = false;
            for (k, &b) in dict_word.iter().enumerate() {
                if b >= 128 {
                    is_ascii = false;
                }
                if k > 0 && b.is_ascii_lowercase() {
                    has_lower = true;
                }
            }
            if !is_ascii || !has_lower {
                continue;
            }
            transformed_word[..l].copy_from_slice(dict_word);
            let prefix = load_u32_le(&transformed_word[..4]) & !0x2020_2020u32;
            for b in &mut transformed_word[..l] {
                if b.is_ascii_lowercase() {
                    *b -= 32;
                }
            }
            let key = hash15(&transformed_word[..l]) as usize;
            let mut found = false;
            let mut curr = heads[key] as usize;
            while curr != 0 {
                if (slots[curr].len as usize) != l {
                    break;
                }
                let other_start = l * (slots[curr].idx as usize);
                let other_word = &dict_words[other_start..other_start + l];
                let other_prefix = load_u32_le(&other_word[..4]) & !0x2020_2020u32;
                if prefix == other_prefix {
                    if slots[curr].transform == BROTLI_TRANSFORM_IDENTITY {
                        if transformed_word[..l] == other_word[..l] {
                            found = true;
                            break;
                        }
                    } else if slots[curr].transform == BROTLI_TRANSFORM_UPPERCASE_FIRST {
                        if transformed_word[0] == other_word[0].wrapping_sub(32)
                            && transformed_word[1..l] == other_word[1..l]
                        {
                            found = true;
                            break;
                        }
                    } else {
                        for k in 0..l {
                            transformed_other_word[k] = if other_word[k].is_ascii_lowercase() {
                                other_word[k] - 32
                            } else {
                                other_word[k]
                            };
                        }
                        if transformed_word[..l] == transformed_other_word[..l] {
                            found = true;
                            break;
                        }
                    }
                }
                curr = prev[curr] as usize;
            }
            if found {
                continue;
            }
            slots[next_slot] = DictWord {
                len: l as u8,
                transform: BROTLI_TRANSFORM_UPPERCASE_ALL,
                idx: i as u16,
            };
            prev[next_slot] = heads[key];
            heads[key] = next_slot as u16;
            counts[key] += 1;
            next_slot += 1;
        }
    }

    assert_eq!(next_slot, 31704);
    let mut buckets = vec![0u16; BROTLI_ENC_STATIC_DICT_LUT_NUM_BUCKETS];
    let mut words = vec![DictWord::default(); BROTLI_ENC_STATIC_DICT_LUT_NUM_ITEMS];
    let mut pos = 1usize; // Slot 0 is unused so bucket offsets start at 1.
    for i in 0..BROTLI_ENC_STATIC_DICT_LUT_NUM_BUCKETS {
        let num_words = counts[i] as usize;
        if num_words == 0 {
            buckets[i] = 0;
            continue;
        }
        buckets[i] = pos as u16;
        let mut curr = heads[i] as usize;
        pos += num_words;
        for k in 0..num_words {
            words[pos - 1 - k] = slots[curr];
            curr = prev[curr] as usize;
        }
        words[pos - 1].len |= 0x80;
    }
    (buckets, words)
}

pub(crate) fn static_encoder_tables() -> &'static StaticEncoderTables {
    STATIC_ENCODER_TABLES.get_or_init(|| {
        let dict = brotli_get_dictionary();
        let (hash_words, hash_lengths) = build_dictionary_hash(dict);
        let (dict_buckets, dict_words) = build_static_dictionary_lut(dict);
        StaticEncoderTables {
            hash_words,
            hash_lengths,
            dict_buckets,
            dict_words,
        }
    })
}

#[inline]
fn add_match(distance: usize, len: usize, len_code: usize, matches: &mut [u32]) {
    let m = ((distance << 5) + len_code) as u32;
    if m < matches[len] {
        matches[len] = m;
    }
}

#[inline]
fn dict_match_length(
    dictionary: &BrotliDictionary<'_>,
    data: &[u8],
    id: usize,
    len: usize,
    maxlen: usize,
) -> usize {
    let offset = (dictionary.offsets_by_length[len] as usize) + len * id;
    find_match_length_with_limit(&dictionary.data[offset..], data, len.min(maxlen))
}

#[inline]
fn is_match(
    dictionary: &BrotliDictionary<'_>,
    w: DictWord,
    data: &[u8],
    max_length: usize,
) -> bool {
    let wlen = w.len as usize;
    if wlen > max_length {
        return false;
    }
    let offset = (dictionary.offsets_by_length[wlen] as usize) + wlen * (w.idx as usize);
    let dict = &dictionary.data[offset..];
    if w.transform == 0 {
        find_match_length_with_limit(dict, data, wlen) == wlen
    } else if w.transform == 10 {
        dict[0].is_ascii_lowercase()
            && (dict[0] ^ 32) == data[0]
            && find_match_length_with_limit(&dict[1..], &data[1..], wlen - 1) == wlen - 1
    } else {
        for i in 0..wlen {
            if dict[i].is_ascii_lowercase() {
                if (dict[i] ^ 32) != data[i] {
                    return false;
                }
            } else if dict[i] != data[i] {
                return false;
            }
        }
        true
    }
}

/// Mechanical translation of `BrotliFindAllStaticDictionaryMatches` for the
/// RFC 7932 built-in static dictionary.
pub(crate) fn find_all_static_dictionary_matches(
    data: &[u8],
    min_length: usize,
    max_length: usize,
    matches: &mut [u32],
) -> bool {
    let dictionary = brotli_get_dictionary();
    let tables = static_encoder_tables();
    let mut has_found_match = false;

    {
        let mut offset = tables.dict_buckets[hash15(data) as usize] as usize;
        let mut end = offset == 0;
        while !end {
            let mut w = tables.dict_words[offset];
            offset += 1;
            let l = (w.len & 0x1F) as usize;
            let n = 1usize << dictionary.size_bits_by_length[l];
            let id = w.idx as usize;
            end = (w.len & 0x80) != 0;
            w.len = l as u8;
            if w.transform == 0 {
                let matchlen = dict_match_length(dictionary, data, id, l, max_length);
                if matchlen == l {
                    add_match(id, l, l, matches);
                    has_found_match = true;
                }
                if matchlen >= l - 1 {
                    add_match(id + 12 * n, l - 1, l, matches);
                    if l + 2 < max_length
                        && data[l - 1] == b'i'
                        && data[l] == b'n'
                        && data[l + 1] == b'g'
                        && data[l + 2] == b' '
                    {
                        add_match(id + 49 * n, l + 3, l, matches);
                    }
                    has_found_match = true;
                }
                let mut minlen = min_length;
                if l > 9 {
                    minlen = minlen.max(l - 9);
                }
                let maxlen = matchlen.min(l - 2);
                for len in minlen..=maxlen {
                    let cut = l - len;
                    let transform_id =
                        (cut << 2) + (((K_CUTOFF_TRANSFORMS >> (cut * 6)) & 0x3F) as usize);
                    add_match(id + transform_id * n, len, l, matches);
                    has_found_match = true;
                }
                if matchlen < l || l + 6 >= max_length {
                    continue;
                }
                let s = &data[l..];
                if s[0] == b' ' {
                    add_match(id + n, l + 1, l, matches);
                    if s[1] == b'a' {
                        if s[2] == b' ' {
                            add_match(id + 28 * n, l + 3, l, matches);
                        } else if s[2] == b's' {
                            if s[3] == b' ' {
                                add_match(id + 46 * n, l + 4, l, matches);
                            }
                        } else if s[2] == b't' {
                            if s[3] == b' ' {
                                add_match(id + 60 * n, l + 4, l, matches);
                            }
                        } else if s[2] == b'n' && s[3] == b'd' && s[4] == b' ' {
                            add_match(id + 10 * n, l + 5, l, matches);
                        }
                    } else if s[1] == b'b' {
                        if s[2] == b'y' && s[3] == b' ' {
                            add_match(id + 38 * n, l + 4, l, matches);
                        }
                    } else if s[1] == b'i' {
                        if s[2] == b'n' {
                            if s[3] == b' ' {
                                add_match(id + 16 * n, l + 4, l, matches);
                            }
                        } else if s[2] == b's' && s[3] == b' ' {
                            add_match(id + 47 * n, l + 4, l, matches);
                        }
                    } else if s[1] == b'f' {
                        if s[2] == b'o' {
                            if s[3] == b'r' && s[4] == b' ' {
                                add_match(id + 25 * n, l + 5, l, matches);
                            }
                        } else if s[2] == b'r' && s[3] == b'o' && s[4] == b'm' && s[5] == b' ' {
                            add_match(id + 37 * n, l + 6, l, matches);
                        }
                    } else if s[1] == b'o' {
                        if s[2] == b'f' {
                            if s[3] == b' ' {
                                add_match(id + 8 * n, l + 4, l, matches);
                            }
                        } else if s[2] == b'n' && s[3] == b' ' {
                            add_match(id + 45 * n, l + 4, l, matches);
                        }
                    } else if s[1] == b'n' {
                        if s[2] == b'o' && s[3] == b't' && s[4] == b' ' {
                            add_match(id + 80 * n, l + 5, l, matches);
                        }
                    } else if s[1] == b't' {
                        if s[2] == b'h' {
                            if s[3] == b'e' {
                                if s[4] == b' ' {
                                    add_match(id + 5 * n, l + 5, l, matches);
                                }
                            } else if s[3] == b'a' && s[4] == b't' && s[5] == b' ' {
                                add_match(id + 29 * n, l + 6, l, matches);
                            }
                        } else if s[2] == b'o' && s[3] == b' ' {
                            add_match(id + 17 * n, l + 4, l, matches);
                        }
                    } else if s[1] == b'w'
                        && s[2] == b'i'
                        && s[3] == b't'
                        && s[4] == b'h'
                        && s[5] == b' '
                    {
                        add_match(id + 35 * n, l + 6, l, matches);
                    }
                } else if s[0] == b'"' {
                    add_match(id + 19 * n, l + 1, l, matches);
                    if s[1] == b'>' {
                        add_match(id + 21 * n, l + 2, l, matches);
                    }
                } else if s[0] == b'.' {
                    add_match(id + 20 * n, l + 1, l, matches);
                    if s[1] == b' ' {
                        add_match(id + 31 * n, l + 2, l, matches);
                        if s[2] == b'T' && s[3] == b'h' {
                            if s[4] == b'e' {
                                if s[5] == b' ' {
                                    add_match(id + 43 * n, l + 6, l, matches);
                                }
                            } else if s[4] == b'i' && s[5] == b's' && s[6] == b' ' {
                                add_match(id + 75 * n, l + 7, l, matches);
                            }
                        }
                    }
                } else if s[0] == b',' {
                    add_match(id + 76 * n, l + 1, l, matches);
                    if s[1] == b' ' {
                        add_match(id + 14 * n, l + 2, l, matches);
                    }
                } else if s[0] == b'\n' {
                    add_match(id + 22 * n, l + 1, l, matches);
                    if s[1] == b'\t' {
                        add_match(id + 50 * n, l + 2, l, matches);
                    }
                } else if s[0] == b']' {
                    add_match(id + 24 * n, l + 1, l, matches);
                } else if s[0] == b'\'' {
                    add_match(id + 36 * n, l + 1, l, matches);
                } else if s[0] == b':' {
                    add_match(id + 51 * n, l + 1, l, matches);
                } else if s[0] == b'(' {
                    add_match(id + 57 * n, l + 1, l, matches);
                } else if s[0] == b'=' {
                    if s[1] == b'"' {
                        add_match(id + 70 * n, l + 2, l, matches);
                    } else if s[1] == b'\'' {
                        add_match(id + 86 * n, l + 2, l, matches);
                    }
                } else if s[0] == b'a' {
                    if s[1] == b'l' && s[2] == b' ' {
                        add_match(id + 84 * n, l + 3, l, matches);
                    }
                } else if s[0] == b'e' {
                    if s[1] == b'd' {
                        if s[2] == b' ' {
                            add_match(id + 53 * n, l + 3, l, matches);
                        }
                    } else if s[1] == b'r' {
                        if s[2] == b' ' {
                            add_match(id + 82 * n, l + 3, l, matches);
                        }
                    } else if s[1] == b's' && s[2] == b't' && s[3] == b' ' {
                        add_match(id + 95 * n, l + 4, l, matches);
                    }
                } else if s[0] == b'f' {
                    if s[1] == b'u' && s[2] == b'l' && s[3] == b' ' {
                        add_match(id + 90 * n, l + 4, l, matches);
                    }
                } else if s[0] == b'i' {
                    if s[1] == b'v' {
                        if s[2] == b'e' && s[3] == b' ' {
                            add_match(id + 92 * n, l + 4, l, matches);
                        }
                    } else if s[1] == b'z' && s[2] == b'e' && s[3] == b' ' {
                        add_match(id + 100 * n, l + 4, l, matches);
                    }
                } else if s[0] == b'l' {
                    if s[1] == b'e' {
                        if s[2] == b's' && s[3] == b's' && s[4] == b' ' {
                            add_match(id + 93 * n, l + 5, l, matches);
                        }
                    } else if s[1] == b'y' && s[2] == b' ' {
                        add_match(id + 61 * n, l + 3, l, matches);
                    }
                } else if s[0] == b'o' && s[1] == b'u' && s[2] == b's' && s[3] == b' ' {
                    add_match(id + 106 * n, l + 4, l, matches);
                }
            } else {
                let is_all_caps = w.transform != BROTLI_TRANSFORM_UPPERCASE_FIRST;
                if !is_match(dictionary, w, data, max_length) {
                    continue;
                }
                add_match(id + (if is_all_caps { 44 } else { 9 }) * n, l, l, matches);
                has_found_match = true;
                if l + 1 >= max_length {
                    continue;
                }
                let s = &data[l..];
                if s[0] == b' ' {
                    add_match(
                        id + (if is_all_caps { 68 } else { 4 }) * n,
                        l + 1,
                        l,
                        matches,
                    );
                } else if s[0] == b'"' {
                    add_match(
                        id + (if is_all_caps { 87 } else { 66 }) * n,
                        l + 1,
                        l,
                        matches,
                    );
                    if s[1] == b'>' {
                        add_match(
                            id + (if is_all_caps { 97 } else { 69 }) * n,
                            l + 2,
                            l,
                            matches,
                        );
                    }
                } else if s[0] == b'.' {
                    add_match(
                        id + (if is_all_caps { 101 } else { 79 }) * n,
                        l + 1,
                        l,
                        matches,
                    );
                    if s[1] == b' ' {
                        add_match(
                            id + (if is_all_caps { 114 } else { 88 }) * n,
                            l + 2,
                            l,
                            matches,
                        );
                    }
                } else if s[0] == b',' {
                    add_match(
                        id + (if is_all_caps { 112 } else { 99 }) * n,
                        l + 1,
                        l,
                        matches,
                    );
                    if s[1] == b' ' {
                        add_match(
                            id + (if is_all_caps { 107 } else { 58 }) * n,
                            l + 2,
                            l,
                            matches,
                        );
                    }
                } else if s[0] == b'\'' {
                    add_match(
                        id + (if is_all_caps { 94 } else { 74 }) * n,
                        l + 1,
                        l,
                        matches,
                    );
                } else if s[0] == b'(' {
                    add_match(
                        id + (if is_all_caps { 113 } else { 78 }) * n,
                        l + 1,
                        l,
                        matches,
                    );
                } else if s[0] == b'=' {
                    if s[1] == b'"' {
                        add_match(
                            id + (if is_all_caps { 105 } else { 104 }) * n,
                            l + 2,
                            l,
                            matches,
                        );
                    } else if s[1] == b'\'' {
                        add_match(
                            id + (if is_all_caps { 116 } else { 108 }) * n,
                            l + 2,
                            l,
                            matches,
                        );
                    }
                }
            }
        }
    }

    // Transforms with prefixes " " and "."
    if max_length >= 5 && (data[0] == b' ' || data[0] == b'.') {
        let is_space = data[0] == b' ';
        let mut offset = tables.dict_buckets[hash15(&data[1..]) as usize] as usize;
        let mut end = offset == 0;
        while !end {
            let mut w = tables.dict_words[offset];
            offset += 1;
            let l = (w.len & 0x1F) as usize;
            let n = 1usize << dictionary.size_bits_by_length[l];
            let id = w.idx as usize;
            end = (w.len & 0x80) != 0;
            w.len = l as u8;
            if w.transform == 0 {
                if !is_match(dictionary, w, &data[1..], max_length - 1) {
                    continue;
                }
                add_match(id + (if is_space { 6 } else { 32 }) * n, l + 1, l, matches);
                has_found_match = true;
                if l + 2 >= max_length {
                    continue;
                }
                let s = &data[l + 1..];
                if s[0] == b' ' {
                    add_match(id + (if is_space { 2 } else { 77 }) * n, l + 2, l, matches);
                } else if s[0] == b'(' {
                    add_match(id + (if is_space { 89 } else { 67 }) * n, l + 2, l, matches);
                } else if is_space {
                    if s[0] == b',' {
                        add_match(id + 103 * n, l + 2, l, matches);
                        if s[1] == b' ' {
                            add_match(id + 33 * n, l + 3, l, matches);
                        }
                    } else if s[0] == b'.' {
                        add_match(id + 71 * n, l + 2, l, matches);
                        if s[1] == b' ' {
                            add_match(id + 52 * n, l + 3, l, matches);
                        }
                    } else if s[0] == b'=' {
                        if s[1] == b'"' {
                            add_match(id + 81 * n, l + 3, l, matches);
                        } else if s[1] == b'\'' {
                            add_match(id + 98 * n, l + 3, l, matches);
                        }
                    }
                }
            } else if is_space {
                let is_all_caps = w.transform != BROTLI_TRANSFORM_UPPERCASE_FIRST;
                if !is_match(dictionary, w, &data[1..], max_length - 1) {
                    continue;
                }
                add_match(
                    id + (if is_all_caps { 85 } else { 30 }) * n,
                    l + 1,
                    l,
                    matches,
                );
                has_found_match = true;
                if l + 2 >= max_length {
                    continue;
                }
                let s = &data[l + 1..];
                if s[0] == b' ' {
                    add_match(
                        id + (if is_all_caps { 83 } else { 15 }) * n,
                        l + 2,
                        l,
                        matches,
                    );
                } else if s[0] == b',' {
                    if !is_all_caps {
                        add_match(id + 109 * n, l + 2, l, matches);
                    }
                    if s[1] == b' ' {
                        add_match(
                            id + (if is_all_caps { 111 } else { 65 }) * n,
                            l + 3,
                            l,
                            matches,
                        );
                    }
                } else if s[0] == b'.' {
                    add_match(
                        id + (if is_all_caps { 115 } else { 96 }) * n,
                        l + 2,
                        l,
                        matches,
                    );
                    if s[1] == b' ' {
                        add_match(
                            id + (if is_all_caps { 117 } else { 91 }) * n,
                            l + 3,
                            l,
                            matches,
                        );
                    }
                } else if s[0] == b'=' {
                    if s[1] == b'"' {
                        add_match(
                            id + (if is_all_caps { 110 } else { 118 }) * n,
                            l + 3,
                            l,
                            matches,
                        );
                    } else if s[1] == b'\'' {
                        add_match(
                            id + (if is_all_caps { 119 } else { 120 }) * n,
                            l + 3,
                            l,
                            matches,
                        );
                    }
                }
            }
        }
    }

    if max_length >= 6
        && ((data[1] == b' ' && (data[0] == b'e' || data[0] == b's' || data[0] == b','))
            || (data[0] == 0xC2 && data[1] == 0xA0))
    {
        let mut offset = tables.dict_buckets[hash15(&data[2..]) as usize] as usize;
        let mut end = offset == 0;
        while !end {
            let mut w = tables.dict_words[offset];
            offset += 1;
            let l = (w.len & 0x1F) as usize;
            let n = 1usize << dictionary.size_bits_by_length[l];
            let id = w.idx as usize;
            end = (w.len & 0x80) != 0;
            w.len = l as u8;
            if w.transform == 0 && is_match(dictionary, w, &data[2..], max_length - 2) {
                if data[0] == 0xC2 {
                    add_match(id + 102 * n, l + 2, l, matches);
                    has_found_match = true;
                } else if l + 2 < max_length && data[l + 2] == b' ' {
                    let t = if data[0] == b'e' {
                        18
                    } else if data[0] == b's' {
                        7
                    } else {
                        13
                    };
                    add_match(id + t * n, l + 3, l, matches);
                    has_found_match = true;
                }
            }
        }
    }

    if max_length >= 9
        && ((data[0] == b' '
            && data[1] == b't'
            && data[2] == b'h'
            && data[3] == b'e'
            && data[4] == b' ')
            || (data[0] == b'.'
                && data[1] == b'c'
                && data[2] == b'o'
                && data[3] == b'm'
                && data[4] == b'/'))
    {
        let mut offset = tables.dict_buckets[hash15(&data[5..]) as usize] as usize;
        let mut end = offset == 0;
        while !end {
            let mut w = tables.dict_words[offset];
            offset += 1;
            let l = (w.len & 0x1F) as usize;
            let n = 1usize << dictionary.size_bits_by_length[l];
            let id = w.idx as usize;
            end = (w.len & 0x80) != 0;
            w.len = l as u8;
            if w.transform == 0 && is_match(dictionary, w, &data[5..], max_length - 5) {
                add_match(
                    id + (if data[0] == b' ' { 41 } else { 72 }) * n,
                    l + 5,
                    l,
                    matches,
                );
                has_found_match = true;
                if l + 5 < max_length {
                    let s = &data[l + 5..];
                    if data[0] == b' '
                        && l + 8 < max_length
                        && s[0] == b' '
                        && s[1] == b'o'
                        && s[2] == b'f'
                        && s[3] == b' '
                    {
                        add_match(id + 62 * n, l + 9, l, matches);
                        if l + 12 < max_length
                            && s[4] == b't'
                            && s[5] == b'h'
                            && s[6] == b'e'
                            && s[7] == b' '
                        {
                            add_match(id + 73 * n, l + 13, l, matches);
                        }
                    }
                }
            }
        }
    }

    has_found_match
}
