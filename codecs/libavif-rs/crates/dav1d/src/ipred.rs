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

//! Safe generic scalar intra prediction for both 8-bit and 10/12-bit samples.
//!
//! Replaces both `b8/ipred_tmpl.rs` and `b16/ipred_tmpl.rs` (ported from
//! upstream `src/ipred_tmpl.c`). The thin `unsafe extern "C"` DSP table
//! adapters live in [`crate::ipred_dsp`].

#![forbid(unsafe_code)]

use core::mem::MaybeUninit;

use crate::common::tables::{dav1d_dr_intra_derivative, dav1d_filter_intra_taps, dav1d_sm_weights};
use crate::intra_neighbors::Pixel as NeighborPixel;

/// Sample type for generic intra prediction (`u8` for 8-bit, `u16` for 10/12-bit).
pub trait Pixel: NeighborPixel {
    const ZERO: Self;
    /// Fixed-point reciprocal for 1:2 / 2:1 non-square DC averaging (`1/3`).
    const DC_MULTIPLIER_1X2: u32;
    /// Fixed-point reciprocal for 1:4 / 4:1 non-square DC averaging (`1/5`).
    const DC_MULTIPLIER_1X4: u32;
    /// Shift accompanying [`Self::DC_MULTIPLIER_1X2`] and [`Self::DC_MULTIPLIER_1X4`].
    const DC_BASE_SHIFT: u32;

    fn to_u32(self) -> u32;
}

impl Pixel for u8 {
    const ZERO: Self = 0;
    const DC_MULTIPLIER_1X2: u32 = 0x5556;
    const DC_MULTIPLIER_1X4: u32 = 0x3334;
    const DC_BASE_SHIFT: u32 = 16;

    #[inline(always)]
    fn to_u32(self) -> u32 {
        u32::from(self)
    }
}

impl Pixel for u16 {
    const ZERO: Self = 0;
    const DC_MULTIPLIER_1X2: u32 = 0xaaab;
    const DC_MULTIPLIER_1X4: u32 = 0x6667;
    const DC_BASE_SHIFT: u32 = 17;

    #[inline(always)]
    fn to_u32(self) -> u32 {
        u32::from(self)
    }
}

/// Write-only strided 2D destination block of possibly uninitialized pixels.
///
/// Supports both positive and negative strides without requiring contiguous
/// memory or pre-initialized destination samples.
pub trait DstRows<P> {
    /// Returns row `y` (`0..height`) as a writable slice of `width` samples.
    fn row_mut(&mut self, y: usize) -> &mut [MaybeUninit<P>];
}

/// Read-only strided 2D source block of initialized pixels.
pub trait SrcRows<P> {
    /// Returns row `y` as a readable slice of initialized samples.
    fn row(&self, y: usize) -> &[P];
}

#[inline(always)]
fn iclip(v: i32, min: i32, max: i32) -> i32 {
    v.clamp(min, max)
}

#[inline(always)]
fn apply_sign(v: i32, s: i32) -> i32 {
    if s < 0 {
        -v
    } else {
        v
    }
}

#[inline]
fn splat_dc<P: Pixel>(
    dst: &mut impl DstRows<P>,
    width: usize,
    height: usize,
    dc: i32,
    bitdepth_max: i32,
) {
    assert!(dc <= bitdepth_max);
    let fill = MaybeUninit::new(P::from_int(dc));
    for y in 0..height {
        dst.row_mut(y)[..width].fill(fill);
    }
}

#[inline]
fn cfl_pred<P: Pixel>(
    dst: &mut impl DstRows<P>,
    width: usize,
    height: usize,
    dc: i32,
    ac: &[i16],
    alpha: i32,
    bitdepth_max: i32,
) {
    for y in 0..height {
        let row = &mut dst.row_mut(y)[..width];
        let ac_row = &ac[y * width..(y + 1) * width];
        for x in 0..width {
            let diff = alpha * i32::from(ac_row[x]);
            let pred = iclip(
                dc + apply_sign((diff.abs() + 32) >> 6, diff),
                0,
                bitdepth_max,
            );
            row[x].write(P::from_int(pred));
        }
    }
}

