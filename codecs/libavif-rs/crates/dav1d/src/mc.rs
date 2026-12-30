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

//! Safe, bit-depth-generic scalar motion compensation kernels.
//!
//! Ported and deduplicated from upstream `dav1d/src/mc_tmpl.c` for both 8-bit
//! (`u8`) and 10/12-bit (`u16`) samples. Thin `extern "C"` DSP adapters live in
//! [`crate::mc_dsp`], [`crate::b8::mc_tmpl`], and [`crate::b16::mc_tmpl`].

#![forbid(unsafe_code)]

use core::mem::MaybeUninit;

use crate::common::tables::{
    dav1d_mc_subpel_filters, dav1d_mc_warp_filter, dav1d_obmc_masks, dav1d_resize_filter,
};

/// Sample type for motion compensation: `u8` (8-bit) or `u16` (10/12-bit).
pub(crate) trait McPixel: Copy + Into<i32> {
    /// Offset subtracted from `prep_*` intermediate values to stay within `i16`.
    const PREP_BIAS: i32;

    /// Returns the active bit depth (8, 10, or 12) for `bitdepth_max`.
    fn bitdepth(bitdepth_max: i32) -> i32;

    /// Returns `intermediate_bits` (4 for 8/10-bit, 2 for 12-bit).
    fn intermediate_bits(bitdepth_max: i32) -> i32;

    /// Converts a value already known to be within the sample range.
    fn from_i32(v: i32) -> Self;

    /// Clamps `v` into `0..=bitdepth_max` and converts to `Self`.
    fn clip(v: i32, bitdepth_max: i32) -> Self;
}

impl McPixel for u8 {
    const PREP_BIAS: i32 = 0;

    #[inline(always)]
    fn bitdepth(_bitdepth_max: i32) -> i32 {
        8
    }

    #[inline(always)]
    fn intermediate_bits(_bitdepth_max: i32) -> i32 {
        4
    }

    #[inline(always)]
    fn from_i32(v: i32) -> Self {
        v as u8
    }

    #[inline(always)]
    fn clip(v: i32, _bitdepth_max: i32) -> Self {
        v.clamp(0, 255) as u8
    }
}

impl McPixel for u16 {
    const PREP_BIAS: i32 = 8192;

    #[inline(always)]
    fn bitdepth(bitdepth_max: i32) -> i32 {
        32 - (bitdepth_max as u32).leading_zeros() as i32
    }

    #[inline(always)]
    fn intermediate_bits(bitdepth_max: i32) -> i32 {
        14 - Self::bitdepth(bitdepth_max)
    }

    #[inline(always)]
    fn from_i32(v: i32) -> Self {
        v as u16
    }

    #[inline(always)]
    fn clip(v: i32, bitdepth_max: i32) -> Self {
        v.clamp(0, bitdepth_max) as u16
    }
}

#[inline(always)]
fn subpel_filter_h(mx: i32, w: usize, filter_type: i32) -> Option<&'static [i8; 8]> {
    if mx == 0 {
        None
    } else if w > 4 {
        Some(&dav1d_mc_subpel_filters.0[(filter_type & 3) as usize][(mx - 1) as usize])
    } else {
        Some(&dav1d_mc_subpel_filters.0[(3 + (filter_type & 1)) as usize][(mx - 1) as usize])
    }
}

#[inline(always)]
fn subpel_filter_v(my: i32, h: usize, filter_type: i32) -> Option<&'static [i8; 8]> {
    if my == 0 {
        None
    } else if h > 4 {
        Some(&dav1d_mc_subpel_filters.0[(filter_type >> 2) as usize][(my - 1) as usize])
    } else {
        Some(&dav1d_mc_subpel_filters.0[(3 + ((filter_type >> 2) & 1)) as usize][(my - 1) as usize])
    }
}

#[inline(always)]
fn dot8_pixels<P: McPixel>(f: &[i8; 8], s: &[P]) -> i32 {
    let s = &s[..8];
    i32::from(f[0]) * s[0].into()
        + i32::from(f[1]) * s[1].into()
        + i32::from(f[2]) * s[2].into()
        + i32::from(f[3]) * s[3].into()
        + i32::from(f[4]) * s[4].into()
        + i32::from(f[5]) * s[5].into()
        + i32::from(f[6]) * s[6].into()
        + i32::from(f[7]) * s[7].into()
}

#[inline(always)]
fn dot8_col_pixels<P: McPixel>(f: &[i8; 8], rows: &[&[P]], y: usize, x: usize) -> i32 {
    i32::from(f[0]) * rows[y][x].into()
        + i32::from(f[1]) * rows[y + 1][x].into()
        + i32::from(f[2]) * rows[y + 2][x].into()
        + i32::from(f[3]) * rows[y + 3][x].into()
        + i32::from(f[4]) * rows[y + 4][x].into()
        + i32::from(f[5]) * rows[y + 5][x].into()
        + i32::from(f[6]) * rows[y + 6][x].into()
        + i32::from(f[7]) * rows[y + 7][x].into()
}

#[inline(always)]
fn dot8_mid_col<const W: usize>(f: &[i8; 8], mid: &[[i16; W]], y: usize, x: usize) -> i32 {
    i32::from(f[0]) * i32::from(mid[y][x])
        + i32::from(f[1]) * i32::from(mid[y + 1][x])
        + i32::from(f[2]) * i32::from(mid[y + 2][x])
        + i32::from(f[3]) * i32::from(mid[y + 3][x])
        + i32::from(f[4]) * i32::from(mid[y + 4][x])
        + i32::from(f[5]) * i32::from(mid[y + 5][x])
        + i32::from(f[6]) * i32::from(mid[y + 6][x])
        + i32::from(f[7]) * i32::from(mid[y + 7][x])
}

