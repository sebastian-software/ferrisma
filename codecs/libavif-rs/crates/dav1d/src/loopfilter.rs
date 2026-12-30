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

//! Safe, bit-depth-generic scalar AV1 deblocking loopfilter.
//!
//! Shared implementation of upstream's `src/loopfilter_tmpl.c` for both 8-bit
//! (`u8`) and 10/12-bit (`u16`) samples. The DSP function-table shims live in
//! `b8/loopfilter_tmpl.rs` and `b16/loopfilter_tmpl.rs`.

#![forbid(unsafe_code)]

use crate::types::Av1FilterLUT;

/// Sample type processed by the generic scalar loopfilter (`u8` for 8-bit,
/// `u16` for 10/12-bit).
pub(crate) trait LpfPixel: Copy {
    fn to_i32(self) -> i32;
    fn from_i32(value: i32) -> Self;
    fn bitdepth_min_8(bitdepth_max: i32) -> i32;
    fn clip(value: i32, bitdepth_max: i32) -> Self;
}

impl LpfPixel for u8 {
    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn from_i32(value: i32) -> Self {
        value as u8
    }

    #[inline(always)]
    fn bitdepth_min_8(_bitdepth_max: i32) -> i32 {
        0
    }

    #[inline(always)]
    fn clip(value: i32, _bitdepth_max: i32) -> Self {
        value.clamp(0, 255) as u8
    }
}

impl LpfPixel for u16 {
    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn from_i32(value: i32) -> Self {
        value as u16
    }

    #[inline(always)]
    fn bitdepth_min_8(bitdepth_max: i32) -> i32 {
        32 - (bitdepth_max as u32).leading_zeros() as i32 - 8
    }

    #[inline(always)]
    fn clip(value: i32, bitdepth_max: i32) -> Self {
        value.clamp(0, bitdepth_max) as u16
    }
}

/// Number of samples read on each side of the block edge for filter width `wd`.
///
/// The filter accesses `[-half .. +half]` (i.e. `2 * half` samples total):
/// - `wd == 4`: `[-2..+2)` (4 samples)
/// - `wd == 6`: `[-3..+3)` (6 samples)
/// - `wd == 8`: `[-4..+4)` (8 samples)
/// - `wd == 16`: `[-7..+7)` (14 samples)
#[inline(always)]
pub(crate) const fn filter_half_width(wd: i32) -> usize {
    match wd {
        4 => 2,
        6 => 3,
        8 => 4,
        16 => 7,
        _ => panic!("unsupported loopfilter width"),
    }
}

trait FilterTap<P: LpfPixel> {
    fn get(&self, idx: usize) -> i32;
    fn set(&mut self, idx: usize, val: P);
}

struct HorizLine<'a, P>(&'a mut [P]);

impl<P: LpfPixel> FilterTap<P> for HorizLine<'_, P> {
    #[inline(always)]
    fn get(&self, idx: usize) -> i32 {
        self.0[idx].to_i32()
    }

    #[inline(always)]
    fn set(&mut self, idx: usize, val: P) {
        self.0[idx] = val;
    }
}

struct VertCol<'a, 'b, P> {
    rows: &'a mut [&'b mut [P; 4]],
    col: usize,
}

impl<P: LpfPixel> FilterTap<P> for VertCol<'_, '_, P> {
    #[inline(always)]
    fn get(&self, idx: usize) -> i32 {
        self.rows[idx][self.col].to_i32()
    }

    #[inline(always)]
    fn set(&mut self, idx: usize, val: P) {
        self.rows[idx][self.col] = val;
    }
}