#[inline]
fn dc_gen_top<P: Pixel>(top: &[P]) -> u32 {
    let width = top.len();
    let mut dc = (width >> 1) as u32;
    for &p in top {
        dc = dc.wrapping_add(p.to_u32());
    }
    dc >> width.trailing_zeros()
}

#[inline]
fn dc_gen_left<P: Pixel>(left: &[P]) -> u32 {
    let height = left.len();
    let mut dc = (height >> 1) as u32;
    for &p in left {
        dc = dc.wrapping_add(p.to_u32());
    }
    dc >> height.trailing_zeros()
}

#[inline]
fn dc_gen<P: Pixel>(left: &[P], top: &[P]) -> u32 {
    let width = top.len();
    let height = left.len();
    let mut dc = ((width + height) >> 1) as u32;
    for &p in top {
        dc = dc.wrapping_add(p.to_u32());
    }
    for &p in left {
        dc = dc.wrapping_add(p.to_u32());
    }
    dc >>= (width + height).trailing_zeros();
    if width != height {
        let mult = if width > height * 2 || height > width * 2 {
            P::DC_MULTIPLIER_1X4
        } else {
            P::DC_MULTIPLIER_1X2
        };
        dc = dc.wrapping_mul(mult) >> P::DC_BASE_SHIFT;
    }
    dc
}

pub fn ipred_dc_top<P: Pixel>(
    dst: &mut impl DstRows<P>,
    top: &[P],
    width: usize,
    height: usize,
    bitdepth_max: i32,
) {
    splat_dc(
        dst,
        width,
        height,
        dc_gen_top(&top[..width]) as i32,
        bitdepth_max,
    );
}

pub fn ipred_cfl_top<P: Pixel>(
    dst: &mut impl DstRows<P>,
    top: &[P],
    width: usize,
    height: usize,
    ac: &[i16],
    alpha: i32,
    bitdepth_max: i32,
) {
    cfl_pred(
        dst,
        width,
        height,
        dc_gen_top(&top[..width]) as i32,
        ac,
        alpha,
        bitdepth_max,
    );
}

pub fn ipred_dc_left<P: Pixel>(
    dst: &mut impl DstRows<P>,
    left: &[P],
    width: usize,
    height: usize,
    bitdepth_max: i32,
) {
    splat_dc(
        dst,
        width,
        height,
        dc_gen_left(&left[..height]) as i32,
        bitdepth_max,
    );
}

pub fn ipred_cfl_left<P: Pixel>(
    dst: &mut impl DstRows<P>,
    left: &[P],
    width: usize,
    height: usize,
    ac: &[i16],
    alpha: i32,
    bitdepth_max: i32,
) {
    cfl_pred(
        dst,
        width,
        height,
        dc_gen_left(&left[..height]) as i32,
        ac,
        alpha,
        bitdepth_max,
    );
}

pub fn ipred_dc<P: Pixel>(
    dst: &mut impl DstRows<P>,
    left: &[P],
    top: &[P],
    width: usize,
    height: usize,
    bitdepth_max: i32,
) {
    splat_dc(
        dst,
        width,
        height,
        dc_gen(&left[..height], &top[..width]) as i32,
        bitdepth_max,
    );
}

pub fn ipred_cfl<P: Pixel>(
    dst: &mut impl DstRows<P>,
    left: &[P],
    top: &[P],
    width: usize,
    height: usize,
    ac: &[i16],
    alpha: i32,
    bitdepth_max: i32,
) {
    cfl_pred(
        dst,
        width,
        height,
        dc_gen(&left[..height], &top[..width]) as i32,
        ac,
        alpha,
        bitdepth_max,
    );
}

pub fn ipred_dc_128<P: Pixel>(
    dst: &mut impl DstRows<P>,
    width: usize,
    height: usize,
    bitdepth_max: i32,
) {
    let dc = (bitdepth_max + 1) >> 1;
    splat_dc(dst, width, height, dc, bitdepth_max);
}

pub fn ipred_cfl_128<P: Pixel>(
    dst: &mut impl DstRows<P>,
    width: usize,
    height: usize,
    ac: &[i16],
    alpha: i32,
    bitdepth_max: i32,
) {
    let dc = (bitdepth_max + 1) >> 1;
    cfl_pred(dst, width, height, dc, ac, alpha, bitdepth_max);
}

