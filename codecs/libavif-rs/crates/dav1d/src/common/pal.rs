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

use core::mem::MaybeUninit;

trait PalDstSlot: Copy {
    fn from_byte(b: u8) -> Self;
}

impl PalDstSlot for MaybeUninit<u8> {
    #[inline(always)]
    fn from_byte(b: u8) -> Self {
        MaybeUninit::new(b)
    }
}

#[cfg(test)]
impl PalDstSlot for u8 {
    #[inline(always)]
    fn from_byte(b: u8) -> Self {
        b
    }
}

fn pal_idx_finish_into<T: PalDstSlot>(
    dst: &mut [T],
    src: &[u8],
    bw: usize,
    bh: usize,
    w: usize,
    h: usize,
) {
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
            dst_row[x] = T::from_byte(src_row[x * 2] | (src_row[x * 2 + 1] << 4));
        }
        if dst_w < dst_bw {
            dst_row[dst_w..dst_bw].fill(T::from_byte(src_row[w - 1].wrapping_mul(0x11)));
        }
    }

    if h < bh {
        let last_row_start = (h - 1) * dst_bw;
        for y in h..bh {
            dst.copy_within(last_row_start..last_row_start + dst_bw, y * dst_bw);
        }
    }
}

/// Packs two 4-bit palette indices per byte into a disjoint (possibly
/// uninitialized) destination buffer and pads the visible `w x h` region out to
/// `bw x bh` by edge replication.
pub(crate) fn pal_idx_finish(
    dst: &mut [MaybeUninit<u8>],
    src: &[u8],
    bw: usize,
    bh: usize,
    w: usize,
    h: usize,
) {
    pal_idx_finish_into(dst, src, bw, bh, w, h);
}

/// In-place variant of [`pal_idx_finish`] when destination and source alias the
/// same buffer (as used for chroma palette indices without frame threading).
pub(crate) fn pal_idx_finish_in_place(buf: &mut [u8], bw: usize, bh: usize, w: usize, h: usize) {
    debug_assert!((4..=64).contains(&bw) && bw.is_power_of_two());
    debug_assert!((4..=64).contains(&bh) && bh.is_power_of_two());
    debug_assert!((4..=bw).contains(&w) && (w & 3) == 0);
    debug_assert!((4..=bh).contains(&h) && (h & 3) == 0);

    let dst_w = w / 2;
    let dst_bw = bw / 2;

    // For row 0, dst_row_off == src_row_off == 0 and x <= 2 * x < 2 * x + 1, so
    // packing left-to-right never overwrites unread indices; capturing `edge`
    // before writing also preserves `src[w - 1]`. For every row y >= 1,
    // (y + 1) * (bw / 2) <= y * bw, so destination writes stay strictly below
    // all remaining source rows.
    for y in 0..h {
        let src_row_off = y * bw;
        let dst_row_off = y * dst_bw;
        let edge = buf[src_row_off + w - 1].wrapping_mul(0x11);
        for x in 0..dst_w {
            let lo = buf[src_row_off + x * 2];
            let hi = buf[src_row_off + x * 2 + 1];
            buf[dst_row_off + x] = lo | (hi << 4);
        }
        if dst_w < dst_bw {
            buf[dst_row_off + dst_w..dst_row_off + dst_bw].fill(edge);
        }
    }

    if h < bh {
        let last_row_start = (h - 1) * dst_bw;
        for y in h..bh {
            buf.copy_within(last_row_start..last_row_start + dst_bw, y * dst_bw);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pal_idx_finish_disjoint_and_in_place_match_all_shapes() {
        for bw in [4usize, 8, 16, 32, 64] {
            for bh in [4usize, 8, 16, 32, 64] {
                if bh < bw / 4 || bh > bw * 4 {
                    continue;
                }
                for &w in &[4, bw / 2, bw] {
                    if w < 4 || w > bw || (w & 3) != 0 {
                        continue;
                    }
                    for &h in &[4, bh / 2, bh] {
                        if h < 4 || h > bh || (h & 3) != 0 {
                            continue;
                        }
                        let dst_bw = bw / 2;
                        let dst_len = dst_bw * bh;
                        let buf_len = (bw * h).max(dst_len);
                        let mut src = vec![0u8; buf_len];
                        for y in 0..h {
                            for x in 0..w {
                                src[y * bw + x] = ((y * 3 + x * 5 + 1) & 7) as u8;
                            }
                        }

                        // Exercise uninitialized destination path.
                        let mut uninit_dst = vec![MaybeUninit::uninit(); dst_len];
                        pal_idx_finish(&mut uninit_dst, &src[..bw * h], bw, bh, w, h);

                        // Exercise disjoint path into readable bytes.
                        let mut disjoint_dst = vec![0xCCu8; dst_len];
                        pal_idx_finish_into(&mut disjoint_dst, &src[..bw * h], bw, bh, w, h);

                        // Exercise in-place path on a single aliased buffer.
                        let mut in_place = src.clone();
                        pal_idx_finish_in_place(&mut in_place, bw, bh, w, h);

                        assert_eq!(&in_place[..dst_len], &disjoint_dst[..]);
                        for y in 0..bh {
                            let sy = y.min(h - 1);
                            for x in 0..(w / 2) {
                                let exp = src[sy * bw + x * 2] | (src[sy * bw + x * 2 + 1] << 4);
                                assert_eq!(disjoint_dst[y * dst_bw + x], exp);
                            }
                            let edge = src[sy * bw + w - 1].wrapping_mul(0x11);
                            for x in (w / 2)..dst_bw {
                                assert_eq!(disjoint_dst[y * dst_bw + x], edge);
                            }
                        }
                    }
                }
            }
        }
    }
}