/// Applies the 1D AV1 deblocking filter to a single line centered at `half`
/// (`p0` at `half - 1`, `q0` at `half`).
#[inline(always)]
fn filter_1d<P: LpfPixel, T: FilterTap<P>>(
    tap: &mut T,
    half: usize,
    e: i32,
    i: i32,
    h: i32,
    f: i32,
    wd: i32,
    bitdepth_min_8: i32,
    bitdepth_max: i32,
) {
    let p1 = tap.get(half - 2);
    let p0 = tap.get(half - 1);
    let q0 = tap.get(half);
    let q1 = tap.get(half + 1);

    let mut p2 = 0;
    let mut p3 = 0;
    let mut q2 = 0;
    let mut q3 = 0;

    let mut fm = (p1 - p0).abs() <= i
        && (q1 - q0).abs() <= i
        && (p0 - q0).abs() * 2 + ((p1 - q1).abs() >> 1) <= e;
    if wd > 4 {
        p2 = tap.get(half - 3);
        q2 = tap.get(half + 2);
        fm &= (p2 - p1).abs() <= i && (q2 - q1).abs() <= i;
        if wd > 6 {
            p3 = tap.get(half - 4);
            q3 = tap.get(half + 3);
            fm &= (p3 - p2).abs() <= i && (q3 - q2).abs() <= i;
        }
    }
    if !fm {
        return;
    }

    let mut p6 = 0;
    let mut p5 = 0;
    let mut p4 = 0;
    let mut q4 = 0;
    let mut q5 = 0;
    let mut q6 = 0;
    let mut flat8out = false;
    let mut flat8in = false;

    if wd >= 16 {
        p6 = tap.get(half - 7);
        p5 = tap.get(half - 6);
        p4 = tap.get(half - 5);
        q4 = tap.get(half + 4);
        q5 = tap.get(half + 5);
        q6 = tap.get(half + 6);
        flat8out = (p6 - p0).abs() <= f
            && (p5 - p0).abs() <= f
            && (p4 - p0).abs() <= f
            && (q4 - q0).abs() <= f
            && (q5 - q0).abs() <= f
            && (q6 - q0).abs() <= f;
    }
    if wd >= 6 {
        flat8in = (p2 - p0).abs() <= f
            && (p1 - p0).abs() <= f
            && (q1 - q0).abs() <= f
            && (q2 - q0).abs() <= f;
    }
    if wd >= 8 {
        flat8in &= (p3 - p0).abs() <= f && (q3 - q0).abs() <= f;
    }

    if wd >= 16 && flat8out && flat8in {
        tap.set(
            half - 6,
            P::from_i32((p6 * 7 + p5 * 2 + p4 * 2 + p3 + p2 + p1 + p0 + q0 + 8) >> 4),
        );
        tap.set(
            half - 5,
            P::from_i32((p6 * 5 + p5 * 2 + p4 * 2 + p3 * 2 + p2 + p1 + p0 + q0 + q1 + 8) >> 4),
        );
        tap.set(
            half - 4,
            P::from_i32((p6 * 4 + p5 + p4 * 2 + p3 * 2 + p2 * 2 + p1 + p0 + q0 + q1 + q2 + 8) >> 4),
        );
        tap.set(
            half - 3,
            P::from_i32(
                (p6 * 3 + p5 + p4 + p3 * 2 + p2 * 2 + p1 * 2 + p0 + q0 + q1 + q2 + q3 + 8) >> 4,
            ),
        );
        tap.set(
            half - 2,
            P::from_i32(
                (p6 * 2 + p5 + p4 + p3 + p2 * 2 + p1 * 2 + p0 * 2 + q0 + q1 + q2 + q3 + q4 + 8)
                    >> 4,
            ),
        );
        tap.set(
            half - 1,
            P::from_i32(
                (p6 + p5 + p4 + p3 + p2 + p1 * 2 + p0 * 2 + q0 * 2 + q1 + q2 + q3 + q4 + q5 + 8)
                    >> 4,
            ),
        );
        tap.set(
            half,
            P::from_i32(
                (p5 + p4 + p3 + p2 + p1 + p0 * 2 + q0 * 2 + q1 * 2 + q2 + q3 + q4 + q5 + q6 + 8)
                    >> 4,
            ),
        );
        tap.set(
            half + 1,
            P::from_i32(
                (p4 + p3 + p2 + p1 + p0 + q0 * 2 + q1 * 2 + q2 * 2 + q3 + q4 + q5 + q6 * 2 + 8)
                    >> 4,
            ),
        );
        tap.set(
            half + 2,
            P::from_i32(
                (p3 + p2 + p1 + p0 + q0 + q1 * 2 + q2 * 2 + q3 * 2 + q4 + q5 + q6 * 3 + 8) >> 4,
            ),
        );
        tap.set(
            half + 3,
            P::from_i32((p2 + p1 + p0 + q0 + q1 + q2 * 2 + q3 * 2 + q4 * 2 + q5 + q6 * 4 + 8) >> 4),
        );
        tap.set(
            half + 4,
            P::from_i32((p1 + p0 + q0 + q1 + q2 + q3 * 2 + q4 * 2 + q5 * 2 + q6 * 5 + 8) >> 4),
        );
        tap.set(
            half + 5,
            P::from_i32((p0 + q0 + q1 + q2 + q3 + q4 * 2 + q5 * 2 + q6 * 7 + 8) >> 4),
        );
    } else if wd >= 8 && flat8in {
        tap.set(
            half - 3,
            P::from_i32((p3 * 3 + 2 * p2 + p1 + p0 + q0 + 4) >> 3),
        );
        tap.set(
            half - 2,
            P::from_i32((p3 * 2 + p2 + 2 * p1 + p0 + q0 + q1 + 4) >> 3),
        );
        tap.set(
            half - 1,
            P::from_i32((p3 + p2 + p1 + 2 * p0 + q0 + q1 + q2 + 4) >> 3),
        );
        tap.set(
            half,
            P::from_i32((p2 + p1 + p0 + 2 * q0 + q1 + q2 + q3 + 4) >> 3),
        );
        tap.set(
            half + 1,
            P::from_i32((p1 + p0 + q0 + 2 * q1 + q2 + q3 * 2 + 4) >> 3),
        );
        tap.set(
            half + 2,
            P::from_i32((p0 + q0 + q1 + 2 * q2 + q3 * 3 + 4) >> 3),
        );
    } else if wd == 6 && flat8in {
        tap.set(
            half - 2,
            P::from_i32((p2 * 3 + 2 * p1 + 2 * p0 + q0 + 4) >> 3),
        );
        tap.set(
            half - 1,
            P::from_i32((p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3),
        );
        tap.set(
            half,
            P::from_i32((p1 + 2 * p0 + 2 * q0 + 2 * q1 + q2 + 4) >> 3),
        );
        tap.set(
            half + 1,
            P::from_i32((p0 + 2 * q0 + 2 * q1 + 3 * q2 + 4) >> 3),
        );
    } else {
        let hev = (p1 - p0).abs() > h || (q1 - q0).abs() > h;
        let f_min = -128 * (1 << bitdepth_min_8);
        let f_max = (128 << bitdepth_min_8) - 1;
        if hev {
            let f_diff = (p1 - q1).clamp(f_min, f_max);
            let f_val = (3 * (q0 - p0) + f_diff).clamp(f_min, f_max);
            let f1 = (f_val + 4).min(f_max) >> 3;
            let f2 = (f_val + 3).min(f_max) >> 3;
            tap.set(half - 1, P::clip(p0 + f2, bitdepth_max));
            tap.set(half, P::clip(q0 - f1, bitdepth_max));
        } else {
            let f_val = (3 * (q0 - p0)).clamp(f_min, f_max);
            let f1 = (f_val + 4).min(f_max) >> 3;
            let f2 = (f_val + 3).min(f_max) >> 3;
            tap.set(half - 1, P::clip(p0 + f2, bitdepth_max));
            tap.set(half, P::clip(q0 - f1, bitdepth_max));
            let f_outer = (f1 + 1) >> 1;
            tap.set(half - 2, P::clip(p1 + f_outer, bitdepth_max));
            tap.set(half + 1, P::clip(q1 - f_outer, bitdepth_max));
        }
    }
}

/// Filters a single horizontal row segment of length `2 * filter_half_width(wd)`.
#[inline(always)]
pub(crate) fn loop_filter_h_line<P: LpfPixel>(
    line: &mut [P],
    e: i32,
    i: i32,
    h: i32,
    wd: i32,
    bitdepth_max: i32,
) {
    let half = filter_half_width(wd);
    debug_assert_eq!(line.len(), 2 * half);
    let bitdepth_min_8 = P::bitdepth_min_8(bitdepth_max);
    let f = 1 << bitdepth_min_8;
    let e = e << bitdepth_min_8;
    let i = i << bitdepth_min_8;
    let h = h << bitdepth_min_8;
    let mut tap = HorizLine(line);
    filter_1d(&mut tap, half, e, i, h, f, wd, bitdepth_min_8, bitdepth_max);
}

/// Filters 4 adjacent vertical columns across `rows` (length `2 * filter_half_width(wd)`),
/// where `rows[0]` is offset `-half` and `rows[half]` is offset `0` (`q0`).
#[inline(always)]
pub(crate) fn loop_filter_v_4<P: LpfPixel>(
    rows: &mut [&mut [P; 4]],
    e: i32,
    i: i32,
    h: i32,
    wd: i32,
    bitdepth_max: i32,
) {
    let half = filter_half_width(wd);
    debug_assert_eq!(rows.len(), 2 * half);
    let bitdepth_min_8 = P::bitdepth_min_8(bitdepth_max);
    let f = 1 << bitdepth_min_8;
    let e = e << bitdepth_min_8;
    let i = i << bitdepth_min_8;
    let h = h << bitdepth_min_8;
    for col in 0..4 {
        let mut tap = VertCol { rows, col };
        filter_1d(&mut tap, half, e, i, h, f, wd, bitdepth_min_8, bitdepth_max);
    }
}

/// Iterates every active 4-pixel segment in `vmask` (for luma `vmask.len() >= 3`,
/// for chroma `vmask.len() >= 2`), resolves its filter thresholds from `lut`,
/// and invokes `apply_edge(pos, e, i, h, wd)`.
#[inline(always)]
pub(crate) fn loop_filter_sb_plan(
    vmask: &[u32],
    is_uv: bool,
    mut get_level: impl FnMut(usize) -> u8,
    lut: &Av1FilterLUT,
    mut apply_edge: impl FnMut(usize, i32, i32, i32, i32),
) {
    let vm = if is_uv {
        vmask[0] | vmask[1]
    } else {
        vmask[0] | vmask[1] | vmask[2]
    };
    let mut rem = vm;
    while rem != 0 {
        let pos = rem.trailing_zeros() as usize;
        let bit = 1u32 << pos;
        rem &= rem - 1;
        let level = usize::from(get_level(pos));
        if level == 0 {
            continue;
        }
        let h = (level >> 4) as i32;
        let e = i32::from(lut.e[level]);
        let i = i32::from(lut.i[level]);
        let wd = if is_uv {
            let idx = i32::from((vmask[1] & bit) != 0);
            4 + 2 * idx
        } else {
            let idx = if (vmask[2] & bit) != 0 {
                2
            } else {
                i32::from((vmask[1] & bit) != 0)
            };
            4 << idx
        };
        apply_edge(pos, e, i, h, wd);
    }
}

/// Safe slice-backed horizontal loopfilter supporting positive and negative `stride`.
#[cfg(test)]
pub(crate) fn loop_filter_h_sb128_slice<P: LpfPixel>(
    buf: &mut [P],
    origin: usize,
    stride: isize,
    vmask: &[u32],
    is_uv: bool,
    mut get_level: impl FnMut(usize) -> u8,
    lut: &Av1FilterLUT,
    bitdepth_max: i32,
) {
    loop_filter_sb_plan(vmask, is_uv, &mut get_level, lut, |pos, e, i, h, wd| {
        let half = filter_half_width(wd);
        let seg_base = origin
            .checked_add_signed((pos as isize) * 4 * stride)
            .expect("loopfilter horizontal origin out of bounds");
        for r in 0..4isize {
            let start = seg_base
                .checked_add_signed(r * stride - half as isize)
                .expect("loopfilter horizontal row out of bounds");
            loop_filter_h_line(&mut buf[start..start + 2 * half], e, i, h, wd, bitdepth_max);
        }
    });
}

/// Safe slice-backed vertical loopfilter supporting positive and negative `stride`.
#[cfg(test)]
pub(crate) fn loop_filter_v_sb128_slice<P: LpfPixel>(
    buf: &mut [P],
    origin: usize,
    stride: isize,
    vmask: &[u32],
    is_uv: bool,
    mut get_level: impl FnMut(usize) -> u8,
    lut: &Av1FilterLUT,
    bitdepth_max: i32,
) {
    assert!(
        stride.unsigned_abs() >= 4,
        "vertical loopfilter requires |stride| >= 4"
    );
    loop_filter_sb_plan(vmask, is_uv, &mut get_level, lut, |pos, e, i, h, wd| {
        let half = filter_half_width(wd);
        let count = 2 * half;
        let col_base = origin + pos * 4;
        // Gather the 4 columns into stack scratch (<= 14 samples per column),
        // filter each column in safe Rust, and scatter back.
        let mut scratch = [[P::from_i32(0); 14]; 4];
        for k in 0..count {
            let row_off = (k as isize) - (half as isize);
            let row_start = col_base
                .checked_add_signed(row_off * stride)
                .expect("loopfilter vertical row out of bounds");
            for col in 0..4 {
                scratch[col][k] = buf[row_start + col];
            }
        }
        for col in 0..4 {
            loop_filter_h_line(&mut scratch[col][..count], e, i, h, wd, bitdepth_max);
        }
        for k in 0..count {
            let row_off = (k as isize) - (half as isize);
            let row_start = col_base
                .checked_add_signed(row_off * stride)
                .expect("loopfilter vertical row out of bounds");
            for col in 0..4 {
                buf[row_start + col] = scratch[col][k];
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::lf_mask::dav1d_calc_eih;

    fn make_lut(sharpness: i32) -> Av1FilterLUT {
        let mut lut = Av1FilterLUT {
            __dav1d_align_e: [],
            e: [0; 64],
            __dav1d_align_i: [],
            i: [0; 64],
            __dav1d_align_sharp: [],
            sharp: [0; 2],
        };
        dav1d_calc_eih(&mut lut, sharpness);
        lut
    }

    #[test]
    fn filter_line_exercises_flat16_flat8_flat6_narrow_and_clamping_across_bitdepths() {
        let lut = make_lut(0);
        let level = 40usize;
        let e = i32::from(lut.e[level]);
        let i = i32::from(lut.i[level]);
        let h = (level >> 4) as i32;

        // 8-bit flat16: smooth step across the edge triggers the 12-tap filter and leaves
        // outer sentinel taps p6 (idx 0) and q6 (idx 13) untouched.
        let mut line8 = [
            100u8, 100, 100, 100, 100, 100, 100, 101, 101, 101, 101, 101, 101, 101,
        ];
        loop_filter_h_line(&mut line8, e, i, h, 16, 255);
        assert_eq!(line8[0], 100);
        assert_eq!(line8[13], 101);
        assert!(line8[6] == 100 || line8[6] == 101);

        // 8-bit flat8 (wd = 8): smooth 8-sample window triggers 6-tap filter.
        let mut line8_w8 = [50u8, 50, 50, 50, 51, 51, 51, 51];
        loop_filter_h_line(&mut line8_w8, e, i, h, 8, 255);
        assert_eq!(line8_w8[0], 50);
        assert_eq!(line8_w8[7], 51);

        // 8-bit flat6 (wd = 6): smooth 6-sample window triggers 4-tap flat6 filter.
        let mut line8_w6 = [80u8, 80, 80, 81, 81, 81];
        loop_filter_h_line(&mut line8_w6, e, i, h, 6, 255);
        assert_eq!(line8_w6[0], 80);
        assert_eq!(line8_w6[5], 81);

        // 8-bit narrow filter with hev (high edge variance): only p0 and q0 change,
        // and clamping at 0 / 255 is respected.
        let mut line8_hev = [0u8, 20, 0, 20];
        loop_filter_h_line(&mut line8_hev, 120, 60, 1, 4, 255);
        assert_eq!(line8_hev[0], 0);
        assert_eq!(line8_hev[3], 20);
        assert_ne!(line8_hev[1], 20);

        // 8-bit fm == 0: sharp edge exceeds E/I, leaving every sample untouched.
        let orig = [0u8, 0, 255, 255];
        let mut untouched = orig;
        loop_filter_h_line(&mut untouched, 10, 5, 0, 4, 255);
        assert_eq!(untouched, orig);

        // 10-bit (bitdepth_max = 1023) and 12-bit (bitdepth_max = 4095) scaling & clamping.
        for (bitdepth_max, shift) in [(1023i32, 2), (4095i32, 4)] {
            // Flat16 scales F = 1 << shift; a step of 1 << shift stays flat.
            let step = 1u16 << shift;
            let lo = 100u16 << shift;
            let hi = lo + step;
            let mut line16 = [lo, lo, lo, lo, lo, lo, lo, hi, hi, hi, hi, hi, hi, hi];
            loop_filter_h_line(&mut line16, e, i, h, 16, bitdepth_max);
            assert_eq!(line16[0], lo);
            assert_eq!(line16[13], hi);
            assert!(line16[6] > lo && line16[7] < hi);

            // Clamping near 0 and bitdepth_max in narrow non-hev path.
            let mut clamp_line = [0u16, 1, bitdepth_max as u16, bitdepth_max as u16];
            loop_filter_h_line(&mut clamp_line, 193, 63, 63, 4, bitdepth_max);
            for &px in &clamp_line {
                assert!(i32::from(px) <= bitdepth_max);
            }
        }
    }

    #[test]
    fn negative_stride_matches_vertically_flipped_positive_stride_for_8_10_and_12_bit() {
        let lut = make_lut(2);
        let w = 160usize;
        let h = 160usize;
        let margin_x = 16usize;
        let margin_y = 16usize;

        // Deterministic level array with zeros to exercise neighbor fallback and skip.
        let mut levels = [0u8; 32];
        for (idx, lvl) in levels.iter_mut().enumerate() {
            *lvl = if idx % 3 == 0 {
                0
            } else {
                ((idx * 7) % 63 + 1) as u8
            };
        }
        let masks_y = [0x8001_0015u32, 0x0002_002au32, 0x0004_0040u32];
        let masks_uv = [0x0000_5555u32, 0x0000_aaaau32];

        // 8-bit positive vs negative stride (horizontal and vertical, Y and UV).
        for &(is_uv, vmask) in &[(false, &masks_y[..]), (true, &masks_uv[..])] {
            let mut pos = vec![0u8; w * h];
            for y in 0..h {
                for x in 0..w {
                    pos[y * w + x] = ((y * 13 + x * 5 + (y ^ x)) & 0xff) as u8;
                }
            }
            // Build vertically flipped copy: row r in `pos` lives at row (h - 1 - r) in `neg`.
            let mut neg = vec![0u8; w * h];
            for y in 0..h {
                neg[(h - 1 - y) * w..(h - y) * w].copy_from_slice(&pos[y * w..(y + 1) * w]);
            }

            let pos_origin = margin_y * w + margin_x;
            let neg_origin = (h - 1 - margin_y) * w + margin_x;

            // Horizontal filter (filters vertical edges along rows stepped by +/- stride).
            loop_filter_h_sb128_slice(
                &mut pos,
                pos_origin,
                w as isize,
                vmask,
                is_uv,
                |p| levels[p],
                &lut,
                255,
            );
            loop_filter_h_sb128_slice(
                &mut neg,
                neg_origin,
                -(w as isize),
                vmask,
                is_uv,
                |p| levels[p],
                &lut,
                255,
            );
            for y in 0..h {
                assert_eq!(
                    &pos[y * w..(y + 1) * w],
                    &neg[(h - 1 - y) * w..(h - y) * w],
                    "8-bit H negative stride mismatch at row {y} (is_uv={is_uv})"
                );
            }

            // Vertical filter (filters horizontal edges across rows stepped by +/- stride).
            loop_filter_v_sb128_slice(
                &mut pos,
                pos_origin,
                w as isize,
                vmask,
                is_uv,
                |p| levels[p],
                &lut,
                255,
            );
            loop_filter_v_sb128_slice(
                &mut neg,
                neg_origin,
                -(w as isize),
                vmask,
                is_uv,
                |p| levels[p],
                &lut,
                255,
            );
            for y in 0..h {
                assert_eq!(
                    &pos[y * w..(y + 1) * w],
                    &neg[(h - 1 - y) * w..(h - y) * w],
                    "8-bit V negative stride mismatch at row {y} (is_uv={is_uv})"
                );
            }
        }

        // 10-bit and 12-bit positive vs negative stride.
        for bitdepth_max in [1023i32, 4095i32] {
            let mut pos = vec![0u16; w * h];
            for y in 0..h {
                for x in 0..w {
                    pos[y * w + x] = (((y * 29 + x * 11) as i32) & bitdepth_max) as u16;
                }
            }
            let mut neg = vec![0u16; w * h];
            for y in 0..h {
                neg[(h - 1 - y) * w..(h - y) * w].copy_from_slice(&pos[y * w..(y + 1) * w]);
            }

            let pos_origin = margin_y * w + margin_x;
            let neg_origin = (h - 1 - margin_y) * w + margin_x;

            loop_filter_h_sb128_slice(
                &mut pos,
                pos_origin,
                w as isize,
                &masks_y,
                false,
                |p| levels[p],
                &lut,
                bitdepth_max,
            );
            loop_filter_h_sb128_slice(
                &mut neg,
                neg_origin,
                -(w as isize),
                &masks_y,
                false,
                |p| levels[p],
                &lut,
                bitdepth_max,
            );
            loop_filter_v_sb128_slice(
                &mut pos,
                pos_origin,
                w as isize,
                &masks_y,
                false,
                |p| levels[p],
                &lut,
                bitdepth_max,
            );
            loop_filter_v_sb128_slice(
                &mut neg,
                neg_origin,
                -(w as isize),
                &masks_y,
                false,
                |p| levels[p],
                &lut,
                bitdepth_max,
            );
            for y in 0..h {
                assert_eq!(
                    &pos[y * w..(y + 1) * w],
                    &neg[(h - 1 - y) * w..(h - y) * w],
                    "16-bit ({bitdepth_max}) negative stride mismatch at row {y}"
                );
            }
        }
    }

    #[test]
    fn narrow_wd4_does_not_read_past_edge_bounds() {
        // Only 4 samples wide (`[-2..+2)` around column 2); confirms no out-of-bounds
        // read before index 0 when wd == 4.
        let lut = make_lut(1);
        let mut buf = [
            10u8, 12, 20, 22, 10, 12, 20, 22, 10, 12, 20, 22, 10, 12, 20, 22,
        ];
        loop_filter_h_sb128_slice(&mut buf, 2, 4, &[1, 0, 0], false, |_| 30, &lut, 255);
        assert_ne!(buf[1], 12);
        assert_ne!(buf[2], 20);
    }
}