pub fn ipred_v<P: Pixel>(dst: &mut impl DstRows<P>, top: &[P], width: usize, height: usize) {
    let top = &top[..width];
    for y in 0..height {
        let row = &mut dst.row_mut(y)[..width];
        for (d, &s) in row.iter_mut().zip(top) {
            d.write(s);
        }
    }
}

/// Horizontal prediction.
///
/// `left` stores `topleft[-height..=-1]` in memory order (`left[height - 1]` is
/// `topleft[-1]`, the top-most left neighbor).
pub fn ipred_h<P: Pixel>(dst: &mut impl DstRows<P>, left: &[P], width: usize, height: usize) {
    for y in 0..height {
        let val = MaybeUninit::new(left[height - 1 - y]);
        dst.row_mut(y)[..width].fill(val);
    }
}

/// Paeth prediction.
///
/// `edge` stores `topleft[-height..=width]` (`edge[height]` is `topleft[0]`).
pub fn ipred_paeth<P: Pixel>(dst: &mut impl DstRows<P>, edge: &[P], width: usize, height: usize) {
    let topleft: i32 = edge[height].into();
    let top_row = &edge[height + 1..height + 1 + width];
    for y in 0..height {
        let left: i32 = edge[height - 1 - y].into();
        let row = &mut dst.row_mut(y)[..width];
        for x in 0..width {
            let top: i32 = top_row[x].into();
            let base = left + top - topleft;
            let ldiff = (left - base).abs();
            let tdiff = (top - base).abs();
            let tldiff = (topleft - base).abs();
            let pred = if ldiff <= tdiff && ldiff <= tldiff {
                left
            } else if tdiff <= tldiff {
                top
            } else {
                topleft
            };
            row[x].write(P::from_int(pred));
        }
    }
}

/// Smooth prediction.
///
/// `left` stores `topleft[-height..=-1]`; `top` stores `topleft[1..=width]`.
pub fn ipred_smooth<P: Pixel>(
    dst: &mut impl DstRows<P>,
    left: &[P],
    top: &[P],
    width: usize,
    height: usize,
) {
    let weights_hor = &dav1d_sm_weights.0[width..width + width];
    let weights_ver = &dav1d_sm_weights.0[height..height + height];
    let right: i32 = top[width - 1].into();
    let bottom: i32 = left[0].into();
    for y in 0..height {
        let wv = i32::from(weights_ver[y]);
        let l: i32 = left[height - 1 - y].into();
        let row = &mut dst.row_mut(y)[..width];
        for x in 0..width {
            let wh = i32::from(weights_hor[x]);
            let t: i32 = top[x].into();
            let pred = wv * t + (256 - wv) * bottom + wh * l + (256 - wh) * right;
            row[x].write(P::from_int((pred + 256) >> 9));
        }
    }
}

/// Vertical smooth prediction.
///
/// `left` stores `topleft[-height..=-1]`; `top` stores `topleft[1..=width]`.
pub fn ipred_smooth_v<P: Pixel>(
    dst: &mut impl DstRows<P>,
    left: &[P],
    top: &[P],
    width: usize,
    height: usize,
) {
    let weights_ver = &dav1d_sm_weights.0[height..height + height];
    let bottom: i32 = left[0].into();
    for y in 0..height {
        let wv = i32::from(weights_ver[y]);
        let row = &mut dst.row_mut(y)[..width];
        for x in 0..width {
            let t: i32 = top[x].into();
            let pred = wv * t + (256 - wv) * bottom;
            row[x].write(P::from_int((pred + 128) >> 8));
        }
    }
}

/// Horizontal smooth prediction.
///
/// `left` stores `topleft[-height..=-1]`; `top` stores `topleft[1..=width]`.
pub fn ipred_smooth_h<P: Pixel>(
    dst: &mut impl DstRows<P>,
    left: &[P],
    top: &[P],
    width: usize,
    height: usize,
) {
    let weights_hor = &dav1d_sm_weights.0[width..width + width];
    let right: i32 = top[width - 1].into();
    for y in 0..height {
        let l: i32 = left[height - 1 - y].into();
        let row = &mut dst.row_mut(y)[..width];
        for x in 0..width {
            let wh = i32::from(weights_hor[x]);
            let pred = wh * l + (256 - wh) * right;
            row[x].write(P::from_int((pred + 128) >> 8));
        }
    }
}