#[inline(always)]
fn dot8_ring_col(f: &[i8; 8], mid: &[[i16; 128]; 8], ring: &[usize; 8], x: usize) -> i32 {
    i32::from(f[0]) * i32::from(mid[ring[0]][x])
        + i32::from(f[1]) * i32::from(mid[ring[1]][x])
        + i32::from(f[2]) * i32::from(mid[ring[2]][x])
        + i32::from(f[3]) * i32::from(mid[ring[3]][x])
        + i32::from(f[4]) * i32::from(mid[ring[4]][x])
        + i32::from(f[5]) * i32::from(mid[ring[5]][x])
        + i32::from(f[6]) * i32::from(mid[ring[6]][x])
        + i32::from(f[7]) * i32::from(mid[ring[7]][x])
}

/// Copies `h` rows of `w` samples from `src` into `dst`.
pub(crate) fn put<P: McPixel>(dst: &mut [&mut [MaybeUninit<P>]], src: &[&[P]]) {
    for (dst_row, src_row) in dst.iter_mut().zip(src.iter()) {
        for (d, &s) in dst_row.iter_mut().zip(src_row.iter()) {
            d.write(s);
        }
    }
}

/// Shifts `h` rows of `w` samples into `tmp` with `PREP_BIAS` subtracted.
pub(crate) fn prep<P: McPixel>(
    tmp: &mut [MaybeUninit<i16>],
    src: &[&[P]],
    w: usize,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    for (tmp_row, src_row) in tmp.chunks_exact_mut(w).zip(src.iter()) {
        for (t, &s) in tmp_row.iter_mut().zip(src_row.iter()) {
            t.write(((s.into() << ib) - P::PREP_BIAS) as i16);
        }
    }
}

/// 8-tap subpel motion compensation writing directly to `dst`.
///
/// `src` rows already include the `-3` vertical tap offset when `my != 0`
/// (`h + 7` rows) and the `-3` horizontal tap offset when `mx != 0` (`w + 7`
/// samples per row).
#[allow(clippy::too_many_arguments)]
pub(crate) fn put_8tap<P: McPixel>(
    dst: &mut [&mut [MaybeUninit<P>]],
    src: &[&[P]],
    w: usize,
    h: usize,
    mx: i32,
    my: i32,
    filter_type: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let h_shift = 6 - ib;
    let h_rnd = (1 << h_shift) >> 1;
    let intermediate_rnd = 32 + h_rnd;
    let fh = subpel_filter_h(mx, w, filter_type);
    let fv = subpel_filter_v(my, h, filter_type);

    match (fh, fv) {
        (Some(fh), Some(fv)) => {
            let mut mid = [[0i16; 128]; 135];
            let tmp_h = h + 7;
            for (mid_row, src_row) in mid[..tmp_h].iter_mut().zip(src[..tmp_h].iter()) {
                for (x, m) in mid_row[..w].iter_mut().enumerate() {
                    *m = ((dot8_pixels(fh, &src_row[x..]) + h_rnd) >> h_shift) as i16;
                }
            }
            let v_shift = 6 + ib;
            let v_rnd = (1 << v_shift) >> 1;
            for (y, dst_row) in dst[..h].iter_mut().enumerate() {
                for (x, d) in dst_row[..w].iter_mut().enumerate() {
                    let sum = dot8_mid_col(fv, &mid, y, x);
                    d.write(P::clip((sum + v_rnd) >> v_shift, bitdepth_max));
                }
            }
        }
        (Some(fh), None) => {
            for (dst_row, src_row) in dst[..h].iter_mut().zip(src[..h].iter()) {
                for (x, d) in dst_row[..w].iter_mut().enumerate() {
                    let sum = dot8_pixels(fh, &src_row[x..]);
                    d.write(P::clip((sum + intermediate_rnd) >> 6, bitdepth_max));
                }
            }
        }
        (None, Some(fv)) => {
            let v_rnd = (1 << 6) >> 1;
            for (y, dst_row) in dst[..h].iter_mut().enumerate() {
                for (x, d) in dst_row[..w].iter_mut().enumerate() {
                    let sum = dot8_col_pixels(fv, src, y, x);
                    d.write(P::clip((sum + v_rnd) >> 6, bitdepth_max));
                }
            }
        }
        (None, None) => put(&mut dst[..h], &src[..h]),
    }
}

/// Scaled 8-tap subpel motion compensation writing directly to `dst`.
///
/// `src` starts at relative row `-3` and column `-3`, covering all rows and
/// columns stepped by `(mx, my, dx, dy)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn put_8tap_scaled<P: McPixel>(
    dst: &mut [&mut [MaybeUninit<P>]],
    src: &[&[P]],
    w: usize,
    h: usize,
    mx: i32,
    mut my: i32,
    dx: i32,
    dy: i32,
    filter_type: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let intermediate_rnd = (1 << ib) >> 1;
    let h_shift = 6 - ib;
    let h_rnd = (1 << h_shift) >> 1;
    let v_shift = 6 + ib;
    let v_rnd = (1 << v_shift) >> 1;

    let mut mid = [[0i16; 128]; 8];
    let mut ring = [0usize, 1, 2, 3, 4, 5, 6, 7];
    let mut in_y: i32 = -8;
    let mut src_row_idx: usize = 0;

    for dst_row in dst[..h].iter_mut() {
        let src_y = my >> 10;
        let fv = subpel_filter_v((my & 0x3ff) >> 6, h, filter_type);

        while in_y < src_y {
            let mut imx = mx;
            let mut ioff: usize = 0;
            ring.rotate_left(1);
            let mid_row = &mut mid[ring[7]][..w];
            let src_row = src[src_row_idx];
            for m in mid_row.iter_mut() {
                let fh = subpel_filter_h(imx >> 6, w, filter_type);
                *m = if let Some(fh) = fh {
                    ((dot8_pixels(fh, &src_row[ioff..]) + h_rnd) >> h_shift) as i16
                } else {
                    (src_row[ioff + 3].into() << ib) as i16
                };
                imx += dx;
                ioff = (ioff as isize + (imx >> 10) as isize) as usize;
                imx &= 0x3ff;
            }
            src_row_idx += 1;
            in_y += 1;
        }

        if let Some(fv) = fv {
            for (x, d) in dst_row[..w].iter_mut().enumerate() {
                let sum = dot8_ring_col(fv, &mid, &ring, x);
                d.write(P::clip((sum + v_rnd) >> v_shift, bitdepth_max));
            }
        } else {
            let center = &mid[ring[3]][..w];
            for (d, &m) in dst_row[..w].iter_mut().zip(center.iter()) {
                d.write(P::clip(
                    (i32::from(m) + intermediate_rnd) >> ib,
                    bitdepth_max,
                ));
            }
        }
        my += dy;
    }
}

