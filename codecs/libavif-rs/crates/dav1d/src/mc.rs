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
        v.max(0).min(255) as u8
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
        v.max(0).min(bitdepth_max) as u16
    }
}

#[inline(always)]
pub(crate) fn subpel_filter_h(mx: i32, w: usize, filter_type: i32) -> Option<&'static [i8; 8]> {
    if mx == 0 {
        None
    } else if w > 4 {
        Some(&dav1d_mc_subpel_filters.0[(filter_type & 3) as usize][(mx - 1) as usize])
    } else {
        Some(&dav1d_mc_subpel_filters.0[(3 + (filter_type & 1)) as usize][(mx - 1) as usize])
    }
}

#[inline(always)]
pub(crate) fn subpel_filter_v(my: i32, h: usize, filter_type: i32) -> Option<&'static [i8; 8]> {
    if my == 0 {
        None
    } else if h > 4 {
        Some(&dav1d_mc_subpel_filters.0[(filter_type >> 2) as usize][(my - 1) as usize])
    } else {
        Some(&dav1d_mc_subpel_filters.0[(3 + ((filter_type >> 2) & 1)) as usize][(my - 1) as usize])
    }
}

#[inline(always)]
fn dot8_pixels<P: McPixel>(f: &[i8; 8], s: &[P; 8]) -> i32 {
    i32::from(f[0]) * s[0].into()
        + i32::from(f[1]) * s[1].into()
        + i32::from(f[2]) * s[2].into()
        + i32::from(f[3]) * s[3].into()
        + i32::from(f[4]) * s[4].into()
        + i32::from(f[5]) * s[5].into()
        + i32::from(f[6]) * s[6].into()
        + i32::from(f[7]) * s[7].into()
}

/// Copies one row of samples from `src` into `dst`.
#[inline(always)]
pub(crate) fn put_row<P: McPixel>(dst: &mut [MaybeUninit<P>], src: &[P]) {
    dst.write_copy_of_slice(src);
}

/// Shifts one row of samples into `tmp` with `PREP_BIAS` subtracted.
#[inline(always)]
pub(crate) fn prep_row<P: McPixel>(tmp: &mut [MaybeUninit<i16>], src: &[P], bitdepth_max: i32) {
    let ib = P::intermediate_bits(bitdepth_max);
    let w = src.len();
    let dst = &mut tmp[..w];
    for x in 0..w {
        dst[x].write(((src[x].into() << ib) - P::PREP_BIAS) as i16);
    }
}

/// Copies `h` rows of `w` samples from `src` into `dst`.
pub(crate) fn put<P: McPixel>(dst: &mut [&mut [MaybeUninit<P>]], src: &[&[P]]) {
    for (dst_row, src_row) in dst.iter_mut().zip(src.iter()) {
        put_row(dst_row, src_row);
    }
}

/// Shifts `h` rows of `w` samples into `tmp` with `PREP_BIAS` subtracted.
pub(crate) fn prep<P: McPixel>(
    tmp: &mut [MaybeUninit<i16>],
    src: &[&[P]],
    w: usize,
    bitdepth_max: i32,
) {
    for (tmp_row, src_row) in tmp.chunks_exact_mut(w).zip(src.iter()) {
        prep_row(tmp_row, &src_row[..w], bitdepth_max);
    }
}

/// Horizontal-only 8-tap `put` for one row (`src` has length `>= w + 7`).
#[inline(always)]
pub(crate) fn put_8tap_h_row<P: McPixel>(
    dst: &mut [MaybeUninit<P>],
    src: &[P],
    fh: &[i8; 8],
    bitdepth_max: i32,
) {
    let w = dst.len();
    let ib = P::intermediate_bits(bitdepth_max);
    let intermediate_rnd = 32 + ((1 << (6 - ib)) >> 1);
    let [f0, f1, f2, f3, f4, f5, f6, f7] = fh.map(i32::from);
    let s = &src[..w + 7];
    let s0 = &s[0..w];
    let s1 = &s[1..w + 1];
    let s2 = &s[2..w + 2];
    let s3 = &s[3..w + 3];
    let s4 = &s[4..w + 4];
    let s5 = &s[5..w + 5];
    let s6 = &s[6..w + 6];
    let s7 = &s[7..w + 7];
    for x in 0..w {
        let sum = f0 * s0[x].into()
            + f1 * s1[x].into()
            + f2 * s2[x].into()
            + f3 * s3[x].into()
            + f4 * s4[x].into()
            + f5 * s5[x].into()
            + f6 * s6[x].into()
            + f7 * s7[x].into();
        dst[x].write(P::clip((sum + intermediate_rnd) >> 6, bitdepth_max));
    }
}

/// Horizontal-only 8-tap `prep` for one row (`src` has length `>= w + 7`).
#[inline(always)]
pub(crate) fn prep_8tap_h_row<P: McPixel>(
    tmp: &mut [MaybeUninit<i16>],
    src: &[P],
    fh: &[i8; 8],
    bitdepth_max: i32,
) {
    let w = tmp.len();
    let ib = P::intermediate_bits(bitdepth_max);
    let h_shift = 6 - ib;
    let h_rnd = (1 << h_shift) >> 1;
    let [f0, f1, f2, f3, f4, f5, f6, f7] = fh.map(i32::from);
    let s = &src[..w + 7];
    let s0 = &s[0..w];
    let s1 = &s[1..w + 1];
    let s2 = &s[2..w + 2];
    let s3 = &s[3..w + 3];
    let s4 = &s[4..w + 4];
    let s5 = &s[5..w + 5];
    let s6 = &s[6..w + 6];
    let s7 = &s[7..w + 7];
    for x in 0..w {
        let sum = f0 * s0[x].into()
            + f1 * s1[x].into()
            + f2 * s2[x].into()
            + f3 * s3[x].into()
            + f4 * s4[x].into()
            + f5 * s5[x].into()
            + f6 * s6[x].into()
            + f7 * s7[x].into();
        tmp[x].write((((sum + h_rnd) >> h_shift) - P::PREP_BIAS) as i16);
    }
}