fn get_filter_strength(wh: i32, angle: i32, is_sm: i32) -> i32 {
    if is_sm != 0 {
        if wh <= 8 {
            if angle >= 64 {
                return 2;
            }
            if angle >= 40 {
                return 1;
            }
        } else if wh <= 16 {
            if angle >= 48 {
                return 2;
            }
            if angle >= 20 {
                return 1;
            }
        } else if wh <= 24 {
            if angle >= 4 {
                return 3;
            }
        } else {
            return 3;
        }
    } else if wh <= 8 {
        if angle >= 56 {
            return 1;
        }
    } else if wh <= 16 {
        if angle >= 40 {
            return 1;
        }
    } else if wh <= 24 {
        if angle >= 32 {
            return 3;
        }
        if angle >= 16 {
            return 2;
        }
        if angle >= 8 {
            return 1;
        }
    } else if wh <= 32 {
        if angle >= 32 {
            return 3;
        }
        if angle >= 4 {
            return 2;
        }
        return 1;
    } else {
        return 3;
    }
    0
}

#[inline]
fn get_upsample(wh: i32, angle: i32, is_sm: i32) -> i32 {
    i32::from(angle < 40 && wh <= (16 >> is_sm))
}

/// Applies the 5-tap intra edge filter.
///
/// `input` holds the readable neighbor samples corresponding to C's `in[from..to]`,
/// so logical index `idx` maps to `input[iclip(idx - from, 0, input.len() - 1)]`.
fn filter_edge<P: Pixel>(
    out: &mut [P],
    sz: i32,
    lim_from: i32,
    lim_to: i32,
    input: &[P],
    from: i32,
    strength: i32,
) {
    const KERNEL: [[i32; 5]; 3] = [[0, 4, 8, 4, 0], [0, 5, 6, 5, 0], [2, 4, 4, 4, 2]];
    assert!(strength > 0);
    let k = &KERNEL[(strength - 1) as usize];
    let max_idx = input.len() as i32 - 1;
    let mut i: i32 = 0;
    while i < sz.min(lim_from) {
        out[i as usize] = input[iclip(i - from, 0, max_idx) as usize];
        i += 1;
    }
    while i < lim_to.min(sz) {
        let mut s = 0;
        for (j, &tap) in k.iter().enumerate() {
            let idx = iclip(i - 2 + j as i32 - from, 0, max_idx) as usize;
            let sample: i32 = input[idx].into();
            s += sample * tap;
        }
        out[i as usize] = P::from_int((s + 8) >> 4);
        i += 1;
    }
    while i < sz {
        out[i as usize] = input[iclip(i - from, 0, max_idx) as usize];
        i += 1;
    }
}

/// Upsamples an edge by 2x using the 4-tap `[-1, 9, 9, -1]` filter.
///
/// `input` holds the readable neighbor samples corresponding to C's `in[from..to]`.
fn upsample_edge<P: Pixel>(out: &mut [P], hsz: i32, input: &[P], from: i32, bitdepth_max: i32) {
    const KERNEL: [i32; 4] = [-1, 9, 9, -1];
    let max_idx = input.len() as i32 - 1;
    let mut i: i32 = 0;
    while i < hsz - 1 {
        out[(i * 2) as usize] = input[iclip(i - from, 0, max_idx) as usize];
        let mut s = 0;
        for (j, &tap) in KERNEL.iter().enumerate() {
            let idx = iclip(i + j as i32 - 1 - from, 0, max_idx) as usize;
            let sample: i32 = input[idx].into();
            s += sample * tap;
        }
        out[(i * 2 + 1) as usize] = P::from_int(iclip((s + 8) >> 4, 0, bitdepth_max));
        i += 1;
    }
    out[(i * 2) as usize] = input[iclip(i - from, 0, max_idx) as usize];
}