/// 8-tap subpel motion compensation writing intermediate `i16` values to `tmp`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prep_8tap<P: McPixel>(
    tmp: &mut [MaybeUninit<i16>],
    src: &[&[P]],
    w: usize,
    h: usize,
    mx: i32,
    my: i32,
    filter_type: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let h_shift = 6 - ib;
    let h_rnd = (1 << h_shift) >> 1;
    let fh = subpel_filter_h(mx, w, filter_type);
    let fv = subpel_filter_v(my, h, filter_type);

    match (fh, fv) {
        (Some(fh), Some(fv)) => {
            let mut mid = [[0i16; 128]; 135];
            let tmp_h = h + 7;
            for (mid_row, src_row) in mid[..tmp_h].iter_mut().zip(src[..tmp_h].iter()) {
                for (x, m) in mid_row[..w].iter_mut().enumerate() {
                    *m = ((dot8_pixels(fh, &src_row[x..]) + h_rnd) >> h_shift) as i16;
                }
            }
            let v_rnd = (1 << 6) >> 1;
            for (y, tmp_row) in tmp[..w * h].chunks_exact_mut(w).enumerate() {
                for (x, out) in tmp_row.iter_mut().enumerate() {
                    let t = ((dot8_mid_col(fv, &mid, y, x) + v_rnd) >> 6) - P::PREP_BIAS;
                    assert!(
                        (i32::from(i16::MIN)..=i32::from(i16::MAX)).contains(&t),
                        "t >= INT16_MIN && t <= INT16_MAX"
                    );
                    out.write(t as i16);
                }
            }
        }
        (Some(fh), None) => {
            for (tmp_row, src_row) in tmp[..w * h].chunks_exact_mut(w).zip(src[..h].iter()) {
                for (x, out) in tmp_row.iter_mut().enumerate() {
                    let v = ((dot8_pixels(fh, &src_row[x..]) + h_rnd) >> h_shift) - P::PREP_BIAS;
                    out.write(v as i16);
                }
            }
        }
        (None, Some(fv)) => {
            for (y, tmp_row) in tmp[..w * h].chunks_exact_mut(w).enumerate() {
                for (x, out) in tmp_row.iter_mut().enumerate() {
                    let v = ((dot8_col_pixels(fv, src, y, x) + h_rnd) >> h_shift) - P::PREP_BIAS;
                    out.write(v as i16);
                }
            }
        }
        (None, None) => prep(&mut tmp[..w * h], &src[..h], w, bitdepth_max),
    }
}

/// Scaled 8-tap subpel motion compensation writing intermediate `i16` values to `tmp`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prep_8tap_scaled<P: McPixel>(
    tmp: &mut [MaybeUninit<i16>],
    src: &[&[P]],
    w: usize,
    h: usize,
    mx: i32,
    mut my: i32,
    dx: i32,
    dy: i32,
    filter_type: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let h_shift = 6 - ib;
    let h_rnd = (1 << h_shift) >> 1;
    let v_rnd = (1 << 6) >> 1;

    let mut mid = [[0i16; 128]; 8];
    let mut ring = [0usize, 1, 2, 3, 4, 5, 6, 7];
    let mut in_y: i32 = -8;
    let mut src_row_idx: usize = 0;

    for tmp_row in tmp[..w * h].chunks_exact_mut(w) {
        let src_y = my >> 10;
        let fv = subpel_filter_v((my & 0x3ff) >> 6, h, filter_type);

        while in_y < src_y {
            let mut imx = mx;
            let mut ioff: usize = 0;
            ring.rotate_left(1);
            let mid_row = &mut mid[ring[7]][..w];
            let src_row = src[src_row_idx];
            for m in mid_row.iter_mut() {
                let fh = subpel_filter_h(imx >> 6, w, filter_type);
                *m = if let Some(fh) = fh {
                    ((dot8_pixels(fh, &src_row[ioff..]) + h_rnd) >> h_shift) as i16
                } else {
                    (src_row[ioff + 3].into() << ib) as i16
                };
                imx += dx;
                ioff = (ioff as isize + (imx >> 10) as isize) as usize;
                imx &= 0x3ff;
            }
            src_row_idx += 1;
            in_y += 1;
        }

        if let Some(fv) = fv {
            for (x, out) in tmp_row.iter_mut().enumerate() {
                let v = ((dot8_ring_col(fv, &mid, &ring, x) + v_rnd) >> 6) - P::PREP_BIAS;
                out.write(v as i16);
            }
        } else {
            let center = &mid[ring[3]][..w];
            for (out, &m) in tmp_row.iter_mut().zip(center.iter()) {
                out.write((i32::from(m) - P::PREP_BIAS) as i16);
            }
        }
        my += dy;
    }
}

