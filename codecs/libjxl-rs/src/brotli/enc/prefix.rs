// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/prefix.h.

#![forbid(unsafe_code)]

use super::super::constants::BROTLI_NUM_DISTANCE_SHORT_CODES;
use super::fast_log::log2_floor_non_zero;

/// Encodes `distance_code` into `(code, extra_bits)`.
/// `distance_code` is either a short code `< 16` or `actual_distance + 15`.
#[inline]
pub(crate) fn prefix_encode_copy_distance(
    distance_code: usize,
    num_direct_codes: usize,
    postfix_bits: usize,
) -> (u16, u32) {
    let short_plus_direct = (BROTLI_NUM_DISTANCE_SHORT_CODES as usize) + num_direct_codes;
    if distance_code < short_plus_direct {
        (distance_code as u16, 0)
    } else {
        let dist = (1usize << (postfix_bits + 2)) + (distance_code - short_plus_direct);
        let bucket = (log2_floor_non_zero(dist) - 1) as usize;
        let postfix_mask = (1usize << postfix_bits) - 1;
        let postfix = dist & postfix_mask;
        let prefix = (dist >> bucket) & 1;
        let offset = (2 + prefix) << bucket;
        let nbits = bucket - postfix_bits;
        let code = ((nbits << 10)
            | (short_plus_direct + ((2 * (nbits - 1) + prefix) << postfix_bits) + postfix))
            as u16;
        let extra_bits = ((dist - offset) >> postfix_bits) as u32;
        (code, extra_bits)
    }
}