/// Directional prediction in zone 1 (`angle < 90`).
///
/// `edge` stores `topleft[0..=width + min(width, height)]`.
pub fn ipred_z1<P: Pixel>(
    dst: &mut impl DstRows<P>,
    edge: &[P],
    width: usize,
    height: usize,
    mut angle: i32,
    bitdepth_max: i32,
) {
    let is_sm = (angle >> 9) & 1;
    let enable_intra_edge_filter = angle >> 10;
    angle &= 511;
    assert!(angle < 90);

    let mut dx = i32::from(dav1d_dr_intra_derivative[(angle >> 1) as usize]);
    let mut top_out = [P::ZERO; 128];
    let wh = (width + height) as i32;
    let upsample_above = if enable_intra_edge_filter != 0 {
        get_upsample(wh, 90 - angle, is_sm)
    } else {
        0
    };

    let (top, max_base_x): (&[P], i32) = if upsample_above != 0 {
        upsample_edge(&mut top_out, wh, edge, -1, bitdepth_max);
        dx <<= 1;
        (&top_out, 2 * wh - 2)
    } else {
        let filter_strength = if enable_intra_edge_filter != 0 {
            get_filter_strength(wh, 90 - angle, is_sm)
        } else {
            0
        };
        if filter_strength != 0 {
            filter_edge(&mut top_out, wh, 0, wh, edge, -1, filter_strength);
            (&top_out, wh - 1)
        } else {
            (&edge[1..], (width + width.min(height) - 1) as i32)
        }
    };

    let base_inc = 1 + upsample_above;
    let mut xpos = dx;
    for y in 0..height {
        let frac = xpos & 0x3e;
        let mut base = xpos >> 6;
        let row = &mut dst.row_mut(y)[..width];
        for x in 0..width {
            if base < max_base_x {
                let a: i32 = top[base as usize].into();
                let b: i32 = top[(base + 1) as usize].into();
                let v = a * (64 - frac) + b * frac;
                row[x].write(P::from_int((v + 32) >> 6));
                base += base_inc;
            } else {
                let fill = MaybeUninit::new(top[max_base_x as usize]);
                row[x..width].fill(fill);
                break;
            }
        }
        xpos += dx;
    }
}

/// Directional prediction in zone 2 (`90 < angle < 180`).
///
/// `edge_in` stores `topleft[-height..=width]` (`edge_in[height]` is `topleft[0]`).
pub fn ipred_z2<P: Pixel>(
    dst: &mut impl DstRows<P>,
    edge_in: &[P],
    width: usize,
    height: usize,
    mut angle: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    let is_sm = (angle >> 9) & 1;
    let enable_intra_edge_filter = angle >> 10;
    angle &= 511;
    assert!(angle > 90 && angle < 180);

    let mut dy = i32::from(dav1d_dr_intra_derivative[((angle - 90) >> 1) as usize]);
    let mut dx = i32::from(dav1d_dr_intra_derivative[((180 - angle) >> 1) as usize]);
    let wh = (width + height) as i32;
    let upsample_left = if enable_intra_edge_filter != 0 {
        get_upsample(wh, 180 - angle, is_sm)
    } else {
        0
    };
    let upsample_above = if enable_intra_edge_filter != 0 {
        get_upsample(wh, angle - 90, is_sm)
    } else {
        0
    };

    // Center at index 65 inside 131 elements (offsets -65..=+65). The extra
    // slot on each side keeps non-AV1 test angles (where `dx == 0` or `dy == 0`,
    // giving `frac == 0` at index ±65) strictly in bounds without affecting any
    // valid pixel value.
    const CENTER: usize = 65;
    let mut edge = [P::ZERO; 131];

    let top_in = &edge_in[height..height + 1 + width];
    let left_in = &edge_in[..height + 1];

    if upsample_above != 0 {
        upsample_edge(
            &mut edge[CENTER..],
            width as i32 + 1,
            top_in,
            0,
            bitdepth_max,
        );
        dx <<= 1;
    } else {
        let filter_strength = if enable_intra_edge_filter != 0 {
            get_filter_strength(wh, angle - 90, is_sm)
        } else {
            0
        };
        if filter_strength != 0 {
            filter_edge(
                &mut edge[CENTER + 1..],
                width as i32,
                0,
                max_width,
                top_in,
                -1,
                filter_strength,
            );
        } else {
            edge[CENTER + 1..CENTER + 1 + width].copy_from_slice(&top_in[1..1 + width]);
        }
    }

    if upsample_left != 0 {
        upsample_edge(
            &mut edge[CENTER - height * 2..],
            height as i32 + 1,
            left_in,
            0,
            bitdepth_max,
        );
        dy <<= 1;
    } else {
        let filter_strength = if enable_intra_edge_filter != 0 {
            get_filter_strength(wh, 180 - angle, is_sm)
        } else {
            0
        };
        if filter_strength != 0 {
            filter_edge(
                &mut edge[CENTER - height..],
                height as i32,
                height as i32 - max_height,
                height as i32,
                left_in,
                0,
                filter_strength,
            );
        } else {
            edge[CENTER - height..CENTER].copy_from_slice(&left_in[..height]);
        }
    }
    edge[CENTER] = edge_in[height];

    let base_inc_x = 1 + upsample_above;
    let left_origin = CENTER as i32 - (1 + upsample_left);
    let mut xpos = ((1 + upsample_above) << 6) - dx;
    for y in 0..height {
        let mut base_x = xpos >> 6;
        let frac_x = xpos & 0x3e;
        let mut ypos = ((y as i32) << (6 + upsample_left)) - dy;
        let row = &mut dst.row_mut(y)[..width];
        for x in 0..width {
            let v = if base_x >= 0 {
                let idx = (CENTER as i32 + base_x) as usize;
                let a: i32 = edge[idx].into();
                let b: i32 = edge[idx + 1].into();
                a * (64 - frac_x) + b * frac_x
            } else {
                let base_y = ypos >> 6;
                assert!(base_y >= -(1 + upsample_left));
                let frac_y = ypos & 0x3e;
                let idx = (left_origin - base_y) as usize;
                let a: i32 = edge[idx].into();
                let b: i32 = edge[idx - 1].into();
                a * (64 - frac_y) + b * frac_y
            };
            row[x].write(P::from_int((v + 32) >> 6));
            base_x += base_inc_x;
            ypos -= dy;
        }
        xpos -= dx;
    }
}