/// Bilinear subpel motion compensation writing directly to `dst`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn put_bilin<P: McPixel>(
    dst: &mut [&mut [MaybeUninit<P>]],
    src: &[&[P]],
    w: usize,
    h: usize,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let intermediate_rnd = (1 << ib) >> 1;
    let h_shift = 4 - ib;
    let h_rnd = (1 << h_shift) >> 1;

    if mx != 0 {
        if my != 0 {
            let mut mid = [[0i16; 128]; 129];
            let tmp_h = h + 1;
            for (mid_row, src_row) in mid[..tmp_h].iter_mut().zip(src[..tmp_h].iter()) {
                for (x, m) in mid_row[..w].iter_mut().enumerate() {
                    let s0 = src_row[x].into();
                    let s1 = src_row[x + 1].into();
                    *m = ((16 * s0 + mx * (s1 - s0) + h_rnd) >> h_shift) as i16;
                }
            }
            let v_shift = 4 + ib;
            let v_rnd = (1 << v_shift) >> 1;
            for (y, dst_row) in dst[..h].iter_mut().enumerate() {
                let m0_row = &mid[y][..w];
                let m1_row = &mid[y + 1][..w];
                for ((d, &m0), &m1) in dst_row[..w]
                    .iter_mut()
                    .zip(m0_row.iter())
                    .zip(m1_row.iter())
                {
                    let m0 = i32::from(m0);
                    let m1 = i32::from(m1);
                    d.write(P::clip(
                        (16 * m0 + my * (m1 - m0) + v_rnd) >> v_shift,
                        bitdepth_max,
                    ));
                }
            }
        } else {
            for (dst_row, src_row) in dst[..h].iter_mut().zip(src[..h].iter()) {
                for (x, d) in dst_row[..w].iter_mut().enumerate() {
                    let s0 = src_row[x].into();
                    let s1 = src_row[x + 1].into();
                    let px = (16 * s0 + mx * (s1 - s0) + h_rnd) >> h_shift;
                    d.write(P::clip((px + intermediate_rnd) >> ib, bitdepth_max));
                }
            }
        }
    } else if my != 0 {
        let v_rnd = (1 << 4) >> 1;
        for (y, dst_row) in dst[..h].iter_mut().enumerate() {
            let s0_row = &src[y][..w];
            let s1_row = &src[y + 1][..w];
            for ((d, &s0), &s1) in dst_row[..w]
                .iter_mut()
                .zip(s0_row.iter())
                .zip(s1_row.iter())
            {
                let s0 = s0.into();
                let s1 = s1.into();
                d.write(P::clip(
                    (16 * s0 + my * (s1 - s0) + v_rnd) >> 4,
                    bitdepth_max,
                ));
            }
        }
    } else {
        put(&mut dst[..h], &src[..h]);
    }
}

/// Scaled bilinear subpel motion compensation writing directly to `dst`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn put_bilin_scaled<P: McPixel>(
    dst: &mut [&mut [MaybeUninit<P>]],
    src: &[&[P]],
    w: usize,
    h: usize,
    mx: i32,
    mut my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let h_shift = 4 - ib;
    let h_rnd = (1 << h_shift) >> 1;
    let v_shift = 4 + ib;
    let v_rnd = (1 << v_shift) >> 1;

    let mut mid = [[0i16; 128]; 2];
    let mut in_y: i32 = -2;
    let mut src_row_idx: usize = 0;

    for dst_row in dst[..h].iter_mut() {
        let y = my >> 10;
        let dmy = my & 0x3ff;
        while in_y < y {
            let mut imx = mx;
            let mut ioff: usize = 0;
            let mid_row = &mut mid[(in_y & 1) as usize][..w];
            let src_row = src[src_row_idx];
            for m in mid_row.iter_mut() {
                let s0 = src_row[ioff].into();
                let s1 = src_row[ioff + 1].into();
                *m = ((16 * s0 + (imx >> 6) * (s1 - s0) + h_rnd) >> h_shift) as i16;
                imx += dx;
                ioff = (ioff as isize + (imx >> 10) as isize) as usize;
                imx &= 0x3ff;
            }
            src_row_idx += 1;
            in_y += 1;
        }
        let mid1 = &mid[(y & 1) as usize][..w];
        let mid2 = &mid[((y + 1) & 1) as usize][..w];
        let my_f = dmy >> 6;
        for ((d, &m1), &m2) in dst_row[..w].iter_mut().zip(mid1.iter()).zip(mid2.iter()) {
            let m1 = i32::from(m1);
            let m2 = i32::from(m2);
            d.write(P::clip(
                (16 * m1 + my_f * (m2 - m1) + v_rnd) >> v_shift,
                bitdepth_max,
            ));
        }
        my += dy;
    }
}

/// Bilinear subpel motion compensation writing intermediate `i16` values to `tmp`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prep_bilin<P: McPixel>(
    tmp: &mut [MaybeUninit<i16>],
    src: &[&[P]],
    w: usize,
    h: usize,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let h_shift = 4 - ib;
    let h_rnd = (1 << h_shift) >> 1;

    if mx != 0 {
        if my != 0 {
            let mut mid = [[0i16; 128]; 129];
            let tmp_h = h + 1;
            for (mid_row, src_row) in mid[..tmp_h].iter_mut().zip(src[..tmp_h].iter()) {
                for (x, m) in mid_row[..w].iter_mut().enumerate() {
                    let s0 = src_row[x].into();
                    let s1 = src_row[x + 1].into();
                    *m = ((16 * s0 + mx * (s1 - s0) + h_rnd) >> h_shift) as i16;
                }
            }
            let v_rnd = (1 << 4) >> 1;
            for (y, tmp_row) in tmp[..w * h].chunks_exact_mut(w).enumerate() {
                let m0_row = &mid[y][..w];
                let m1_row = &mid[y + 1][..w];
                for ((out, &m0), &m1) in tmp_row.iter_mut().zip(m0_row.iter()).zip(m1_row.iter()) {
                    let m0 = i32::from(m0);
                    let m1 = i32::from(m1);
                    out.write((((16 * m0 + my * (m1 - m0) + v_rnd) >> 4) - P::PREP_BIAS) as i16);
                }
            }
        } else {
            for (tmp_row, src_row) in tmp[..w * h].chunks_exact_mut(w).zip(src[..h].iter()) {
                for (x, out) in tmp_row.iter_mut().enumerate() {
                    let s0 = src_row[x].into();
                    let s1 = src_row[x + 1].into();
                    let v = ((16 * s0 + mx * (s1 - s0) + h_rnd) >> h_shift) - P::PREP_BIAS;
                    out.write(v as i16);
                }
            }
        }
    } else if my != 0 {
        for (y, tmp_row) in tmp[..w * h].chunks_exact_mut(w).enumerate() {
            let s0_row = &src[y][..w];
            let s1_row = &src[y + 1][..w];
            for ((out, &s0), &s1) in tmp_row.iter_mut().zip(s0_row.iter()).zip(s1_row.iter()) {
                let s0 = s0.into();
                let s1 = s1.into();
                let v = ((16 * s0 + my * (s1 - s0) + h_rnd) >> h_shift) - P::PREP_BIAS;
                out.write(v as i16);
            }
        }
    } else {
        prep(&mut tmp[..w * h], &src[..h], w, bitdepth_max);
    }
}

