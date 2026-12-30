/*
 * Copyright © 2023, VideoLAN and dav1d authors
 * Copyright © 2023, Two Orioles, LLC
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

// Ported from upstream/dav1d/src/pal.c.

#![forbid(unsafe_code)]

/// Packs two 4-bit palette indices per byte and pads the visible `w x h`
/// region out to the full `bw x bh` block by edge replication.
pub(crate) fn pal_idx_finish(dst: &mut [u8], src: &[u8], bw: usize, bh: usize, w: usize, h: usize) {
    debug_assert!((4..=64).contains(&bw) && bw.is_power_of_two());
    debug_assert!((4..=64).contains(&bh) && bh.is_power_of_two());
    debug_assert!((4..=bw).contains(&w) && (w & 3) == 0);
    debug_assert!((4..=bh).contains(&h) && (h & 3) == 0);

    let dst_w = w / 2;
    let dst_bw = bw / 2;

    for y in 0..h {
        let src_row = &src[y * bw..][..w];
        let dst_row = &mut dst[y * dst_bw..][..dst_bw];
        for x in 0..dst_w {
            dst_row[x] = src_row[x * 2] | (src_row[x * 2 + 1] << 4);
        }
        if dst_w < dst_bw {
            dst_row[dst_w..dst_bw].fill(src_row[w - 1].wrapping_mul(0x11));
        }
    }

    if h < bh {
        let last_row_start = (h - 1) * dst_bw;
        for y in h..bh {
            dst.copy_within(last_row_start..last_row_start + dst_bw, y * dst_bw);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pal_idx_finish_packs_nibbles_and_pads_edges() {
        let bw = 8;
        let bh = 8;
        let w = 4;
        let h = 4;
        let mut src = [0u8; 64];
        for y in 0..h {
            for x in 0..w {
                src[y * bw + x] = ((y + x) & 7) as u8;
            }
        }
        let mut dst = [0xCCu8; 32];
        pal_idx_finish(&mut dst, &src[..bw * h], bw, bh, w, h);

        for y in 0..bh {
            let sy = y.min(h - 1);
            let row = &dst[y * (bw / 2)..][..bw / 2];
            assert_eq!(row[0], src[sy * bw] | (src[sy * bw + 1] << 4));
            assert_eq!(row[1], src[sy * bw + 2] | (src[sy * bw + 3] << 4));
            let edge = src[sy * bw + w - 1] * 0x11;
            assert_eq!(row[2], edge);
            assert_eq!(row[3], edge);
        }
    }
}