/// Directional prediction in zone 3 (`angle > 180`).
///
/// `edge` stores `topleft[-(height + min(width, height))..=0]`.
pub fn ipred_z3<P: Pixel>(
    dst: &mut impl DstRows<P>,
    edge: &[P],
    width: usize,
    height: usize,
    mut angle: i32,
    bitdepth_max: i32,
) {
    let is_sm = (angle >> 9) & 1;
    let enable_intra_edge_filter = angle >> 10;
    angle &= 511;
    assert!(angle > 180);

    let mut dy = i32::from(dav1d_dr_intra_derivative[((270 - angle) >> 1) as usize]);
    let mut left_out = [P::ZERO; 128];
    let wh = (width + height) as i32;
    let from = (width as i32 - height as i32).max(0);
    let upsample_left = if enable_intra_edge_filter != 0 {
        get_upsample(wh, angle - 180, is_sm)
    } else {
        0
    };

    let (left, max_base_y): (&[P], i32) = if upsample_left != 0 {
        upsample_edge(&mut left_out, wh, edge, from, bitdepth_max);
        dy <<= 1;
        (&left_out, 2 * wh - 2)
    } else {
        let filter_strength = if enable_intra_edge_filter != 0 {
            get_filter_strength(wh, angle - 180, is_sm)
        } else {
            0
        };
        if filter_strength != 0 {
            filter_edge(&mut left_out, wh, 0, wh, edge, from, filter_strength);
            (&left_out, wh - 1)
        } else {
            (edge, (height + width.min(height) - 1) as i32)
        }
    };

    let base_inc = 1 + upsample_left;
    let mut ypos = dy;
    for x in 0..width {
        let frac = ypos & 0x3e;
        let mut base = ypos >> 6;
        let mut y = 0;
        while y < height {
            if base < max_base_y {
                let idx = (max_base_y - base) as usize;
                let a: i32 = left[idx].into();
                let b: i32 = left[idx - 1].into();
                let v = a * (64 - frac) + b * frac;
                dst.row_mut(y)[x].write(P::from_int((v + 32) >> 6));
                y += 1;
                base += base_inc;
            } else {
                let fill = left[0];
                while y < height {
                    dst.row_mut(y)[x].write(fill);
                    y += 1;
                }
                break;
            }
        }
        ypos += dy;
    }
}