/// Scaled bilinear subpel motion compensation writing intermediate `i16` values to `tmp`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prep_bilin_scaled<P: McPixel>(
    tmp: &mut [MaybeUninit<i16>],
    src: &[&[P]],
    w: usize,
    h: usize,
    mx: i32,
    mut my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let h_shift = 4 - ib;
    let h_rnd = (1 << h_shift) >> 1;
    let v_rnd = (1 << 4) >> 1;

    let mut mid = [[0i16; 128]; 2];
    let mut in_y: i32 = -2;
    let mut src_row_idx: usize = 0;

    for tmp_row in tmp[..w * h].chunks_exact_mut(w) {
        let y = my >> 10;
        let dmy = my & 0x3ff;
        while in_y < y {
            let mut imx = mx;
            let mut ioff: usize = 0;
            let mid_row = &mut mid[(in_y & 1) as usize][..w];
            let src_row = src[src_row_idx];
            for m in mid_row.iter_mut() {
                let s0 = src_row[ioff].into();
                let s1 = src_row[ioff + 1].into();
                *m = ((16 * s0 + (imx >> 6) * (s1 - s0) + h_rnd) >> h_shift) as i16;
                imx += dx;
                ioff = (ioff as isize + (imx >> 10) as isize) as usize;
                imx &= 0x3ff;
            }
            src_row_idx += 1;
            in_y += 1;
        }
        let mid1 = &mid[(y & 1) as usize][..w];
        let mid2 = &mid[((y + 1) & 1) as usize][..w];
        let my_f = dmy >> 6;
        for ((out, &m1), &m2) in tmp_row.iter_mut().zip(mid1.iter()).zip(mid2.iter()) {
            let m1 = i32::from(m1);
            let m2 = i32::from(m2);
            out.write((((16 * m1 + my_f * (m2 - m1) + v_rnd) >> 4) - P::PREP_BIAS) as i16);
        }
        my += dy;
    }
}

/// Averages two `prep_*` prediction blocks into `dst`.
pub(crate) fn avg<P: McPixel>(
    dst: &mut [&mut [MaybeUninit<P>]],
    tmp1: &[i16],
    tmp2: &[i16],
    w: usize,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let sh = ib + 1;
    let rnd = (1 << ib) + P::PREP_BIAS * 2;
    for ((dst_row, t1_row), t2_row) in dst
        .iter_mut()
        .zip(tmp1.chunks_exact(w))
        .zip(tmp2.chunks_exact(w))
    {
        for ((d, &t1), &t2) in dst_row[..w]
            .iter_mut()
            .zip(t1_row.iter())
            .zip(t2_row.iter())
        {
            d.write(P::clip(
                (i32::from(t1) + i32::from(t2) + rnd) >> sh,
                bitdepth_max,
            ));
        }
    }
}

/// Weighted average of two `prep_*` prediction blocks into `dst`.
pub(crate) fn w_avg<P: McPixel>(
    dst: &mut [&mut [MaybeUninit<P>]],
    tmp1: &[i16],
    tmp2: &[i16],
    w: usize,
    weight: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let sh = ib + 4;
    let rnd = (8 << ib) + P::PREP_BIAS * 16;
    let w2 = 16 - weight;
    for ((dst_row, t1_row), t2_row) in dst
        .iter_mut()
        .zip(tmp1.chunks_exact(w))
        .zip(tmp2.chunks_exact(w))
    {
        for ((d, &t1), &t2) in dst_row[..w]
            .iter_mut()
            .zip(t1_row.iter())
            .zip(t2_row.iter())
        {
            d.write(P::clip(
                (i32::from(t1) * weight + i32::from(t2) * w2 + rnd) >> sh,
                bitdepth_max,
            ));
        }
    }
}

/// Blends two `prep_*` prediction blocks with a per-sample weight `mask`.
pub(crate) fn mask<P: McPixel>(
    dst: &mut [&mut [MaybeUninit<P>]],
    tmp1: &[i16],
    tmp2: &[i16],
    w: usize,
    mask: &[u8],
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let sh = ib + 6;
    let rnd = (32 << ib) + P::PREP_BIAS * 64;
    for (((dst_row, t1_row), t2_row), mask_row) in dst
        .iter_mut()
        .zip(tmp1.chunks_exact(w))
        .zip(tmp2.chunks_exact(w))
        .zip(mask.chunks_exact(w))
    {
        for (((d, &t1), &t2), &m) in dst_row[..w]
            .iter_mut()
            .zip(t1_row.iter())
            .zip(t2_row.iter())
            .zip(mask_row.iter())
        {
            let m = i32::from(m);
            d.write(P::clip(
                (i32::from(t1) * m + i32::from(t2) * (64 - m) + rnd) >> sh,
                bitdepth_max,
            ));
        }
    }
}