#[inline(always)]
fn horiz_8tap_to_mid<P: McPixel, const MW: usize>(
    mid: &mut [[i16; MW]],
    src: &[&[P]],
    w: usize,
    fh: &[i8; 8],
    h_shift: i32,
    h_rnd: i32,
) {
    let [f0, f1, f2, f3, f4, f5, f6, f7] = fh.map(i32::from);
    for (mid_row, src_row) in mid.iter_mut().zip(src.iter()) {
        let s = &src_row[..w + 7];
        let s0 = &s[0..w];
        let s1 = &s[1..w + 1];
        let s2 = &s[2..w + 2];
        let s3 = &s[3..w + 3];
        let s4 = &s[4..w + 4];
        let s5 = &s[5..w + 5];
        let s6 = &s[6..w + 6];
        let s7 = &s[7..w + 7];
        let m = &mut mid_row[..w];
        for x in 0..w {
            let sum = f0 * s0[x].into()
                + f1 * s1[x].into()
                + f2 * s2[x].into()
                + f3 * s3[x].into()
                + f4 * s4[x].into()
                + f5 * s5[x].into()
                + f6 * s6[x].into()
                + f7 * s7[x].into();
            m[x] = ((sum + h_rnd) >> h_shift) as i16;
        }
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn put_8tap_hv_mid<P: McPixel, const MW: usize, const MH: usize>(
    dst: &mut [&mut [MaybeUninit<P>]],
    src: &[&[P]],
    w: usize,
    h: usize,
    fh: &[i8; 8],
    fv: &[i8; 8],
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let h_shift = 6 - ib;
    let h_rnd = (1 << h_shift) >> 1;
    let tmp_h = h + 7;
    let mut mid = [[0i16; MW]; MH];
    horiz_8tap_to_mid(&mut mid[..tmp_h], &src[..tmp_h], w, fh, h_shift, h_rnd);

    let v_shift = 6 + ib;
    let v_rnd = (1 << v_shift) >> 1;
    let [f0, f1, f2, f3, f4, f5, f6, f7] = fv.map(i32::from);
    for (y, dst_row) in dst[..h].iter_mut().enumerate() {
        let r0 = &mid[y][..w];
        let r1 = &mid[y + 1][..w];
        let r2 = &mid[y + 2][..w];
        let r3 = &mid[y + 3][..w];
        let r4 = &mid[y + 4][..w];
        let r5 = &mid[y + 5][..w];
        let r6 = &mid[y + 6][..w];
        let r7 = &mid[y + 7][..w];
        let d = &mut dst_row[..w];
        for x in 0..w {
            let sum = f0 * i32::from(r0[x])
                + f1 * i32::from(r1[x])
                + f2 * i32::from(r2[x])
                + f3 * i32::from(r3[x])
                + f4 * i32::from(r4[x])
                + f5 * i32::from(r5[x])
                + f6 * i32::from(r6[x])
                + f7 * i32::from(r7[x]);
            d[x].write(P::clip((sum + v_rnd) >> v_shift, bitdepth_max));
        }
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn prep_8tap_hv_mid<P: McPixel, const MW: usize, const MH: usize>(
    tmp: &mut [MaybeUninit<i16>],
    src: &[&[P]],
    w: usize,
    h: usize,
    fh: &[i8; 8],
    fv: &[i8; 8],
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let h_shift = 6 - ib;
    let h_rnd = (1 << h_shift) >> 1;
    let tmp_h = h + 7;
    let mut mid = [[0i16; MW]; MH];
    horiz_8tap_to_mid(&mut mid[..tmp_h], &src[..tmp_h], w, fh, h_shift, h_rnd);

    let v_rnd = (1 << 6) >> 1;
    let [f0, f1, f2, f3, f4, f5, f6, f7] = fv.map(i32::from);
    for (y, tmp_row) in tmp[..w * h].chunks_exact_mut(w).enumerate() {
        let r0 = &mid[y][..w];
        let r1 = &mid[y + 1][..w];
        let r2 = &mid[y + 2][..w];
        let r3 = &mid[y + 3][..w];
        let r4 = &mid[y + 4][..w];
        let r5 = &mid[y + 5][..w];
        let r6 = &mid[y + 6][..w];
        let r7 = &mid[y + 7][..w];
        for x in 0..w {
            let sum = f0 * i32::from(r0[x])
                + f1 * i32::from(r1[x])
                + f2 * i32::from(r2[x])
                + f3 * i32::from(r3[x])
                + f4 * i32::from(r4[x])
                + f5 * i32::from(r5[x])
                + f6 * i32::from(r6[x])
                + f7 * i32::from(r7[x]);
            let t = ((sum + v_rnd) >> 6) - P::PREP_BIAS;
            debug_assert!(
                (i32::from(i16::MIN)..=i32::from(i16::MAX)).contains(&t),
                "t >= INT16_MIN && t <= INT16_MAX"
            );
            tmp_row[x].write(t as i16);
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
    let fh = subpel_filter_h(mx, w, filter_type);
    let fv = subpel_filter_v(my, h, filter_type);

    match (fh, fv) {
        (Some(fh), Some(fv)) => {
            let tmp_h = h + 7;
            if w <= 16 && tmp_h <= 24 {
                put_8tap_hv_mid::<P, 16, 24>(dst, src, w, h, fh, fv, bitdepth_max);
            } else if w <= 64 && tmp_h <= 72 {
                put_8tap_hv_mid::<P, 64, 72>(dst, src, w, h, fh, fv, bitdepth_max);
            } else {
                put_8tap_hv_mid::<P, 128, 135>(dst, src, w, h, fh, fv, bitdepth_max);
            }
        }
        (Some(fh), None) => {
            for (dst_row, src_row) in dst[..h].iter_mut().zip(src[..h].iter()) {
                put_8tap_h_row(&mut dst_row[..w], src_row, fh, bitdepth_max);
            }
        }
        (None, Some(fv)) => {
            let v_rnd = (1 << 6) >> 1;
            let [f0, f1, f2, f3, f4, f5, f6, f7] = fv.map(i32::from);
            for (y, dst_row) in dst[..h].iter_mut().enumerate() {
                let r0 = &src[y][..w];
                let r1 = &src[y + 1][..w];
                let r2 = &src[y + 2][..w];
                let r3 = &src[y + 3][..w];
                let r4 = &src[y + 4][..w];
                let r5 = &src[y + 5][..w];
                let r6 = &src[y + 6][..w];
                let r7 = &src[y + 7][..w];
                let d = &mut dst_row[..w];
                for x in 0..w {
                    let sum = f0 * r0[x].into()
                        + f1 * r1[x].into()
                        + f2 * r2[x].into()
                        + f3 * r3[x].into()
                        + f4 * r4[x].into()
                        + f5 * r5[x].into()
                        + f6 * r6[x].into()
                        + f7 * r7[x].into();
                    d[x].write(P::clip((sum + v_rnd) >> 6, bitdepth_max));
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
                    let taps: &[P; 8] = src_row[ioff..ioff + 8].try_into().unwrap();
                    ((dot8_pixels(fh, taps) + h_rnd) >> h_shift) as i16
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

        let d = &mut dst_row[..w];
        if let Some(fv) = fv {
            let [f0, f1, f2, f3, f4, f5, f6, f7] = fv.map(i32::from);
            let r0 = &mid[ring[0]][..w];
            let r1 = &mid[ring[1]][..w];
            let r2 = &mid[ring[2]][..w];
            let r3 = &mid[ring[3]][..w];
            let r4 = &mid[ring[4]][..w];
            let r5 = &mid[ring[5]][..w];
            let r6 = &mid[ring[6]][..w];
            let r7 = &mid[ring[7]][..w];
            for x in 0..w {
                let sum = f0 * i32::from(r0[x])
                    + f1 * i32::from(r1[x])
                    + f2 * i32::from(r2[x])
                    + f3 * i32::from(r3[x])
                    + f4 * i32::from(r4[x])
                    + f5 * i32::from(r5[x])
                    + f6 * i32::from(r6[x])
                    + f7 * i32::from(r7[x]);
                d[x].write(P::clip((sum + v_rnd) >> v_shift, bitdepth_max));
            }
        } else {
            let center = &mid[ring[3]][..w];
            for x in 0..w {
                d[x].write(P::clip(
                    (i32::from(center[x]) + intermediate_rnd) >> ib,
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
            let tmp_h = h + 7;
            if w <= 16 && tmp_h <= 24 {
                prep_8tap_hv_mid::<P, 16, 24>(tmp, src, w, h, fh, fv, bitdepth_max);
            } else if w <= 64 && tmp_h <= 72 {
                prep_8tap_hv_mid::<P, 64, 72>(tmp, src, w, h, fh, fv, bitdepth_max);
            } else {
                prep_8tap_hv_mid::<P, 128, 135>(tmp, src, w, h, fh, fv, bitdepth_max);
            }
        }
        (Some(fh), None) => {
            for (tmp_row, src_row) in tmp[..w * h].chunks_exact_mut(w).zip(src[..h].iter()) {
                prep_8tap_h_row(tmp_row, src_row, fh, bitdepth_max);
            }
        }
        (None, Some(fv)) => {
            let [f0, f1, f2, f3, f4, f5, f6, f7] = fv.map(i32::from);
            for (y, tmp_row) in tmp[..w * h].chunks_exact_mut(w).enumerate() {
                let r0 = &src[y][..w];
                let r1 = &src[y + 1][..w];
                let r2 = &src[y + 2][..w];
                let r3 = &src[y + 3][..w];
                let r4 = &src[y + 4][..w];
                let r5 = &src[y + 5][..w];
                let r6 = &src[y + 6][..w];
                let r7 = &src[y + 7][..w];
                for x in 0..w {
                    let sum = f0 * r0[x].into()
                        + f1 * r1[x].into()
                        + f2 * r2[x].into()
                        + f3 * r3[x].into()
                        + f4 * r4[x].into()
                        + f5 * r5[x].into()
                        + f6 * r6[x].into()
                        + f7 * r7[x].into();
                    let v = ((sum + h_rnd) >> h_shift) - P::PREP_BIAS;
                    tmp_row[x].write(v as i16);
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
                    let taps: &[P; 8] = src_row[ioff..ioff + 8].try_into().unwrap();
                    ((dot8_pixels(fh, taps) + h_rnd) >> h_shift) as i16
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
            let [f0, f1, f2, f3, f4, f5, f6, f7] = fv.map(i32::from);
            let r0 = &mid[ring[0]][..w];
            let r1 = &mid[ring[1]][..w];
            let r2 = &mid[ring[2]][..w];
            let r3 = &mid[ring[3]][..w];
            let r4 = &mid[ring[4]][..w];
            let r5 = &mid[ring[5]][..w];
            let r6 = &mid[ring[6]][..w];
            let r7 = &mid[ring[7]][..w];
            for x in 0..w {
                let sum = f0 * i32::from(r0[x])
                    + f1 * i32::from(r1[x])
                    + f2 * i32::from(r2[x])
                    + f3 * i32::from(r3[x])
                    + f4 * i32::from(r4[x])
                    + f5 * i32::from(r5[x])
                    + f6 * i32::from(r6[x])
                    + f7 * i32::from(r7[x]);
                let v = ((sum + v_rnd) >> 6) - P::PREP_BIAS;
                tmp_row[x].write(v as i16);
            }
        } else {
            let center = &mid[ring[3]][..w];
            for x in 0..w {
                tmp_row[x].write((i32::from(center[x]) - P::PREP_BIAS) as i16);
            }
        }
        my += dy;
    }
}

/// Horizontal-only bilinear `put` for one row (`src` has length `>= w + 1`).
#[inline(always)]
pub(crate) fn put_bilin_h_row<P: McPixel>(
    dst: &mut [MaybeUninit<P>],
    src: &[P],
    mx: i32,
    bitdepth_max: i32,
) {
    let w = dst.len();
    let ib = P::intermediate_bits(bitdepth_max);
    let intermediate_rnd = (1 << ib) >> 1;
    let h_shift = 4 - ib;
    let h_rnd = (1 << h_shift) >> 1;
    let s0 = &src[0..w];
    let s1 = &src[1..w + 1];
    for x in 0..w {
        let a = s0[x].into();
        let b = s1[x].into();
        let px = (16 * a + mx * (b - a) + h_rnd) >> h_shift;
        dst[x].write(P::clip((px + intermediate_rnd) >> ib, bitdepth_max));
    }
}

/// Horizontal-only bilinear `prep` for one row (`src` has length `>= w + 1`).
#[inline(always)]
pub(crate) fn prep_bilin_h_row<P: McPixel>(
    tmp: &mut [MaybeUninit<i16>],
    src: &[P],
    mx: i32,
    bitdepth_max: i32,
) {
    let w = tmp.len();
    let ib = P::intermediate_bits(bitdepth_max);
    let h_shift = 4 - ib;
    let h_rnd = (1 << h_shift) >> 1;
    let s0 = &src[0..w];
    let s1 = &src[1..w + 1];
    for x in 0..w {
        let a = s0[x].into();
        let b = s1[x].into();
        let v = ((16 * a + mx * (b - a) + h_rnd) >> h_shift) - P::PREP_BIAS;
        tmp[x].write(v as i16);
    }
}

#[inline(always)]
fn horiz_bilin_to_mid<P: McPixel, const MW: usize>(
    mid: &mut [[i16; MW]],
    src: &[&[P]],
    w: usize,
    mx: i32,
    h_shift: i32,
    h_rnd: i32,
) {
    for (mid_row, src_row) in mid.iter_mut().zip(src.iter()) {
        let s0 = &src_row[0..w];
        let s1 = &src_row[1..w + 1];
        let m = &mut mid_row[..w];
        for x in 0..w {
            let a = s0[x].into();
            let b = s1[x].into();
            m[x] = ((16 * a + mx * (b - a) + h_rnd) >> h_shift) as i16;
        }
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn put_bilin_hv_mid<P: McPixel, const MW: usize, const MH: usize>(
    dst: &mut [&mut [MaybeUninit<P>]],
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
    let tmp_h = h + 1;
    let mut mid = [[0i16; MW]; MH];
    horiz_bilin_to_mid(&mut mid[..tmp_h], &src[..tmp_h], w, mx, h_shift, h_rnd);

    let v_shift = 4 + ib;
    let v_rnd = (1 << v_shift) >> 1;
    for (y, dst_row) in dst[..h].iter_mut().enumerate() {
        let m0 = &mid[y][..w];
        let m1 = &mid[y + 1][..w];
        let d = &mut dst_row[..w];
        for x in 0..w {
            let a = i32::from(m0[x]);
            let b = i32::from(m1[x]);
            d[x].write(P::clip(
                (16 * a + my * (b - a) + v_rnd) >> v_shift,
                bitdepth_max,
            ));
        }
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn prep_bilin_hv_mid<P: McPixel, const MW: usize, const MH: usize>(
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
    let tmp_h = h + 1;
    let mut mid = [[0i16; MW]; MH];
    horiz_bilin_to_mid(&mut mid[..tmp_h], &src[..tmp_h], w, mx, h_shift, h_rnd);

    let v_rnd = (1 << 4) >> 1;
    for (y, tmp_row) in tmp[..w * h].chunks_exact_mut(w).enumerate() {
        let m0 = &mid[y][..w];
        let m1 = &mid[y + 1][..w];
        for x in 0..w {
            let a = i32::from(m0[x]);
            let b = i32::from(m1[x]);
            tmp_row[x].write((((16 * a + my * (b - a) + v_rnd) >> 4) - P::PREP_BIAS) as i16);
        }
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
    if mx != 0 {
        if my != 0 {
            let tmp_h = h + 1;
            if w <= 16 && tmp_h <= 18 {
                put_bilin_hv_mid::<P, 16, 18>(dst, src, w, h, mx, my, bitdepth_max);
            } else if w <= 64 && tmp_h <= 66 {
                put_bilin_hv_mid::<P, 64, 66>(dst, src, w, h, mx, my, bitdepth_max);
            } else {
                put_bilin_hv_mid::<P, 128, 129>(dst, src, w, h, mx, my, bitdepth_max);
            }
        } else {
            for (dst_row, src_row) in dst[..h].iter_mut().zip(src[..h].iter()) {
                put_bilin_h_row(&mut dst_row[..w], src_row, mx, bitdepth_max);
            }
        }
    } else if my != 0 {
        let v_rnd = (1 << 4) >> 1;
        for (y, dst_row) in dst[..h].iter_mut().enumerate() {
            let s0 = &src[y][..w];
            let s1 = &src[y + 1][..w];
            for ((d, &a), &b) in dst_row[..w].iter_mut().zip(s0.iter()).zip(s1.iter()) {
                let a = a.into();
                let b = b.into();
                d.write(P::clip((16 * a + my * (b - a) + v_rnd) >> 4, bitdepth_max));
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
        let d = &mut dst_row[..w];
        for x in 0..w {
            let m1 = i32::from(mid1[x]);
            let m2 = i32::from(mid2[x]);
            d[x].write(P::clip(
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
            let tmp_h = h + 1;
            if w <= 16 && tmp_h <= 18 {
                prep_bilin_hv_mid::<P, 16, 18>(tmp, src, w, h, mx, my, bitdepth_max);
            } else if w <= 64 && tmp_h <= 66 {
                prep_bilin_hv_mid::<P, 64, 66>(tmp, src, w, h, mx, my, bitdepth_max);
            } else {
                prep_bilin_hv_mid::<P, 128, 129>(tmp, src, w, h, mx, my, bitdepth_max);
            }
        } else {
            for (tmp_row, src_row) in tmp[..w * h].chunks_exact_mut(w).zip(src[..h].iter()) {
                prep_bilin_h_row(tmp_row, src_row, mx, bitdepth_max);
            }
        }
    } else if my != 0 {
        for (y, tmp_row) in tmp[..w * h].chunks_exact_mut(w).enumerate() {
            let s0 = &src[y][..w];
            let s1 = &src[y + 1][..w];
            for x in 0..w {
                let a = s0[x].into();
                let b = s1[x].into();
                let v = ((16 * a + my * (b - a) + h_rnd) >> h_shift) - P::PREP_BIAS;
                tmp_row[x].write(v as i16);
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
        for x in 0..w {
            let m1 = i32::from(mid1[x]);
            let m2 = i32::from(mid2[x]);
            tmp_row[x].write((((16 * m1 + my_f * (m2 - m1) + v_rnd) >> 4) - P::PREP_BIAS) as i16);
        }
        my += dy;
    }
}

/// Averages one row of two `prep_*` prediction blocks into `dst`.
#[inline(always)]
pub(crate) fn avg_row<P: McPixel>(
    dst: &mut [MaybeUninit<P>],
    tmp1: &[i16],
    tmp2: &[i16],
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let sh = ib + 1;
    let rnd = (1 << ib) + P::PREP_BIAS * 2;
    let w = dst.len();
    let t1 = &tmp1[..w];
    let t2 = &tmp2[..w];
    for x in 0..w {
        dst[x].write(P::clip(
            (i32::from(t1[x]) + i32::from(t2[x]) + rnd) >> sh,
            bitdepth_max,
        ));
    }
}

/// Weighted average of one row of two `prep_*` prediction blocks into `dst`.
#[inline(always)]
pub(crate) fn w_avg_row<P: McPixel>(
    dst: &mut [MaybeUninit<P>],
    tmp1: &[i16],
    tmp2: &[i16],
    weight: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let sh = ib + 4;
    let rnd = (8 << ib) + P::PREP_BIAS * 16;
    let w2 = 16 - weight;
    let w = dst.len();
    let t1 = &tmp1[..w];
    let t2 = &tmp2[..w];
    for x in 0..w {
        dst[x].write(P::clip(
            (i32::from(t1[x]) * weight + i32::from(t2[x]) * w2 + rnd) >> sh,
            bitdepth_max,
        ));
    }
}

/// Blends one row of two `prep_*` prediction blocks with a per-sample `mask`.
#[inline(always)]
pub(crate) fn mask_row<P: McPixel>(
    dst: &mut [MaybeUninit<P>],
    tmp1: &[i16],
    tmp2: &[i16],
    mask: &[u8],
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let sh = ib + 6;
    let rnd = (32 << ib) + P::PREP_BIAS * 64;
    let w = dst.len();
    let t1 = &tmp1[..w];
    let t2 = &tmp2[..w];
    let m = &mask[..w];
    for x in 0..w {
        let mv = i32::from(m[x]);
        dst[x].write(P::clip(
            (i32::from(t1[x]) * mv + i32::from(t2[x]) * (64 - mv) + rnd) >> sh,
            bitdepth_max,
        ));
    }
}

/// Difference-weighted compound prediction for one 444 row.
#[inline(always)]
pub(crate) fn w_mask_444_row<P: McPixel>(
    dst: &mut [MaybeUninit<P>],
    tmp1: &[i16],
    tmp2: &[i16],
    mask: &mut [MaybeUninit<u8>],
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let bitdepth = P::bitdepth(bitdepth_max);
    let sh = ib + 6;
    let rnd = (32 << ib) + P::PREP_BIAS * 64;
    let mask_sh = bitdepth + ib - 4;
    let mask_rnd = 1 << (mask_sh - 5);
    let w = dst.len();
    let t1 = &tmp1[..w];
    let t2 = &tmp2[..w];
    let out_m = &mut mask[..w];
    for x in 0..w {
        let b = i32::from(t2[x]);
        let diff = i32::from(t1[x]) - b;
        let m = (38 + ((diff.abs() + mask_rnd) >> mask_sh)).min(64);
        dst[x].write(P::clip((diff * m + b * 64 + rnd) >> sh, bitdepth_max));
        out_m[x].write(m as u8);
    }
}

/// Difference-weighted compound prediction for one 422 row.
#[inline(always)]
pub(crate) fn w_mask_422_row<P: McPixel>(
    dst: &mut [MaybeUninit<P>],
    tmp1: &[i16],
    tmp2: &[i16],
    mask: &mut [MaybeUninit<u8>],
    sign: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let bitdepth = P::bitdepth(bitdepth_max);
    let sh = ib + 6;
    let rnd = (32 << ib) + P::PREP_BIAS * 64;
    let mask_sh = bitdepth + ib - 4;
    let mask_rnd = 1 << (mask_sh - 5);
    let w = dst.len();
    assert_eq!(w & 1, 0, "w_mask_422 requires even width");
    let mw = w >> 1;
    let t1 = &tmp1[..w];
    let t2 = &tmp2[..w];
    let out_m = &mut mask[..mw];
    for k in 0..mw {
        let x = k * 2;
        let b0 = i32::from(t2[x]);
        let d0 = i32::from(t1[x]) - b0;
        let m = (38 + ((d0.abs() + mask_rnd) >> mask_sh)).min(64);
        dst[x].write(P::clip((d0 * m + b0 * 64 + rnd) >> sh, bitdepth_max));

        let b1 = i32::from(t2[x + 1]);
        let d1 = i32::from(t1[x + 1]) - b1;
        let n = (38 + ((d1.abs() + mask_rnd) >> mask_sh)).min(64);
        dst[x + 1].write(P::clip((d1 * n + b1 * 64 + rnd) >> sh, bitdepth_max));

        out_m[k].write(((m + n + 1 - sign) >> 1) as u8);
    }
}

/// Difference-weighted compound prediction for one 420 row pair.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn w_mask_420_pair<P: McPixel>(
    dst0: &mut [MaybeUninit<P>],
    dst1: &mut [MaybeUninit<P>],
    t1_0: &[i16],
    t1_1: &[i16],
    t2_0: &[i16],
    t2_1: &[i16],
    mask: &mut [MaybeUninit<u8>],
    sign: i32,
    bitdepth_max: i32,
) {
    let ib = P::intermediate_bits(bitdepth_max);
    let bitdepth = P::bitdepth(bitdepth_max);
    let sh = ib + 6;
    let rnd = (32 << ib) + P::PREP_BIAS * 64;
    let mask_sh = bitdepth + ib - 4;
    let mask_rnd = 1 << (mask_sh - 5);
    let w = dst0.len();
    assert_eq!(w & 1, 0, "w_mask_420 requires even width");
    let mw = w >> 1;
    let dst1 = &mut dst1[..w];
    let t1_0 = &t1_0[..w];
    let t1_1 = &t1_1[..w];
    let t2_0 = &t2_0[..w];
    let t2_1 = &t2_1[..w];
    let out_m = &mut mask[..mw];
    for k in 0..mw {
        let x = k * 2;
        let b00 = i32::from(t2_0[x]);
        let d00 = i32::from(t1_0[x]) - b00;
        let m0 = (38 + ((d00.abs() + mask_rnd) >> mask_sh)).min(64);
        dst0[x].write(P::clip((d00 * m0 + b00 * 64 + rnd) >> sh, bitdepth_max));

        let b01 = i32::from(t2_0[x + 1]);
        let d01 = i32::from(t1_0[x + 1]) - b01;
        let n0 = (38 + ((d01.abs() + mask_rnd) >> mask_sh)).min(64);
        dst0[x + 1].write(P::clip((d01 * n0 + b01 * 64 + rnd) >> sh, bitdepth_max));

        let b10 = i32::from(t2_1[x]);
        let d10 = i32::from(t1_1[x]) - b10;
        let m1 = (38 + ((d10.abs() + mask_rnd) >> mask_sh)).min(64);
        dst1[x].write(P::clip((d10 * m1 + b10 * 64 + rnd) >> sh, bitdepth_max));

        let b11 = i32::from(t2_1[x + 1]);
        let d11 = i32::from(t1_1[x + 1]) - b11;
        let n1 = (38 + ((d11.abs() + mask_rnd) >> mask_sh)).min(64);
        dst1[x + 1].write(P::clip((d11 * n1 + b11 * 64 + rnd) >> sh, bitdepth_max));

        out_m[k].write(((m0 + n0 + m1 + n1 + 2 - sign) >> 2) as u8);
    }
}

/// Blends one row of `tmp` into initialized `dst` in place using per-sample `mask`.
#[inline(always)]
pub(crate) fn blend_row<P: McPixel>(dst: &mut [P], tmp: &[P], mask: &[u8]) {
    let w = dst.len();
    let t = &tmp[..w];
    let m = &mask[..w];
    for x in 0..w {
        let mv = i32::from(m[x]);
        dst[x] = P::from_i32((dst[x].into() * (64 - mv) + t[x].into() * mv + 32) >> 6);
    }
}

/// OBMC vertical blend for one row (`dst` and `tmp` have length `w_eff = (w * 3) >> 2`).
#[inline(always)]
pub(crate) fn blend_v_row<P: McPixel>(dst: &mut [P], tmp: &[P], w: usize) {
    let w_eff = (w * 3) >> 2;
    let mask = &dav1d_obmc_masks.0[w..w + w_eff];
    blend_row(&mut dst[..w_eff], &tmp[..w_eff], mask);
}

/// OBMC horizontal blend for one row with scalar mask weight `m`.
#[inline(always)]
pub(crate) fn blend_h_row<P: McPixel>(dst: &mut [P], tmp: &[P], m: i32) {
    let w = dst.len();
    let t = &tmp[..w];
    let inv = 64 - m;
    for x in 0..w {
        dst[x] = P::from_i32((dst[x].into() * inv + t[x].into() * m + 32) >> 6);
    }
}

/// Returns the OBMC mask slice for [`blend_h_row`] rows (`length = (h * 3) >> 2`).
#[inline(always)]
pub(crate) fn obmc_h_mask(h: usize) -> &'static [u8] {
    let h_eff = (h * 3) >> 2;
    &dav1d_obmc_masks.0[h..h + h_eff]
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
        let s: &[P; 15] = src_row[..15].try_into().unwrap();
        let mut tmx = mx;
        for x in 0..8 {
            let f = &dav1d_mc_warp_filter.0[(64 + ((tmx + 512) >> 10)) as usize];
            let sum = i32::from(f[0]) * s[x].into()
                + i32::from(f[1]) * s[x + 1].into()
                + i32::from(f[2]) * s[x + 2].into()
                + i32::from(f[3]) * s[x + 3].into()
                + i32::from(f[4]) * s[x + 4].into()
                + i32::from(f[5]) * s[x + 5].into()
                + i32::from(f[6]) * s[x + 6].into()
                + i32::from(f[7]) * s[x + 7].into();
            mid_row[x] = ((sum + h_rnd) >> h_shift) as i16;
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
        let r0 = &mid[y];
        let r1 = &mid[y + 1];
        let r2 = &mid[y + 2];
        let r3 = &mid[y + 3];
        let r4 = &mid[y + 4];
        let r5 = &mid[y + 5];
        let r6 = &mid[y + 6];
        let r7 = &mid[y + 7];
        let out = &mut dst_row[..8];
        let mut tmy = my;
        for x in 0..8 {
            let f = &dav1d_mc_warp_filter.0[(64 + ((tmy + 512) >> 10)) as usize];
            let sum = i32::from(f[0]) * i32::from(r0[x])
                + i32::from(f[1]) * i32::from(r1[x])
                + i32::from(f[2]) * i32::from(r2[x])
                + i32::from(f[3]) * i32::from(r3[x])
                + i32::from(f[4]) * i32::from(r4[x])
                + i32::from(f[5]) * i32::from(r5[x])
                + i32::from(f[6]) * i32::from(r6[x])
                + i32::from(f[7]) * i32::from(r7[x]);
            out[x].write(P::clip((sum + v_rnd) >> v_shift, bitdepth_max));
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
        let r0 = &mid[y];
        let r1 = &mid[y + 1];
        let r2 = &mid[y + 2];
        let r3 = &mid[y + 3];
        let r4 = &mid[y + 4];
        let r5 = &mid[y + 5];
        let r6 = &mid[y + 6];
        let r7 = &mid[y + 7];
        let out = &mut tmp_row[..8];
        let mut tmy = my;
        for x in 0..8 {
            let f = &dav1d_mc_warp_filter.0[(64 + ((tmy + 512) >> 10)) as usize];
            let sum = i32::from(f[0]) * i32::from(r0[x])
                + i32::from(f[1]) * i32::from(r1[x])
                + i32::from(f[2]) * i32::from(r2[x])
                + i32::from(f[3]) * i32::from(r3[x])
                + i32::from(f[4]) * i32::from(r4[x])
                + i32::from(f[5]) * i32::from(r5[x])
                + i32::from(f[6]) * i32::from(r6[x])
                + i32::from(f[7]) * i32::from(r7[x]);
            out[x].write((((sum + v_rnd) >> 7) - P::PREP_BIAS) as i16);
            tmy += c;
        }
        my += d;
    }
}

/// Clamped coordinates and border extension counts for edge emulation.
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

/// Fills one center row of an emulated-edge block by copying `src_row` and
/// extending the left/right border samples.
#[inline(always)]
pub(crate) fn emu_edge_center_row<P: McPixel>(
    dst_row: &mut [MaybeUninit<P>],
    src_row: &[P],
    left_ext: usize,
    right_ext: usize,
) {
    let center_w = src_row.len();
    let (left, rest) = dst_row.split_at_mut(left_ext);
    let (center, right) = rest.split_at_mut(center_w);
    center.write_copy_of_slice(src_row);
    if left_ext != 0 {
        left.fill(MaybeUninit::new(src_row[0]));
    }
    if right_ext != 0 {
        right.fill(MaybeUninit::new(src_row[center_w - 1]));
    }
}

/// Replicates an already-filled row of `MaybeUninit<P>` into a top/bottom border row.
#[inline(always)]
pub(crate) fn copy_uninit_row<P: McPixel>(
    dst_row: &mut [MaybeUninit<P>],
    src_row: &[MaybeUninit<P>],
) {
    dst_row.copy_from_slice(src_row);
}

/// Horizontally upscales one row using the 8-tap super-resolution filter.
pub(crate) fn resize_row<P: McPixel>(
    dst: &mut [MaybeUninit<P>],
    src: &[P],
    dx: i32,
    mx0: i32,
    bitdepth_max: i32,
) {
    let dst_w = dst.len();
    let src_len = src.len();
    if dst_w == 0 || src_len == 0 {
        return;
    }
    assert!(dx >= 0, "resize step dx must be non-negative");
    assert!((0..0x4000).contains(&mx0), "resize mx0 out of range");

    let src_max = (src_len as i32) - 1;
    let interior_max = src_max - 4;
    let mut mx = mx0;
    let mut src_x: i32 = -1;
    let mut x = 0usize;

    // Left border (src_x < 3): clamp taps at the left edge.
    while x < dst_w && src_x < 3 {
        let f = &dav1d_resize_filter.0[((mx >> 8) & 63) as usize];
        let sum = i32::from(f[0]) * src[(src_x - 3).clamp(0, src_max) as usize].into()
            + i32::from(f[1]) * src[(src_x - 2).clamp(0, src_max) as usize].into()
            + i32::from(f[2]) * src[(src_x - 1).clamp(0, src_max) as usize].into()
            + i32::from(f[3]) * src[src_x.clamp(0, src_max) as usize].into()
            + i32::from(f[4]) * src[(src_x + 1).clamp(0, src_max) as usize].into()
            + i32::from(f[5]) * src[(src_x + 2).clamp(0, src_max) as usize].into()
            + i32::from(f[6]) * src[(src_x + 3).clamp(0, src_max) as usize].into()
            + i32::from(f[7]) * src[(src_x + 4).clamp(0, src_max) as usize].into();
        dst[x].write(P::clip((-sum + 64) >> 7, bitdepth_max));
        mx += dx;
        src_x += mx >> 14;
        mx &= 0x3fff;
        x += 1;
    }

    // Unclamped interior: `src_x >= 3` and `src_x + 4 <= src_max`, so
    // `src[src_x - 3 .. src_x + 5]` lies strictly within `src`.
    while x < dst_w && src_x <= interior_max {
        let f = &dav1d_resize_filter.0[((mx >> 8) & 63) as usize];
        let base = (src_x - 3) as usize;
        let taps: &[P; 8] = src[base..base + 8].try_into().unwrap();
        let sum = dot8_pixels(f, taps);
        dst[x].write(P::clip((-sum + 64) >> 7, bitdepth_max));
        mx += dx;
        src_x += mx >> 14;
        mx &= 0x3fff;
        x += 1;
    }

    // Right border (src_x + 4 > src_max): clamp taps at the right edge.
    while x < dst_w {
        let f = &dav1d_resize_filter.0[((mx >> 8) & 63) as usize];
        let sum = i32::from(f[0]) * src[(src_x - 3).clamp(0, src_max) as usize].into()
            + i32::from(f[1]) * src[(src_x - 2).clamp(0, src_max) as usize].into()
            + i32::from(f[2]) * src[(src_x - 1).clamp(0, src_max) as usize].into()
            + i32::from(f[3]) * src[src_x.clamp(0, src_max) as usize].into()
            + i32::from(f[4]) * src[(src_x + 1).clamp(0, src_max) as usize].into()
            + i32::from(f[5]) * src[(src_x + 2).clamp(0, src_max) as usize].into()
            + i32::from(f[6]) * src[(src_x + 3).clamp(0, src_max) as usize].into()
            + i32::from(f[7]) * src[(src_x + 4).clamp(0, src_max) as usize].into();
        dst[x].write(P::clip((-sum + 64) >> 7, bitdepth_max));
        mx += dx;
        src_x += mx >> 14;
        mx &= 0x3fff;
        x += 1;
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
        let tmp = [100u8, 120, 140, 160, 180, 200, 220, 240];
        let m = [0u8, 16, 32, 64, 64, 32, 16, 0];
        blend_row(&mut r0, &tmp[0..4], &m[0..4]);
        blend_row(&mut r1, &tmp[4..8], &m[4..8]);
        assert_eq!(r0, [10, 45, 85, 160]);
        assert_eq!(r1, [180, 130, 108, 80]);

        let mut r0_16 = [100u16, 1000];
        blend_row(&mut r0_16, &[300, 2000], &[32, 16]);
        assert_eq!(r0_16, [200, 1250]);
    }
}