#[cfg(target_arch = "x86_64")]
const FLT_INCR: usize = 2;
#[cfg(not(target_arch = "x86_64"))]
const FLT_INCR: usize = 1;

/// Recursive 4x2 filter intra prediction.
///
/// `edge` stores `topleft[-height..=width]` (`edge[height]` is `topleft[0]`).
/// Tracks the previous row and right-edge column in local arrays so `dst`
/// remains strictly write-only.
pub fn ipred_filter<P: Pixel>(
    dst: &mut impl DstRows<P>,
    edge: &[P],
    width: usize,
    height: usize,
    mut filt_idx: i32,
    bitdepth_max: i32,
) {
    filt_idx &= 511;
    assert!(filt_idx < 5);
    assert!(width <= 64);

    let filter = &dav1d_filter_intra_taps.0[filt_idx as usize];
    let (o1, o3, o5): (usize, usize, usize) = if cfg!(target_arch = "x86_64") {
        (1, 17, 33)
    } else {
        (8, 24, 40)
    };

    let mut top_row = [P::ZERO; 64];
    top_row[..width].copy_from_slice(&edge[height + 1..height + 1 + width]);
    let mut next_top_row = [P::ZERO; 64];

    for y in (0..height).step_by(2) {
        let mut p0: i32 = edge[height - y].into();
        let mut p5: i32 = edge[height - y - 1].into();
        let mut p6: i32 = edge[height - y - 2].into();

        let mut x = 0;
        while x < width {
            let p1: i32 = top_row[x].into();
            let p2: i32 = top_row[x + 1].into();
            let p3: i32 = top_row[x + 2].into();
            let p4: i32 = top_row[x + 3].into();

            let mut flt_pos = 0usize;
            let mut sub_out = [[P::ZERO; 4]; 2];
            for out_r in &mut sub_out {
                for out_px in out_r.iter_mut() {
                    let acc = i32::from(filter[flt_pos]) * p0
                        + i32::from(filter[flt_pos + o1]) * p1
                        + i32::from(filter[flt_pos + 16]) * p2
                        + i32::from(filter[flt_pos + o3]) * p3
                        + i32::from(filter[flt_pos + 32]) * p4
                        + i32::from(filter[flt_pos + o5]) * p5
                        + i32::from(filter[flt_pos + 48]) * p6;
                    *out_px = P::from_int(iclip((acc + 8) >> 4, 0, bitdepth_max));
                    flt_pos += FLT_INCR;
                }
            }

            {
                let row0 = &mut dst.row_mut(y)[x..x + 4];
                for (d, &s) in row0.iter_mut().zip(&sub_out[0]) {
                    d.write(s);
                }
            }
            {
                let row1 = &mut dst.row_mut(y + 1)[x..x + 4];
                for (d, &s) in row1.iter_mut().zip(&sub_out[1]) {
                    d.write(s);
                }
            }
            next_top_row[x..x + 4].copy_from_slice(&sub_out[1]);

            p5 = sub_out[0][3].into();
            p6 = sub_out[1][3].into();
            p0 = p4;
            x += 4;
        }
        top_row[..width].copy_from_slice(&next_top_row[..width]);
    }
}