/// Computes a difference-weighted compound prediction into `dst` and writes the
/// subsampled (444/422/420) blending mask into `mask`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn w_mask<P: McPixel>(
    dst: &mut [&mut [MaybeUninit<P>]],
    tmp1: &[i16],
    tmp2: &[i16],
    w: usize,
    mask: &mut [MaybeUninit<u8>],
    sign: i32,
    ss_hor: bool,
    ss_ver: bool,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let bitdepth = P::bitdepth(bitdepth_max);
    let sh = ib + 6;
    let rnd = (32 << ib) + P::PREP_BIAS * 64;
    let mask_sh = bitdepth + ib - 4;
    let mask_rnd = 1 << (mask_sh - 5);

    let eval = |t1: i16, t2: i16| -> (i32, P) {
        let t2 = i32::from(t2);
        let diff = i32::from(t1) - t2;
        let m = (38 + ((diff.abs() + mask_rnd) >> mask_sh)).min(64);
        let px = P::clip((diff * m + t2 * 64 + rnd) >> sh, bitdepth_max);
        (m, px)
    };

    match (ss_hor, ss_ver) {
        (false, false) => {
            for (((dst_row, t1_row), t2_row), mask_row) in dst
                .iter_mut()
                .zip(tmp1.chunks_exact(w))
                .zip(tmp2.chunks_exact(w))
                .zip(mask.chunks_exact_mut(w))
            {
                for (((d, &t1), &t2), out_m) in dst_row[..w]
                    .iter_mut()
                    .zip(t1_row.iter())
                    .zip(t2_row.iter())
                    .zip(mask_row.iter_mut())
                {
                    let (m, px) = eval(t1, t2);
                    d.write(px);
                    out_m.write(m as u8);
                }
            }
        }
        (true, false) => {
            assert_eq!(w & 1, 0, "w_mask_422 requires even width");
            let mw = w >> 1;
            for (((dst_row, t1_row), t2_row), mask_row) in dst
                .iter_mut()
                .zip(tmp1.chunks_exact(w))
                .zip(tmp2.chunks_exact(w))
                .zip(mask.chunks_exact_mut(mw))
            {
                for (k, out_m) in mask_row.iter_mut().enumerate() {
                    let x = k * 2;
                    let (m, px0) = eval(t1_row[x], t2_row[x]);
                    let (n, px1) = eval(t1_row[x + 1], t2_row[x + 1]);
                    dst_row[x].write(px0);
                    dst_row[x + 1].write(px1);
                    out_m.write(((m + n + 1 - sign) >> 1) as u8);
                }
            }
        }
        (true, true) => {
            assert_eq!(w & 1, 0, "w_mask_420 requires even width");
            assert_eq!(dst.len() & 1, 0, "w_mask_420 requires even height");
            let mw = w >> 1;
            for ((([dst0, dst1], t1_pair), t2_pair), mask_row) in dst
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(tmp1.chunks_exact(w * 2))
                .zip(tmp2.chunks_exact(w * 2))
                .zip(mask.chunks_exact_mut(mw))
            {
                let (t1_0, t1_1) = t1_pair.split_at(w);
                let (t2_0, t2_1) = t2_pair.split_at(w);
                for (k, out_m) in mask_row.iter_mut().enumerate() {
                    let x = k * 2;
                    let (m0, px00) = eval(t1_0[x], t2_0[x]);
                    let (n0, px01) = eval(t1_0[x + 1], t2_0[x + 1]);
                    let (m1, px10) = eval(t1_1[x], t2_1[x]);
                    let (n1, px11) = eval(t1_1[x + 1], t2_1[x + 1]);
                    dst0[x].write(px00);
                    dst0[x + 1].write(px01);
                    dst1[x].write(px10);
                    dst1[x + 1].write(px11);
                    out_m.write(((m0 + n0 + m1 + n1 + 2 - sign) >> 2) as u8);
                }
            }
        }
        (false, true) => unreachable!("unsupported chroma subsampling (ss_hor=false, ss_ver=true)"),
    }
}

/// Blends `tmp` into initialized `dst` in place using per-sample `mask`.
pub(crate) fn blend<P: McPixel>(dst: &mut [&mut [P]], tmp: &[P], w: usize, mask: &[u8]) {
    for ((dst_row, tmp_row), mask_row) in dst
        .iter_mut()
        .zip(tmp.chunks_exact(w))
        .zip(mask.chunks_exact(w))
    {
        for ((d, &t), &m) in dst_row[..w]
            .iter_mut()
            .zip(tmp_row.iter())
            .zip(mask_row.iter())
        {
            let m = i32::from(m);
            *d = P::from_i32(((*d).into() * (64 - m) + t.into() * m + 32) >> 6);
        }
    }
}

/// OBMC vertical blend of `tmp_rows` into initialized `dst` in place.
///
/// Each row of `dst` and `tmp_rows` has length `w_eff = (w * 3) >> 2`.
pub(crate) fn blend_v<P: McPixel>(dst: &mut [&mut [P]], tmp_rows: &[&[P]], w: usize) {
    let w_eff = (w * 3) >> 2;
    let mask = &dav1d_obmc_masks.0[w..w + w_eff];
    for (dst_row, tmp_row) in dst.iter_mut().zip(tmp_rows.iter()) {
        for ((d, &t), &m) in dst_row[..w_eff]
            .iter_mut()
            .zip(tmp_row[..w_eff].iter())
            .zip(mask.iter())
        {
            let m = i32::from(m);
            *d = P::from_i32(((*d).into() * (64 - m) + t.into() * m + 32) >> 6);
        }
    }
}

