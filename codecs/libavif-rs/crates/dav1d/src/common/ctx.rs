/*
 * Copyright © 2024, VideoLAN and dav1d authors
 * Copyright © 2024, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Ported from upstream/dav1d/src/ctx.c.

#![forbid(unsafe_code)]

/// Fills the first `1 << log2_len` elements of `dst` with `value`.
#[inline(always)]
pub(crate) fn memset_pow2<T: Copy>(dst: &mut [T], log2_len: usize, value: T) {
    match log2_len {
        0 => dst[..1].fill(value),
        1 => dst[..2].fill(value),
        2 => dst[..4].fill(value),
        3 => dst[..8].fill(value),
        4 => dst[..16].fill(value),
        5 => dst[..32].fill(value),
        _ => dst[..1usize << log2_len].fill(value),
    }
}

/// Fills the first `n` elements (`1..=32`) of `dst` with `value`, specializing
/// power-of-two lengths for direct register stores.
#[inline(always)]
pub(crate) fn memset_likely_pow2<T: Copy>(dst: &mut [T], n: usize, value: T) {
    debug_assert!((1..=32).contains(&n));
    match n {
        1 => dst[..1].fill(value),
        2 => dst[..2].fill(value),
        4 => dst[..4].fill(value),
        8 => dst[..8].fill(value),
        16 => dst[..16].fill(value),
        32 => dst[..32].fill(value),
        _ => dst[..n].fill(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memset_pow2_fills_exact_prefix_without_touching_tail() {
        for log2 in 0..=5 {
            let n = 1usize << log2;
            let mut buf = [0xAAu8; 40];
            memset_pow2(&mut buf[3..], log2, 0x40);
            assert!(buf[..3].iter().all(|&b| b == 0xAA));
            assert!(buf[3..3 + n].iter().all(|&b| b == 0x40));
            assert!(buf[3 + n..].iter().all(|&b| b == 0xAA));
        }

        let mut signed = [-1i8; 16];
        memset_pow2(&mut signed[2..], 3, 7);
        assert_eq!(&signed[..2], &[-1, -1]);
        assert_eq!(&signed[2..10], &[7; 8]);
        assert_eq!(&signed[10..], &[-1; 6]);
    }

    #[test]
    fn memset_likely_pow2_fills_every_length_1_to_32() {
        for n in 1..=32 {
            let mut buf = [0xFFu8; 36];
            memset_likely_pow2(&mut buf[1..], n, n as u8);
            assert_eq!(buf[0], 0xFF);
            assert!(buf[1..1 + n].iter().all(|&b| b == n as u8));
            assert!(buf[1 + n..].iter().all(|&b| b == 0xFF));
        }
    }
}
