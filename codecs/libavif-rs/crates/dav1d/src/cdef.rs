/*
 * Copyright © 2018, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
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

//! Safe, bit-depth-generic scalar CDEF (Constrained Directional Enhancement Filter).
//!
//! Replaces upstream's `src/cdef_tmpl.c` for both 8-bit (`u8`) and 10/12-bit (`u16`)
//! samples. Thin C-ABI shims in `b8/cdef_tmpl.rs` and `b16/cdef_tmpl.rs` adapt raw
//! pointers and strides to these safe entry points and install SIMD dispatch hooks.

#![forbid(unsafe_code)]

use crate::common::tables::dav1d_cdef_directions;
use crate::intra_neighbors::Pixel;
use crate::types::{
    CdefEdgeFlags, CDEF_HAVE_BOTTOM, CDEF_HAVE_LEFT, CDEF_HAVE_RIGHT, CDEF_HAVE_TOP,
};

/// Stride of the padded CDEF scratch buffer (`8 + 2 + 2 = 12`).
pub const TMP_STRIDE: usize = 12;

/// Total length of the padded CDEF scratch buffer (`12 * 12 = 144`).
pub const TMP_LEN: usize = TMP_STRIDE * TMP_STRIDE;

/// Out-of-bounds sentinel value: large positive as `u32` (for unsigned `min`)
/// and large negative as `i32` (for signed `max` and `constrain`).
pub const CDEF_VERY_LARGE: i16 = i16::MIN;

/// Pixel traits required by CDEF and CDEF row application.
pub trait CdefPixel: Pixel + Default {
    /// `0` for 8-bit (`u8`), `bitdepth - 8` for 10/12-bit (`u16`).
    fn bitdepth_min_8(bitdepth_max: i32) -> i32;

    /// Converts a byte stride to a sample stride.
    fn px_stride(byte_stride: isize) -> isize;
}

impl CdefPixel for u8 {
    #[inline]
    fn bitdepth_min_8(_bitdepth_max: i32) -> i32 {
        0
    }

    #[inline]
    fn px_stride(byte_stride: isize) -> isize {
        byte_stride
    }
}

impl CdefPixel for u16 {
    #[inline]
    fn bitdepth_min_8(bitdepth_max: i32) -> i32 {
        32 - (bitdepth_max as u32).leading_zeros() as i32 - 8
    }

    #[inline]
    fn px_stride(byte_stride: isize) -> isize {
        assert!(byte_stride & 1 == 0, "odd stride of a 16-bit plane");
        byte_stride >> 1
    }
}

#[inline]
fn ulog2(v: u32) -> i32 {
    31 ^ (v.leading_zeros() as i32)
}

#[inline]
fn constrain(diff: i32, threshold: i32, shift: i32) -> i32 {
    let adiff = diff.abs();
    let val = adiff.min((threshold - (adiff >> shift)).max(0));
    if diff < 0 {
        -val
    } else {
        val
    }
}

/// Fills the 12x12 padded scratch buffer `tmp` from available neighbors and the
/// current `W x H` block. Missing edges retain [`CDEF_VERY_LARGE`].
///
/// Slice contracts:
/// - `src_rows[y]` has length at least `W + 2` if `CDEF_HAVE_RIGHT`, else `W`.
/// - `left` is `Some` when `CDEF_HAVE_LEFT` is set.
/// - `top` is `Some` when `CDEF_HAVE_TOP` is set; each row starts at column `-2`
///   if `CDEF_HAVE_LEFT` else column `0`, with length matching the active width.
/// - `bottom` is `Some` when `CDEF_HAVE_BOTTOM` is set, with the same column
///   layout as `top`.
pub fn pad_block<P: CdefPixel, const W: usize, const H: usize>(
    tmp: &mut [i16; TMP_LEN],
    src_rows: [&[P]; H],
    left: Option<&[[P; 2]; H]>,
    top: Option<[&[P]; 2]>,
    bottom: Option<[&[P]; 2]>,
    edges: CdefEdgeFlags,
) {
    assert!((W == 4 || W == 8) && (H == 4 || H == 8));

    tmp.fill(CDEF_VERY_LARGE);

    let have_left = edges & CDEF_HAVE_LEFT != 0;
    let have_right = edges & CDEF_HAVE_RIGHT != 0;
    let have_top = edges & CDEF_HAVE_TOP != 0;
    let have_bottom = edges & CDEF_HAVE_BOTTOM != 0;

    // Column bounds in `tmp` coordinates (block column 0 is at index 2).
    let x_start = if have_left { 0 } else { 2 };
    let x_end = if have_right { W + 4 } else { W + 2 };
    let row_w = x_end - x_start;

    if have_top {
        let top_rows = top.expect("top rows required when CDEF_HAVE_TOP is set");
        for (y, src) in top_rows.iter().enumerate() {
            let dst = &mut tmp[y * TMP_STRIDE + x_start..y * TMP_STRIDE + x_end];
            for (d, &s) in dst.iter_mut().zip(&src[..row_w]) {
                *d = s.into() as i16;
            }
        }
    }

    if have_left {
        let left_rows = left.expect("left rows required when CDEF_HAVE_LEFT is set");
        for (y, lrow) in left_rows.iter().enumerate() {
            let base = (y + 2) * TMP_STRIDE;
            tmp[base] = lrow[0].into() as i16;
            tmp[base + 1] = lrow[1].into() as i16;
        }
    }

    let src_w = if have_right { W + 2 } else { W };
    for (y, src) in src_rows.iter().enumerate() {
        let base = (y + 2) * TMP_STRIDE + 2;
        let dst = &mut tmp[base..base + src_w];
        for (d, &s) in dst.iter_mut().zip(&src[..src_w]) {
            *d = s.into() as i16;
        }
    }

    if have_bottom {
        let bot_rows = bottom.expect("bottom rows required when CDEF_HAVE_BOTTOM is set");
        for (y, src) in bot_rows.iter().enumerate() {
            let base = (y + H + 2) * TMP_STRIDE;
            let dst = &mut tmp[base + x_start..base + x_end];
            for (d, &s) in dst.iter_mut().zip(&src[..row_w]) {
                *d = s.into() as i16;
            }
        }
    }
}

/// Applies the CDEF directional filter to `dst_rows` using a padded scratch
/// buffer produced by [`pad_block`].
#[inline(never)]
pub fn filter_block_from_padded<P: CdefPixel, const W: usize, const H: usize>(
    dst_rows: &mut [&mut [P; W]; H],
    tmp: &[i16; TMP_LEN],
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    damping: i32,
    bitdepth_max: i32,
) {
    assert!((W == 4 || W == 8) && (H == 4 || H == 8));

    let dir_idx = dir as usize;
    let dir_pri = dav1d_cdef_directions[dir_idx + 2];
    let dir_sec1 = dav1d_cdef_directions[dir_idx + 4];
    let dir_sec2 = dav1d_cdef_directions[dir_idx];

    if pri_strength != 0 {
        let bitdepth_min_8 = P::bitdepth_min_8(bitdepth_max);
        let pri_tap = 4 - ((pri_strength >> bitdepth_min_8) & 1);
        let pri_shift = (damping - ulog2(pri_strength as u32)).max(0);

        if sec_strength != 0 {
            let sec_shift = damping - ulog2(sec_strength as u32);
            for (y, dst_row) in dst_rows.iter_mut().enumerate() {
                let row_base = ((y + 2) * TMP_STRIDE + 2) as isize;
                for (x, dst_px) in dst_row.iter_mut().enumerate() {
                    let px = (*dst_px).into();
                    let center = row_base + x as isize;
                    let mut sum = 0i32;
                    let mut max = px;
                    let mut min = px;
                    let mut pri_tap_k = pri_tap;

                    for k in 0..2 {
                        let off1 = dir_pri[k] as isize;
                        let p0 = i32::from(tmp[(center + off1) as usize]);
                        let p1 = i32::from(tmp[(center - off1) as usize]);
                        sum += pri_tap_k * constrain(p0 - px, pri_strength, pri_shift);
                        sum += pri_tap_k * constrain(p1 - px, pri_strength, pri_shift);
                        // 4 -> 2, 3 -> 3
                        pri_tap_k = (pri_tap_k & 3) | 2;
                        min = (p0 as u32).min(min as u32) as i32;
                        max = p0.max(max);
                        min = (p1 as u32).min(min as u32) as i32;
                        max = p1.max(max);

                        let off2 = dir_sec1[k] as isize;
                        let off3 = dir_sec2[k] as isize;
                        let s0 = i32::from(tmp[(center + off2) as usize]);
                        let s1 = i32::from(tmp[(center - off2) as usize]);
                        let s2 = i32::from(tmp[(center + off3) as usize]);
                        let s3 = i32::from(tmp[(center - off3) as usize]);
                        let sec_tap = 2 - k as i32;
                        sum += sec_tap * constrain(s0 - px, sec_strength, sec_shift);
                        sum += sec_tap * constrain(s1 - px, sec_strength, sec_shift);
                        sum += sec_tap * constrain(s2 - px, sec_strength, sec_shift);
                        sum += sec_tap * constrain(s3 - px, sec_strength, sec_shift);
                        min = (s0 as u32).min(min as u32) as i32;
                        max = s0.max(max);
                        min = (s1 as u32).min(min as u32) as i32;
                        max = s1.max(max);
                        min = (s2 as u32).min(min as u32) as i32;
                        max = s2.max(max);
                        min = (s3 as u32).min(min as u32) as i32;
                        max = s3.max(max);
                    }

                    let out = (px + ((sum - i32::from(sum < 0) + 8) >> 4)).clamp(min, max);
                    *dst_px = P::from_int(out);
                }
            }
        } else {
            for (y, dst_row) in dst_rows.iter_mut().enumerate() {
                let row_base = ((y + 2) * TMP_STRIDE + 2) as isize;
                for (x, dst_px) in dst_row.iter_mut().enumerate() {
                    let px = (*dst_px).into();
                    let center = row_base + x as isize;
                    let mut sum = 0i32;
                    let mut pri_tap_k = pri_tap;

                    for &off_i8 in &dir_pri {
                        let off = off_i8 as isize;
                        let p0 = i32::from(tmp[(center + off) as usize]);
                        let p1 = i32::from(tmp[(center - off) as usize]);
                        sum += pri_tap_k * constrain(p0 - px, pri_strength, pri_shift);
                        sum += pri_tap_k * constrain(p1 - px, pri_strength, pri_shift);
                        pri_tap_k = (pri_tap_k & 3) | 2;
                    }

                    *dst_px = P::from_int(px + ((sum - i32::from(sum < 0) + 8) >> 4));
                }
            }
        }
    } else {
        assert!(sec_strength != 0);
        let sec_shift = damping - ulog2(sec_strength as u32);
        for (y, dst_row) in dst_rows.iter_mut().enumerate() {
            let row_base = ((y + 2) * TMP_STRIDE + 2) as isize;
            for (x, dst_px) in dst_row.iter_mut().enumerate() {
                let px = (*dst_px).into();
                let center = row_base + x as isize;
                let mut sum = 0i32;

                for k in 0..2 {
                    let off1 = dir_sec1[k] as isize;
                    let off2 = dir_sec2[k] as isize;
                    let s0 = i32::from(tmp[(center + off1) as usize]);
                    let s1 = i32::from(tmp[(center - off1) as usize]);
                    let s2 = i32::from(tmp[(center + off2) as usize]);
                    let s3 = i32::from(tmp[(center - off2) as usize]);
                    let sec_tap = 2 - k as i32;
                    sum += sec_tap * constrain(s0 - px, sec_strength, sec_shift);
                    sum += sec_tap * constrain(s1 - px, sec_strength, sec_shift);
                    sum += sec_tap * constrain(s2 - px, sec_strength, sec_shift);
                    sum += sec_tap * constrain(s3 - px, sec_strength, sec_shift);
                }

                *dst_px = P::from_int(px + ((sum - i32::from(sum < 0) + 8) >> 4));
            }
        }
    }
}

/// Estimates the dominant edge direction (`0..8`) and directional variance of an
/// 8x8 luma block.
pub fn find_dir<P: CdefPixel>(rows: [&[P; 8]; 8], bitdepth_max: i32) -> (i32, u32) {
    let bitdepth_min_8 = P::bitdepth_min_8(bitdepth_max);
    let mut partial_sum_hv = [[0i32; 8]; 2];
    let mut partial_sum_diag = [[0i32; 15]; 2];
    let mut partial_sum_alt = [[0i32; 11]; 4];

    for (y, row) in rows.iter().enumerate() {
        for (x, &sample) in row.iter().enumerate() {
            let px = (sample.into() >> bitdepth_min_8) - 128;

            partial_sum_diag[0][y + x] += px;
            partial_sum_alt[0][y + (x >> 1)] += px;
            partial_sum_hv[0][y] += px;
            partial_sum_alt[1][3 + y - (x >> 1)] += px;
            partial_sum_diag[1][7 + y - x] += px;
            partial_sum_alt[2][3 - (y >> 1) + x] += px;
            partial_sum_hv[1][x] += px;
            partial_sum_alt[3][(y >> 1) + x] += px;
        }
    }

    let mut cost = [0u32; 8];
    for n in 0..8 {
        cost[2] = cost[2].wrapping_add((partial_sum_hv[0][n] * partial_sum_hv[0][n]) as u32);
        cost[6] = cost[6].wrapping_add((partial_sum_hv[1][n] * partial_sum_hv[1][n]) as u32);
    }
    cost[2] = cost[2].wrapping_mul(105);
    cost[6] = cost[6].wrapping_mul(105);

    const DIV_TABLE: [u16; 7] = [840, 420, 280, 210, 168, 140, 120];
    for (n, &d_u16) in DIV_TABLE.iter().enumerate() {
        let d = i32::from(d_u16);
        let d0_lo = partial_sum_diag[0][n];
        let d0_hi = partial_sum_diag[0][14 - n];
        cost[0] = cost[0].wrapping_add(((d0_lo * d0_lo + d0_hi * d0_hi) * d) as u32);

        let d1_lo = partial_sum_diag[1][n];
        let d1_hi = partial_sum_diag[1][14 - n];
        cost[4] = cost[4].wrapping_add(((d1_lo * d1_lo + d1_hi * d1_hi) * d) as u32);
    }
    cost[0] = cost[0].wrapping_add((partial_sum_diag[0][7] * partial_sum_diag[0][7] * 105) as u32);
    cost[4] = cost[4].wrapping_add((partial_sum_diag[1][7] * partial_sum_diag[1][7] * 105) as u32);

    for (n, alt) in partial_sum_alt.iter().enumerate() {
        let c = &mut cost[n * 2 + 1];
        for m in 0..5 {
            *c = c.wrapping_add((alt[3 + m] * alt[3 + m]) as u32);
        }
        *c = c.wrapping_mul(105);
        for m in 0..3 {
            let d = i32::from(DIV_TABLE[2 * m + 1]);
            *c = c.wrapping_add(((alt[m] * alt[m] + alt[10 - m] * alt[10 - m]) * d) as u32);
        }
    }

    let mut best_dir = 0usize;
    let mut best_cost = cost[0];
    for (n, &c) in cost.iter().enumerate().skip(1) {
        if c > best_cost {
            best_cost = c;
            best_dir = n;
        }
    }

    let var = best_cost.wrapping_sub(cost[best_dir ^ 4]) >> 10;
    (best_dir as i32, var)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::too_many_arguments)]
    fn run_filter_block<P: CdefPixel, const W: usize, const H: usize>(
        plane: &mut [P],
        base: isize,
        px_stride: isize,
        left: &[[P; 2]; H],
        top: &[P],
        top_base: isize,
        bottom: &[P],
        bot_base: isize,
        pri_strength: i32,
        sec_strength: i32,
        dir: i32,
        damping: i32,
        edges: CdefEdgeFlags,
        bitdepth_max: i32,
    ) {
        let have_left = edges & CDEF_HAVE_LEFT != 0;
        let have_right = edges & CDEF_HAVE_RIGHT != 0;
        let x_start: isize = if have_left { -2 } else { 0 };
        let x_end: isize = if have_right {
            W as isize + 2
        } else {
            W as isize
        };
        let row_w = (x_end - x_start) as usize;
        let src_w = if have_right { W + 2 } else { W };

        let mut tmp = [0i16; TMP_LEN];
        {
            let src_rows: [&[P]; H] = core::array::from_fn(|y| {
                let off = (base + y as isize * px_stride) as usize;
                &plane[off..off + src_w]
            });
            let top_rows = (edges & CDEF_HAVE_TOP != 0).then(|| {
                core::array::from_fn(|y| {
                    let off = (top_base + y as isize * px_stride + x_start) as usize;
                    &top[off..off + row_w]
                })
            });
            let bot_rows = (edges & CDEF_HAVE_BOTTOM != 0).then(|| {
                core::array::from_fn(|y| {
                    let off = (bot_base + y as isize * px_stride + x_start) as usize;
                    &bottom[off..off + row_w]
                })
            });
            let left_opt = have_left.then_some(left);
            pad_block::<P, W, H>(&mut tmp, src_rows, left_opt, top_rows, bot_rows, edges);
        }

        // Collect disjoint mutable slices for rows 0..H (supporting negative strides).
        let mut block = [[P::default(); W]; H];
        for (y, row) in block.iter_mut().enumerate() {
            let off = (base + y as isize * px_stride) as usize;
            row.copy_from_slice(&plane[off..off + W]);
        }
        let mut dst_rows: [&mut [P; W]; H] = block
            .iter_mut()
            .collect::<Vec<_>>()
            .try_into()
            .unwrap_or_else(|_| unreachable!());

        filter_block_from_padded::<P, W, H>(
            &mut dst_rows,
            &tmp,
            pri_strength,
            sec_strength,
            dir,
            damping,
            bitdepth_max,
        );

        for (y, row) in block.iter().enumerate() {
            let off = (base + y as isize * px_stride) as usize;
            plane[off..off + W].copy_from_slice(row);
        }
    }

    #[test]
    fn find_dir_detects_horizontal_and_vertical_edges_8_and_10_12bit() {
        // Horizontal stripes -> direction 2 (horizontal).
        let mut h_block_8 = [[0u8; 8]; 8];
        let mut h_block_10 = [[0u16; 8]; 8];
        let mut h_block_12 = [[0u16; 8]; 8];
        for y in 0..8 {
            let v8 = if y < 4 { 32u8 } else { 224u8 };
            for x in 0..8 {
                h_block_8[y][x] = v8;
                h_block_10[y][x] = u16::from(v8) << 2;
                h_block_12[y][x] = u16::from(v8) << 4;
            }
        }
        let rows8: [&[u8; 8]; 8] = core::array::from_fn(|y| &h_block_8[y]);
        let rows10: [&[u16; 8]; 8] = core::array::from_fn(|y| &h_block_10[y]);
        let rows12: [&[u16; 8]; 8] = core::array::from_fn(|y| &h_block_12[y]);
        let (dir8, var8) = find_dir(rows8, 255);
        let (dir10, var10) = find_dir(rows10, 1023);
        let (dir12, var12) = find_dir(rows12, 4095);
        assert_eq!(dir8, 2);
        assert!(var8 > 0);
        assert_eq!((dir10, var10), (dir8, var8));
        assert_eq!((dir12, var12), (dir8, var8));

        // Vertical stripes -> direction 6 (vertical).
        let mut v_block_8 = [[0u8; 8]; 8];
        for row in &mut v_block_8 {
            for (x, px) in row.iter_mut().enumerate() {
                *px = if x < 4 { 40 } else { 216 };
            }
        }
        let vrows: [&[u8; 8]; 8] = core::array::from_fn(|y| &v_block_8[y]);
        let (vdir, vvar) = find_dir(vrows, 255);
        assert_eq!(vdir, 6);
        assert_eq!(vvar, (176i32 * 4 * 176 * 4 * 8 * 105) as u32 >> 10);

        // Flat block -> variance 0.
        let flat = [[128u8; 8]; 8];
        let frows: [&[u8; 8]; 8] = core::array::from_fn(|y| &flat[y]);
        assert_eq!(find_dir(frows, 255), (0, 0));
    }

    #[test]
    fn filter_block_positive_and_negative_strides_match_all_shapes_and_edges() {
        const STRIDE: usize = 16;

        fn check_shape<P: CdefPixel, const W: usize, const H: usize>(bitdepth_max: i32, bpc: i32) {
            let mut seed = 0x1234_5678u32;
            let mut next = || {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                ((seed >> 16) as i32) & bitdepth_max
            };

            let bd_min_8 = bpc - 8;
            for edges in 0u32..16 {
                for dir in [0, 2, 5, 7] {
                    for (pri, sec) in [
                        (12 << bd_min_8, 2 << bd_min_8),
                        (10 << bd_min_8, 0),
                        (0, 4 << bd_min_8),
                    ] {
                        let damping = 5 + bd_min_8;
                        let mut pos_plane = vec![P::default(); STRIDE * 12];
                        let mut pos_top = vec![P::default(); STRIDE * 4];
                        let mut pos_bot = vec![P::default(); STRIDE * 4];
                        let mut left = [[P::default(); 2]; H];

                        for px in pos_plane
                            .iter_mut()
                            .chain(pos_top.iter_mut())
                            .chain(pos_bot.iter_mut())
                        {
                            *px = P::from_int(next());
                        }
                        for row in &mut left {
                            row[0] = P::from_int(next());
                            row[1] = P::from_int(next());
                        }

                        // Build vertically flipped copies for negative-stride filtering.
                        let mut neg_plane = vec![P::default(); STRIDE * 12];
                        for y in 0..12 {
                            let src = &pos_plane[y * STRIDE..(y + 1) * STRIDE];
                            let dst = &mut neg_plane[(11 - y) * STRIDE..(12 - y) * STRIDE];
                            dst.copy_from_slice(src);
                        }
                        let mut neg_top = vec![P::default(); STRIDE * 4];
                        let mut neg_bot = vec![P::default(); STRIDE * 4];
                        for y in 0..4 {
                            neg_top[(3 - y) * STRIDE..(4 - y) * STRIDE]
                                .copy_from_slice(&pos_top[y * STRIDE..(y + 1) * STRIDE]);
                            neg_bot[(3 - y) * STRIDE..(4 - y) * STRIDE]
                                .copy_from_slice(&pos_bot[y * STRIDE..(y + 1) * STRIDE]);
                        }

                        run_filter_block::<P, W, H>(
                            &mut pos_plane,
                            (2 * STRIDE + 4) as isize,
                            STRIDE as isize,
                            &left,
                            &pos_top,
                            (STRIDE + 4) as isize,
                            &pos_bot,
                            (STRIDE + 4) as isize,
                            pri,
                            sec,
                            dir,
                            damping,
                            edges,
                            bitdepth_max,
                        );
                        run_filter_block::<P, W, H>(
                            &mut neg_plane,
                            (9 * STRIDE + 4) as isize,
                            -(STRIDE as isize),
                            &left,
                            &neg_top,
                            (2 * STRIDE + 4) as isize,
                            &neg_bot,
                            (2 * STRIDE + 4) as isize,
                            pri,
                            sec,
                            dir,
                            damping,
                            edges,
                            bitdepth_max,
                        );

                        for y in 0..H {
                            let p_off = (2 + y) * STRIDE + 4;
                            let n_off = (9 - y) * STRIDE + 4;
                            for x in 0..W {
                                assert_eq!(
                                    pos_plane[p_off + x].into(),
                                    neg_plane[n_off + x].into(),
                                    "mismatch at ({x}, {y}) W={W} H={H} bpc={bpc} edges={edges:#x} dir={dir}"
                                );
                            }
                        }
                    }
                }
            }
        }

        check_shape::<u8, 8, 8>(255, 8);
        check_shape::<u8, 4, 8>(255, 8);
        check_shape::<u8, 4, 4>(255, 8);
        check_shape::<u16, 8, 8>(1023, 10);
        check_shape::<u16, 4, 8>(1023, 10);
        check_shape::<u16, 4, 4>(1023, 10);
        check_shape::<u16, 8, 8>(4095, 12);
        check_shape::<u16, 4, 8>(4095, 12);
        check_shape::<u16, 4, 4>(4095, 12);
    }

    #[test]
    fn filter_block_preserves_constant_plane_without_overflow_or_underflow() {
        for &(val, bd_max) in &[(0u16, 1023), (1023, 1023), (0, 4095), (4095, 4095)] {
            let mut plane = vec![val; 16 * 12];
            let top = vec![val; 16 * 4];
            let bot = vec![val; 16 * 4];
            let left = [[val; 2]; 8];
            let bd_min_8 = u16::bitdepth_min_8(bd_max);
            for edges in [0, 0xf] {
                run_filter_block::<u16, 8, 8>(
                    &mut plane,
                    (2 * 16 + 4) as isize,
                    16,
                    &left,
                    &top,
                    (16 + 4) as isize,
                    &bot,
                    (16 + 4) as isize,
                    15 << bd_min_8,
                    4 << bd_min_8,
                    3,
                    6 + bd_min_8,
                    edges,
                    bd_max,
                );
                assert!(plane.iter().all(|&p| p == val));
            }
        }
    }
}