/// OBMC horizontal blend of `tmp` into initialized `dst` in place.
///
/// `dst` has `h_eff = (h * 3) >> 2` rows of length `w`, and `tmp` has
/// `h_eff * w` samples.
pub(crate) fn blend_h<P: McPixel>(dst: &mut [&mut [P]], tmp: &[P], w: usize, h: usize) {
    let h_eff = (h * 3) >> 2;
    let mask = &dav1d_obmc_masks.0[h..h + h_eff];
    for ((dst_row, tmp_row), &m) in dst[..h_eff]
        .iter_mut()
        .zip(tmp.chunks_exact(w))
        .zip(mask.iter())
    {
        let m = i32::from(m);
        for (d, &t) in dst_row[..w].iter_mut().zip(tmp_row.iter()) {
            *d = P::from_i32(((*d).into() * (64 - m) + t.into() * m + 32) >> 6);
        }
    }
}

#[inline(always)]
fn warp_affine_horiz<P: McPixel>(
    src: &[&[P]; 15],
    abcd: &[i16; 4],
    mut mx: i32,
    ib: i32,
) -> [[i16; 8]; 15] {
    let h_shift = 7 - ib;
    let h_rnd = (1 << h_shift) >> 1;
    let a = i32::from(abcd[0]);
    let b = i32::from(abcd[1]);
    let mut mid = [[0i16; 8]; 15];

    for (mid_row, src_row) in mid.iter_mut().zip(src.iter()) {
        let mut tmx = mx;
        for (x, m) in mid_row.iter_mut().enumerate() {
            let filter = &dav1d_mc_warp_filter.0[(64 + ((tmx + 512) >> 10)) as usize];
            *m = ((dot8_pixels(filter, &src_row[x..]) + h_rnd) >> h_shift) as i16;
            tmx += a;
        }
        mx += b;
    }
    mid
}

/// 8x8 affine warp writing directly to `dst`.
///
/// `src` holds the 15x15 neighborhood starting at `(-3, -3)` relative to the
/// block origin.
pub(crate) fn warp_affine_8x8<P: McPixel>(
    dst: &mut [&mut [MaybeUninit<P>]; 8],
    src: &[&[P]; 15],
    abcd: &[i16; 4],
    mx: i32,
    mut my: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let mid = warp_affine_horiz(src, abcd, mx, ib);
    let v_shift = 7 + ib;
    let v_rnd = (1 << v_shift) >> 1;
    let c = i32::from(abcd[2]);
    let d = i32::from(abcd[3]);

    for (y, dst_row) in dst.iter_mut().enumerate() {
        let mut tmy = my;
        for (x, out) in dst_row[..8].iter_mut().enumerate() {
            let filter = &dav1d_mc_warp_filter.0[(64 + ((tmy + 512) >> 10)) as usize];
            let sum = dot8_mid_col(filter, &mid, y, x);
            out.write(P::clip((sum + v_rnd) >> v_shift, bitdepth_max));
            tmy += c;
        }
        my += d;
    }
}

/// 8x8 affine warp writing intermediate `i16` values to `tmp`.
pub(crate) fn warp_affine_8x8t<P: McPixel>(
    tmp: &mut [&mut [MaybeUninit<i16>]; 8],
    src: &[&[P]; 15],
    abcd: &[i16; 4],
    mx: i32,
    mut my: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let mid = warp_affine_horiz(src, abcd, mx, ib);
    let v_rnd = (1 << 7) >> 1;
    let c = i32::from(abcd[2]);
    let d = i32::from(abcd[3]);

    for (y, tmp_row) in tmp.iter_mut().enumerate() {
        let mut tmy = my;
        for (x, out) in tmp_row[..8].iter_mut().enumerate() {
            let filter = &dav1d_mc_warp_filter.0[(64 + ((tmy + 512) >> 10)) as usize];
            let sum = dot8_mid_col(filter, &mid, y, x);
            out.write((((sum + v_rnd) >> 7) - P::PREP_BIAS) as i16);
            tmy += c;
        }
        my += d;
    }
}

/// Clamped coordinates and border extension counts for [`emu_edge`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EmuEdgeParams {
    pub(crate) start_x: isize,
    pub(crate) start_y: isize,
    pub(crate) left_ext: usize,
    pub(crate) right_ext: usize,
    pub(crate) top_ext: usize,
    pub(crate) bottom_ext: usize,
    pub(crate) center_w: usize,
    pub(crate) center_h: usize,
}

/// Computes clamped reference start coordinates and border extension widths for
/// edge emulation, asserting that at least one source pixel lies inside the
/// target block along both axes.
pub(crate) fn emu_edge_params(
    bw: isize,
    bh: isize,
    iw: isize,
    ih: isize,
    x: isize,
    y: isize,
) -> EmuEdgeParams {
    assert!(bw > 0 && bh > 0 && iw > 0 && ih > 0);
    let start_x = x.clamp(0, iw - 1);
    let start_y = y.clamp(0, ih - 1);
    let left_ext = (-x).clamp(0, bw - 1);
    let right_ext = (x + bw - iw).clamp(0, bw - 1);
    assert!(left_ext + right_ext < bw, "left_ext + right_ext < bw");
    let top_ext = (-y).clamp(0, bh - 1);
    let bottom_ext = (y + bh - ih).clamp(0, bh - 1);
    assert!(top_ext + bottom_ext < bh, "top_ext + bottom_ext < bh");
    EmuEdgeParams {
        start_x,
        start_y,
        left_ext: left_ext as usize,
        right_ext: right_ext as usize,
        top_ext: top_ext as usize,
        bottom_ext: bottom_ext as usize,
        center_w: (bw - left_ext - right_ext) as usize,
        center_h: (bh - top_ext - bottom_ext) as usize,
    }
}