/// Computes chroma-from-luma (CfL) AC values into `ac` (`width * height` elements).
pub fn cfl_ac<P: Pixel>(
    ac: &mut [MaybeUninit<i16>],
    ypx: &impl SrcRows<P>,
    w_pad: i32,
    h_pad: i32,
    width: usize,
    height: usize,
    ss_hor: bool,
    ss_ver: bool,
) {
    assert!(w_pad >= 0 && (w_pad * 4) < width as i32);
    assert!(h_pad >= 0 && (h_pad * 4) < height as i32);
    let n = width * height;
    assert!(n <= 32 * 32);
    assert!(ac.len() >= n);

    let mut stack_buf = [0i16; 32 * 32];
    let buf = &mut stack_buf[..n];

    let valid_h = height - 4 * h_pad as usize;
    let valid_w = width - 4 * w_pad as usize;
    let shift = 1 + usize::from(!ss_ver) + usize::from(!ss_hor);
    let ss_hor_shift = usize::from(ss_hor);
    let ss_ver_shift = usize::from(ss_ver);

    for y in 0..valid_h {
        let row0 = ypx.row(y << ss_ver_shift);
        let row1 = if ss_ver {
            Some(ypx.row((y << ss_ver_shift) + 1))
        } else {
            None
        };
        let ac_row = &mut buf[y * width..(y + 1) * width];
        for x in 0..valid_w {
            let x0 = x << ss_hor_shift;
            let mut ac_sum: i32 = row0[x0].into();
            if ss_hor {
                let p: i32 = row0[x0 + 1].into();
                ac_sum += p;
            }
            if let Some(r1) = row1 {
                let p: i32 = r1[x0].into();
                ac_sum += p;
                if ss_hor {
                    let p: i32 = r1[x0 + 1].into();
                    ac_sum += p;
                }
            }
            ac_row[x] = (ac_sum << shift) as i16;
        }
        let last = ac_row[valid_w - 1];
        ac_row[valid_w..width].fill(last);
    }

    for y in valid_h..height {
        let (prev, curr) = buf.split_at_mut(y * width);
        curr[..width].copy_from_slice(&prev[(y - 1) * width..y * width]);
    }

    let log2sz = width.trailing_zeros() + height.trailing_zeros();
    let mut sum: i32 = (1 << log2sz) >> 1;
    for &v in buf.iter() {
        sum += i32::from(v);
    }
    sum >>= log2sz;

    for (dst_slot, &v) in ac[..n].iter_mut().zip(buf.iter()) {
        dst_slot.write((i32::from(v) - sum) as i16);
    }
}

/// Palette prediction from packed 4-bit-per-pixel indices (`idx`).
pub fn pal_pred<P: Pixel>(dst: &mut impl DstRows<P>, pal: &[P; 8], idx: &[u8], w: usize, h: usize) {
    let half_w = w / 2;
    for y in 0..h {
        let row = &mut dst.row_mut(y)[..w];
        let idx_row = &idx[y * half_w..(y + 1) * half_w];
        for (pair, &byte) in idx_row.iter().enumerate() {
            assert!(byte & 0x88 == 0);
            let x = pair * 2;
            row[x].write(pal[(byte & 7) as usize]);
            row[x + 1].write(pal[(byte >> 4) as usize]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dc_gen_handles_square_and_rectangular_blocks() {
        // 8-bit square 4x4: average of 8 values = (10*4 + 20*4 + 4) >> 3 = 15
        assert_eq!(dc_gen::<u8>(&[10; 4], &[20; 4]), 15);
        // 8-bit 8x4 (2:1): sum = 8*30 + 4*60 = 480; (480 + 6) = 486; >>2 = 121; *0x5556 >> 16 = 40
        assert_eq!(dc_gen::<u8>(&[60; 4], &[30; 8]), 40);
        // 16-bit 4x16 (1:4): sum = 16*1000 + 4*2000 = 24000; (24000 + 10) >> 2 = 6002; *0x6667 >> 17 = 1200
        assert_eq!(dc_gen::<u16>(&[1000; 16], &[2000; 4]), 1200);
    }

    #[test]
    fn filter_strength_and_upsample_thresholds() {
        assert_eq!(get_upsample(16, 39, 0), 1);
        assert_eq!(get_upsample(16, 40, 0), 0);
        assert_eq!(get_upsample(16, 39, 1), 0);
        assert_eq!(get_upsample(8, 39, 1), 1);
        assert_eq!(get_filter_strength(8, 56, 0), 1);
        assert_eq!(get_filter_strength(8, 55, 0), 0);
        assert_eq!(get_filter_strength(24, 16, 0), 2);
        assert_eq!(get_filter_strength(32, 3, 0), 1);
        assert_eq!(get_filter_strength(33, 0, 0), 3);
        assert_eq!(get_filter_strength(8, 64, 1), 2);
        assert_eq!(get_filter_strength(16, 20, 1), 1);
        assert_eq!(get_filter_strength(24, 3, 1), 0);
        assert_eq!(get_filter_strength(25, 0, 1), 3);
    }
}