/// Copies the in-bounds center rectangle from `src` into `dst` and replicates
/// edge samples into the surrounding `left_ext`, `right_ext`, `top_ext`, and
/// `bottom_ext` borders.
pub(crate) fn emu_edge<P: McPixel>(
    dst: &mut [&mut [MaybeUninit<P>]],
    src: &[&[P]],
    params: EmuEdgeParams,
) {
    let EmuEdgeParams {
        left_ext,
        right_ext,
        top_ext,
        bottom_ext,
        center_w,
        center_h,
        ..
    } = params;
    let bw = left_ext + center_w + right_ext;
    debug_assert_eq!(dst.len(), top_ext + center_h + bottom_ext);
    debug_assert_eq!(src.len(), center_h);

    let (top_rows, rest) = dst.split_at_mut(top_ext);
    let (center_rows, bottom_rows) = rest.split_at_mut(center_h);

    for (dst_row, src_row) in center_rows.iter_mut().zip(src.iter()) {
        let (left, rest) = dst_row[..bw].split_at_mut(left_ext);
        let (center, right) = rest.split_at_mut(center_w);
        for (d, &s) in center.iter_mut().zip(src_row[..center_w].iter()) {
            d.write(s);
        }
        if left_ext != 0 {
            left.fill(MaybeUninit::new(src_row[0]));
        }
        if right_ext != 0 {
            right.fill(MaybeUninit::new(src_row[center_w - 1]));
        }
    }

    if top_ext != 0 {
        let first_center = &center_rows[0][..bw];
        for top_row in top_rows {
            top_row[..bw].copy_from_slice(first_center);
        }
    }

    if bottom_ext != 0 {
        let last_center = &center_rows[center_h - 1][..bw];
        for bottom_row in bottom_rows {
            bottom_row[..bw].copy_from_slice(last_center);
        }
    }
}

/// Horizontally upscales one row using the 8-tap super-resolution filter.
pub(crate) fn resize_row<P: McPixel>(
    dst: &mut [MaybeUninit<P>],
    src: &[P],
    dx: i32,
    mx0: i32,
    bitdepth_max: i32,
) {
    let src_max = (src.len() as i32) - 1;
    let mut mx = mx0;
    let mut src_x: i32 = -1;

    for out in dst.iter_mut() {
        let f = &dav1d_resize_filter.0[(mx >> 8) as usize];
        let sum = i32::from(f[0]) * src[(src_x - 3).clamp(0, src_max) as usize].into()
            + i32::from(f[1]) * src[(src_x - 2).clamp(0, src_max) as usize].into()
            + i32::from(f[2]) * src[(src_x - 1).clamp(0, src_max) as usize].into()
            + i32::from(f[3]) * src[src_x.clamp(0, src_max) as usize].into()
            + i32::from(f[4]) * src[(src_x + 1).clamp(0, src_max) as usize].into()
            + i32::from(f[5]) * src[(src_x + 2).clamp(0, src_max) as usize].into()
            + i32::from(f[6]) * src[(src_x + 3).clamp(0, src_max) as usize].into()
            + i32::from(f[7]) * src[(src_x + 4).clamp(0, src_max) as usize].into();
        out.write(P::clip((-sum + 64) >> 7, bitdepth_max));
        mx += dx;
        src_x += mx >> 14;
        mx &= 0x3fff;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitdepth_and_intermediate_bits_match_dav1d() {
        assert_eq!(u8::bitdepth(255), 8);
        assert_eq!(u8::intermediate_bits(255), 4);
        assert_eq!(u8::PREP_BIAS, 0);

        assert_eq!(u16::bitdepth(1023), 10);
        assert_eq!(u16::intermediate_bits(1023), 4);
        assert_eq!(u16::bitdepth(4095), 12);
        assert_eq!(u16::intermediate_bits(4095), 2);
        assert_eq!(u16::PREP_BIAS, 8192);
    }

    #[test]
    fn emu_edge_params_clamps_all_border_cases() {
        // 2x2 reference image embedded inside a 5x5 emulated block with (-1, -1) origin.
        assert_eq!(
            emu_edge_params(5, 5, 2, 2, -1, -1),
            EmuEdgeParams {
                start_x: 0,
                start_y: 0,
                left_ext: 1,
                right_ext: 2,
                top_ext: 1,
                bottom_ext: 2,
                center_w: 2,
                center_h: 2,
            }
        );
        // Entire block strictly left/above the reference image: clamps to corner (0, 0).
        assert_eq!(
            emu_edge_params(8, 8, 16, 16, -20, -15),
            EmuEdgeParams {
                start_x: 0,
                start_y: 0,
                left_ext: 7,
                right_ext: 0,
                top_ext: 7,
                bottom_ext: 0,
                center_w: 1,
                center_h: 1,
            }
        );
        // Entire block strictly right/below the reference image: clamps to corner (iw-1, ih-1).
        assert_eq!(
            emu_edge_params(8, 8, 16, 16, 20, 25),
            EmuEdgeParams {
                start_x: 15,
                start_y: 15,
                left_ext: 0,
                right_ext: 7,
                top_ext: 0,
                bottom_ext: 7,
                center_w: 1,
                center_h: 1,
            }
        );
    }

    #[test]
    fn blend_in_place_matches_formula_for_8_and_16_bit() {
        let mut r0 = [10u8, 20, 30, 40];
        let mut r1 = [50u8, 60, 70, 80];
        let mut dst: [&mut [u8]; 2] = [&mut r0, &mut r1];
        let tmp = [100u8, 120, 140, 160, 180, 200, 220, 240];
        let m = [0u8, 16, 32, 64, 64, 32, 16, 0];
        blend(&mut dst, &tmp, 4, &m);
        assert_eq!(dst[0], [10, 45, 85, 160]);
        assert_eq!(dst[1], [180, 130, 108, 80]);

        let mut r0_16 = [100u16, 1000];
        let mut dst16: [&mut [u16]; 1] = [&mut r0_16];
        blend(&mut dst16, &[300, 2000], 2, &[32, 16]);
        assert_eq!(dst16[0], [200, 1250]);
    }
}
