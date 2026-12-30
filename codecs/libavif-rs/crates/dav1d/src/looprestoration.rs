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

//! Safe, bit-depth-generic scalar loop restoration filters (Wiener and SGR).
//!
//! Replaces upstream's `src/looprestoration_tmpl.c` for both 8-bit (`u8`) and
//! 10/12-bit (`u16`) samples. Thin C-ABI shims in `b8/looprestoration_tmpl.rs`
//! and `b16/looprestoration_tmpl.rs` adapt raw pointers/strides and install
//! SIMD dispatch hooks.

#![forbid(unsafe_code)]

use crate::common::tables::dav1d_sgr_x_by_x;
use crate::intra_neighbors::Pixel;
use crate::types::{LrEdgeFlags, LR_HAVE_BOTTOM, LR_HAVE_RIGHT, LR_HAVE_TOP};

/// Maximum restoration unit width (`256 * 1.5 = 384`).
pub const FILTER_OUT_STRIDE: usize = 384;

/// Maximum Wiener horizontal intermediate row width (`384 + 3 + 3 = 390`).
pub const REST_UNIT_STRIDE: usize = 390;

/// SGR intermediate row length (`384 + 2 = 386`, covering indices `0..w + 2`).
const SGR_ROW_LEN: usize = FILTER_OUT_STRIDE + 2;

/// Pixel traits required by loop restoration filters and row application.
pub trait LrPixel: Pixel + Default {
    /// `true` for 8-bit (`u8`), `false` for 10/12-bit (`u16`).
    const IS_8BPC: bool;

    /// Bit depth (`8` for `u8`, `10` or `12` for `u16`).
    fn bitdepth(bitdepth_max: i32) -> i32;

    /// Clamps `v` into `0..=bitdepth_max` and narrows to `Self`.
    fn clip(v: i32, bitdepth_max: i32) -> Self;

    /// Converts a byte stride to a sample stride.
    fn px_stride(byte_stride: isize) -> isize;
}

impl LrPixel for u8 {
    const IS_8BPC: bool = true;

    #[inline]
    fn bitdepth(_bitdepth_max: i32) -> i32 {
        8
    }

    #[inline]
    fn clip(v: i32, _bitdepth_max: i32) -> Self {
        v.clamp(0, 255) as u8
    }

    #[inline]
    fn px_stride(byte_stride: isize) -> isize {
        byte_stride
    }
}

impl LrPixel for u16 {
    const IS_8BPC: bool = false;

    #[inline]
    fn bitdepth(bitdepth_max: i32) -> i32 {
        32 - (bitdepth_max as u32).leading_zeros() as i32
    }

    #[inline]
    fn clip(v: i32, bitdepth_max: i32) -> Self {
        v.clamp(0, bitdepth_max) as u16
    }

    #[inline]
    fn px_stride(byte_stride: isize) -> isize {
        assert!(byte_stride & 1 == 0, "odd stride of a 16-bit plane");
        byte_stride >> 1
    }
}

/// Identifies which source row of a restoration stripe to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SrcRow {
    /// Top deblocked border line (`0` or `1`), only read when `LR_HAVE_TOP` is set.
    LpfTop(usize),
    /// Interior row `y` (`0..h`) of the current restoration stripe.
    Plane(usize),
    /// Bottom deblocked border line (`0` or `1`), only read when `LR_HAVE_BOTTOM` is set.
    LpfBottom(usize),
}

/// A single source row with its three left-edge neighbors pre-resolved.
#[derive(Clone, Copy)]
pub struct RowInput<'a, P> {
    /// Samples at columns `[-3, -2, -1]` (clamped to `pixels[0]` when `!LR_HAVE_LEFT`).
    pub left3: [P; 3],
    /// Samples starting at column `0`, with length `w + right_margin` when
    /// `LR_HAVE_RIGHT` is set (`right_margin = 3` for Wiener/SGR-5x5/SGR-mix,
    /// `2` for SGR-3x3) and length `w` otherwise.
    pub pixels: &'a [P],
}

/// Safe row-oriented access to a restoration stripe, supporting both positive
/// and negative picture strides without overlapping `&` and `&mut` borrows.
pub trait LrSurface<P: LrPixel> {
    /// Returns the source pixels and left-edge neighbors for `row`.
    fn read_src_row(&self, row: SrcRow) -> RowInput<'_, P>;

    /// Returns the mutable destination slice of length `w` for stripe row `y`.
    fn dst_row_mut(&mut self, y: usize) -> &mut [P];
}

// ---- Wiener filter ----

fn wiener_filter_h<P: LrPixel>(
    dst: &mut [u16; REST_UNIT_STRIDE],
    input: RowInput<'_, P>,
    fh: &[i16; 8],
    w: usize,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    let bitdepth = P::bitdepth(bitdepth_max);
    let round_bits_h = 3 + i32::from(bitdepth == 12) * 2;
    let rounding_off_h = 1 << (round_bits_h - 1);
    let clip_limit = 1 << (bitdepth + 1 + 7 - round_bits_h);
    let base_sum = 1 << (bitdepth + 6);
    let have_right = edges & LR_HAVE_RIGHT != 0;
    let pixels = input.pixels;
    let left3 = input.left3;

    if w < 6 {
        for x in 0..w {
            let mut sum = base_sum;
            if P::IS_8BPC {
                sum += pixels[x].into() * 128;
            }
            for (i, &tap) in fh[..7].iter().enumerate() {
                let idx = x as isize + i as isize - 3;
                let sample = if idx < 0 {
                    left3[(3 + idx) as usize].into()
                } else if idx >= w as isize && !have_right {
                    pixels[w - 1].into()
                } else {
                    pixels[idx as usize].into()
                };
                sum += sample * i32::from(tap);
            }
            dst[x] = ((sum + rounding_off_h) >> round_bits_h).clamp(0, clip_limit - 1) as u16;
        }
        return;
    }

    for x in 0..3 {
        let mut sum = base_sum;
        if P::IS_8BPC {
            sum += pixels[x].into() * 128;
        }
        for (i, &tap) in fh[..7].iter().enumerate() {
            let idx = x as isize + i as isize - 3;
            let sample = if idx < 0 {
                left3[(3 + idx) as usize].into()
            } else {
                pixels[idx as usize].into()
            };
            sum += sample * i32::from(tap);
        }
        dst[x] = ((sum + rounding_off_h) >> round_bits_h).clamp(0, clip_limit - 1) as u16;
    }

    let end = if have_right { w } else { w - 3 };
    for x in 3..end {
        let mut sum = base_sum;
        if P::IS_8BPC {
            sum += pixels[x].into() * 128;
        }
        for (i, &tap) in fh[..7].iter().enumerate() {
            sum += pixels[x + i - 3].into() * i32::from(tap);
        }
        dst[x] = ((sum + rounding_off_h) >> round_bits_h).clamp(0, clip_limit - 1) as u16;
    }

    for x in end..w {
        let mut sum = base_sum;
        if P::IS_8BPC {
            sum += pixels[x].into() * 128;
        }
        for (i, &tap) in fh[..7].iter().enumerate() {
            let idx = x + i - 3;
            let sample = if idx >= w {
                pixels[w - 1].into()
            } else {
                pixels[idx].into()
            };
            sum += sample * i32::from(tap);
        }
        dst[x] = ((sum + rounding_off_h) >> round_bits_h).clamp(0, clip_limit - 1) as u16;
    }
}

fn wiener_filter_v<P: LrPixel>(
    dst_row: &mut [P],
    hor: &[[u16; REST_UNIT_STRIDE]; 6],
    idx: &mut [usize; 7],
    fv: &[i16; 8],
    w: usize,
    bitdepth_max: i32,
) {
    let bitdepth = P::bitdepth(bitdepth_max);
    let round_bits_v = 11 - i32::from(bitdepth == 12) * 2;
    let rounding_off_v = 1 << (round_bits_v - 1);
    let round_offset = 1 << (bitdepth + (round_bits_v - 1));

    let r0 = &hor[idx[0]];
    let r1 = &hor[idx[1]];
    let r2 = &hor[idx[2]];
    let r3 = &hor[idx[3]];
    let r4 = &hor[idx[4]];
    let r5 = &hor[idx[5]];
    let f0 = i32::from(fv[0]);
    let f1 = i32::from(fv[1]);
    let f2 = i32::from(fv[2]);
    let f3 = i32::from(fv[3]);
    let f4 = i32::from(fv[4]);
    let f5 = i32::from(fv[5]);
    let f6 = i32::from(fv[6]);

    for i in 0..w {
        let sum = -round_offset
            + i32::from(r0[i]) * f0
            + i32::from(r1[i]) * f1
            + i32::from(r2[i]) * f2
            + i32::from(r3[i]) * f3
            + i32::from(r4[i]) * f4
            + i32::from(r5[i]) * (f5 + f6);
        dst_row[i] = P::clip((sum + rounding_off_v) >> round_bits_v, bitdepth_max);
    }

    for i in 0..5 {
        idx[i] = idx[i + 1];
    }
}

#[allow(clippy::too_many_arguments)]
fn wiener_filter_hv<P: LrPixel, S: LrSurface<P>>(
    surface: &mut S,
    dst_y: usize,
    src_row: SrcRow,
    hor: &mut [[u16; REST_UNIT_STRIDE]; 6],
    idx: &mut [usize; 7],
    filter: &[[i16; 8]; 2],
    w: usize,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    let bitdepth = P::bitdepth(bitdepth_max);
    let round_bits_v = 11 - i32::from(bitdepth == 12) * 2;
    let rounding_off_v = 1 << (round_bits_v - 1);
    let round_offset = 1 << (bitdepth + (round_bits_v - 1));

    let mut tmp = [0u16; REST_UNIT_STRIDE];
    {
        let input = surface.read_src_row(src_row);
        wiener_filter_h(&mut tmp, input, &filter[0], w, edges, bitdepth_max);
    }

    let fv = &filter[1];
    let f0 = i32::from(fv[0]);
    let f1 = i32::from(fv[1]);
    let f2 = i32::from(fv[2]);
    let f3 = i32::from(fv[3]);
    let f4 = i32::from(fv[4]);
    let f5 = i32::from(fv[5]);
    let f6 = i32::from(fv[6]);

    {
        let r0 = &hor[idx[0]];
        let r1 = &hor[idx[1]];
        let r2 = &hor[idx[2]];
        let r3 = &hor[idx[3]];
        let r4 = &hor[idx[4]];
        let r5 = &hor[idx[5]];
        let dst_row = surface.dst_row_mut(dst_y);
        for i in 0..w {
            let sum = -round_offset
                + i32::from(r0[i]) * f0
                + i32::from(r1[i]) * f1
                + i32::from(r2[i]) * f2
                + i32::from(r3[i]) * f3
                + i32::from(r4[i]) * f4
                + i32::from(r5[i]) * f5
                + i32::from(tmp[i]) * f6;
            dst_row[i] = P::clip((sum + rounding_off_v) >> round_bits_v, bitdepth_max);
        }
    }

    hor[idx[6]][..w].copy_from_slice(&tmp[..w]);
    for i in 0..6 {
        idx[i] = idx[i + 1];
    }
    idx[6] = idx[0];
}

/// Applies the separable 7-tap (or 5-tap) Wiener restoration filter to a `w x h`
/// stripe on `surface`.
pub fn wiener<P: LrPixel, S: LrSurface<P>>(
    surface: &mut S,
    w: usize,
    h: usize,
    filter: &[[i16; 8]; 2],
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    assert!(w <= FILTER_OUT_STRIDE && h > 0);

    enum Tail {
        V1,
        V2,
        V3,
        Steady,
    }

    let mut hor = [[0u16; REST_UNIT_STRIDE]; 6];
    let mut idx: [usize; 7];
    let fh = &filter[0];
    let fv = &filter[1];

    let mut src_y = 0usize;
    let mut dst_y = 0usize;
    let mut rem = h;

    let mut tail = if edges & LR_HAVE_TOP != 0 {
        idx = [0, 0, 1, 2, 2, 2, 0];

        wiener_filter_h(
            &mut hor[0],
            surface.read_src_row(SrcRow::LpfTop(0)),
            fh,
            w,
            edges,
            bitdepth_max,
        );
        wiener_filter_h(
            &mut hor[1],
            surface.read_src_row(SrcRow::LpfTop(1)),
            fh,
            w,
            edges,
            bitdepth_max,
        );
        wiener_filter_h(
            &mut hor[2],
            surface.read_src_row(SrcRow::Plane(src_y)),
            fh,
            w,
            edges,
            bitdepth_max,
        );
        src_y += 1;
        rem -= 1;

        if rem == 0 {
            Tail::V1
        } else {
            idx[4] = 3;
            idx[5] = 3;
            wiener_filter_h(
                &mut hor[3],
                surface.read_src_row(SrcRow::Plane(src_y)),
                fh,
                w,
                edges,
                bitdepth_max,
            );
            src_y += 1;
            rem -= 1;
            if rem == 0 {
                Tail::V2
            } else {
                idx[5] = 4;
                wiener_filter_h(
                    &mut hor[4],
                    surface.read_src_row(SrcRow::Plane(src_y)),
                    fh,
                    w,
                    edges,
                    bitdepth_max,
                );
                src_y += 1;
                rem -= 1;
                if rem == 0 {
                    Tail::V3
                } else {
                    Tail::Steady
                }
            }
        }
    } else {
        idx = [0, 0, 0, 0, 0, 0, 0];
        wiener_filter_h(
            &mut hor[0],
            surface.read_src_row(SrcRow::Plane(src_y)),
            fh,
            w,
            edges,
            bitdepth_max,
        );
        src_y += 1;
        rem -= 1;
        if rem == 0 {
            Tail::V1
        } else {
            idx[4] = 1;
            idx[5] = 1;
            wiener_filter_h(
                &mut hor[1],
                surface.read_src_row(SrcRow::Plane(src_y)),
                fh,
                w,
                edges,
                bitdepth_max,
            );
            src_y += 1;
            rem -= 1;
            if rem == 0 {
                Tail::V2
            } else {
                idx[5] = 2;
                wiener_filter_h(
                    &mut hor[2],
                    surface.read_src_row(SrcRow::Plane(src_y)),
                    fh,
                    w,
                    edges,
                    bitdepth_max,
                );
                src_y += 1;
                rem -= 1;
                if rem == 0 {
                    Tail::V3
                } else {
                    idx[6] = 3;
                    wiener_filter_hv(
                        surface,
                        dst_y,
                        SrcRow::Plane(src_y),
                        &mut hor,
                        &mut idx,
                        filter,
                        w,
                        edges,
                        bitdepth_max,
                    );
                    src_y += 1;
                    dst_y += 1;
                    rem -= 1;
                    if rem == 0 {
                        Tail::V3
                    } else {
                        idx[6] = 4;
                        wiener_filter_hv(
                            surface,
                            dst_y,
                            SrcRow::Plane(src_y),
                            &mut hor,
                            &mut idx,
                            filter,
                            w,
                            edges,
                            bitdepth_max,
                        );
                        src_y += 1;
                        dst_y += 1;
                        rem -= 1;
                        if rem == 0 {
                            Tail::V3
                        } else {
                            Tail::Steady
                        }
                    }
                }
            }
        }
    };

    if matches!(tail, Tail::Steady) {
        idx[6] = idx[5] + 1;
        while rem > 0 {
            wiener_filter_hv(
                surface,
                dst_y,
                SrcRow::Plane(src_y),
                &mut hor,
                &mut idx,
                filter,
                w,
                edges,
                bitdepth_max,
            );
            src_y += 1;
            dst_y += 1;
            rem -= 1;
        }
        if edges & LR_HAVE_BOTTOM != 0 {
            wiener_filter_hv(
                surface,
                dst_y,
                SrcRow::LpfBottom(0),
                &mut hor,
                &mut idx,
                filter,
                w,
                edges,
                bitdepth_max,
            );
            dst_y += 1;
            wiener_filter_hv(
                surface,
                dst_y,
                SrcRow::LpfBottom(1),
                &mut hor,
                &mut idx,
                filter,
                w,
                edges,
                bitdepth_max,
            );
            dst_y += 1;
            tail = Tail::V1;
        } else {
            tail = Tail::V3;
        }
    }

    if matches!(tail, Tail::V3) {
        wiener_filter_v(
            surface.dst_row_mut(dst_y),
            &hor,
            &mut idx,
            fv,
            w,
            bitdepth_max,
        );
        dst_y += 1;
        tail = Tail::V2;
    }
    if matches!(tail, Tail::V2) {
        wiener_filter_v(
            surface.dst_row_mut(dst_y),
            &hor,
            &mut idx,
            fv,
            w,
            bitdepth_max,
        );
        dst_y += 1;
    }
    wiener_filter_v(
        surface.dst_row_mut(dst_y),
        &hor,
        &mut idx,
        fv,
        w,
        bitdepth_max,
    );
}

// ---- Self-Guided Restoration (SGR) helpers ----

#[inline(never)]
fn sgr_box3_row_h<P: LrPixel>(
    sumsq: &mut [i32; SGR_ROW_LEN],
    sum: &mut [i32; SGR_ROW_LEN],
    input: RowInput<'_, P>,
    w: usize,
    have_right: bool,
) {
    let mut a = input.left3[1].into();
    let mut b = input.left3[2].into();
    let pixels = input.pixels;
    let last = pixels[w - 1].into();
    for x in 0..(w + 2) {
        let c = if x < w || have_right {
            pixels[x].into()
        } else {
            last
        };
        sum[x] = a + b + c;
        sumsq[x] = a * a + b * b + c * c;
        a = b;
        b = c;
    }
}

#[inline(never)]
fn sgr_box5_row_h<P: LrPixel>(
    sumsq: &mut [i32; SGR_ROW_LEN],
    sum: &mut [i32; SGR_ROW_LEN],
    input: RowInput<'_, P>,
    w: usize,
    have_right: bool,
) {
    let mut a = input.left3[0].into();
    let mut b = input.left3[1].into();
    let mut c = input.left3[2].into();
    let pixels = input.pixels;
    let mut d = pixels[0].into();
    let last = pixels[w - 1].into();
    for x in 0..(w + 2) {
        let e = if x + 1 < w || have_right {
            pixels[x + 1].into()
        } else {
            last
        };
        sum[x] = a + b + c + d + e;
        sumsq[x] = a * a + b * b + c * c + d * d + e * e;
        a = b;
        b = c;
        c = d;
        d = e;
    }
}

#[inline(never)]
fn sgr_calc_row_ab<P: LrPixel>(
    aa: &mut [i32; SGR_ROW_LEN],
    bb: &mut [i32; SGR_ROW_LEN],
    w: usize,
    s: i32,
    bitdepth_max: i32,
    n: i32,
    sgr_one_by_x: i32,
) {
    let bitdepth_min_8 = P::bitdepth(bitdepth_max) - 8;
    let shift_a = 2 * bitdepth_min_8;
    let round_a = (1i32 << shift_a) >> 1;
    let round_b = (1i32 << bitdepth_min_8) >> 1;

    for i in 0..(w + 2) {
        let a = (aa[i] + round_a) >> shift_a;
        let b = (bb[i] + round_b) >> bitdepth_min_8;
        let p = (a * n - b * b).max(0) as u32;
        let z = p.wrapping_mul(s as u32).wrapping_add(1 << 19) >> 20;
        let x = u32::from(dav1d_sgr_x_by_x.0[z.min(255) as usize]);

        // Invert A and B (matches upstream's `sgr_calc_row_ab`).
        aa[i] = (x
            .wrapping_mul(bb[i] as u32)
            .wrapping_mul(sgr_one_by_x as u32)
            .wrapping_add(1 << 11)
            >> 12) as i32;
        bb[i] = x as i32;
    }
}

#[allow(clippy::too_many_arguments)]
fn sgr_box3_vert<P: LrPixel>(
    sumsq_buf: &[[i32; SGR_ROW_LEN]; 3],
    sum_buf: &[[i32; SGR_ROW_LEN]; 3],
    s3_idx: &mut [usize; 3],
    sumsq_out: &mut [i32; SGR_ROW_LEN],
    sum_out: &mut [i32; SGR_ROW_LEN],
    w: usize,
    s: i32,
    bitdepth_max: i32,
) {
    let sq0 = &sumsq_buf[s3_idx[0]];
    let sq1 = &sumsq_buf[s3_idx[1]];
    let sq2 = &sumsq_buf[s3_idx[2]];
    let s0 = &sum_buf[s3_idx[0]];
    let s1 = &sum_buf[s3_idx[1]];
    let s2 = &sum_buf[s3_idx[2]];
    for x in 0..(w + 2) {
        sumsq_out[x] = sq0[x] + sq1[x] + sq2[x];
        sum_out[x] = s0[x] + s1[x] + s2[x];
    }
    sgr_calc_row_ab::<P>(sumsq_out, sum_out, w, s, bitdepth_max, 9, 455);
    s3_idx.rotate_left(1);
}

#[allow(clippy::too_many_arguments)]
fn sgr_box5_vert<P: LrPixel>(
    sumsq_buf: &[[i32; SGR_ROW_LEN]; 5],
    sum_buf: &[[i32; SGR_ROW_LEN]; 5],
    s5_idx: &mut [usize; 5],
    sumsq_out: &mut [i32; SGR_ROW_LEN],
    sum_out: &mut [i32; SGR_ROW_LEN],
    w: usize,
    s: i32,
    bitdepth_max: i32,
) {
    let sq0 = &sumsq_buf[s5_idx[0]];
    let sq1 = &sumsq_buf[s5_idx[1]];
    let sq2 = &sumsq_buf[s5_idx[2]];
    let sq3 = &sumsq_buf[s5_idx[3]];
    let sq4 = &sumsq_buf[s5_idx[4]];
    let s0 = &sum_buf[s5_idx[0]];
    let s1 = &sum_buf[s5_idx[1]];
    let s2 = &sum_buf[s5_idx[2]];
    let s3 = &sum_buf[s5_idx[3]];
    let s4 = &sum_buf[s5_idx[4]];
    for x in 0..(w + 2) {
        sumsq_out[x] = sq0[x] + sq1[x] + sq2[x] + sq3[x] + sq4[x];
        sum_out[x] = s0[x] + s1[x] + s2[x] + s3[x] + s4[x];
    }
    sgr_calc_row_ab::<P>(sumsq_out, sum_out, w, s, bitdepth_max, 25, 164);
    s5_idx.rotate_left(2);
}

#[allow(clippy::too_many_arguments)]
fn sgr_box3_hv<P: LrPixel>(
    sumsq_buf: &mut [[i32; SGR_ROW_LEN]; 3],
    sum_buf: &mut [[i32; SGR_ROW_LEN]; 3],
    s3_idx: &mut [usize; 3],
    aa: &mut [i32; SGR_ROW_LEN],
    bb: &mut [i32; SGR_ROW_LEN],
    input: RowInput<'_, P>,
    w: usize,
    s: i32,
    have_right: bool,
    bitdepth_max: i32,
) {
    let slot = s3_idx[2];
    sgr_box3_row_h(
        &mut sumsq_buf[slot],
        &mut sum_buf[slot],
        input,
        w,
        have_right,
    );
    sgr_box3_vert::<P>(sumsq_buf, sum_buf, s3_idx, aa, bb, w, s, bitdepth_max);
}

#[inline(never)]
fn sgr_finish_filter_row1<P: LrPixel>(
    tmp: &mut [i32; FILTER_OUT_STRIDE],
    src: &[P],
    a_buf: &[[i32; SGR_ROW_LEN]],
    b_buf: &[[i32; SGR_ROW_LEN]],
    idx: [usize; 3],
    w: usize,
) {
    let a0 = &a_buf[idx[0]];
    let a1 = &a_buf[idx[1]];
    let a2 = &a_buf[idx[2]];
    let b0 = &b_buf[idx[0]];
    let b1 = &b_buf[idx[1]];
    let b2 = &b_buf[idx[2]];

    for i in 0..w {
        let c = i + 1;
        let a = (b1[c] + b1[c - 1] + b1[c + 1] + b0[c] + b2[c]) * 4
            + (b0[c - 1] + b2[c - 1] + b0[c + 1] + b2[c + 1]) * 3;
        let b = (a1[c] + a1[c - 1] + a1[c + 1] + a0[c] + a2[c]) * 4
            + (a0[c - 1] + a2[c - 1] + a0[c + 1] + a2[c + 1]) * 3;
        tmp[i] = (b - a * src[i].into() + (1 << 8)) >> 9;
    }
}

#[inline(never)]
fn sgr_finish_filter2_row0<P: LrPixel>(
    tmp: &mut [i32; FILTER_OUT_STRIDE],
    src: &[P],
    a_buf: &[[i32; SGR_ROW_LEN]; 2],
    b_buf: &[[i32; SGR_ROW_LEN]; 2],
    idx: [usize; 2],
    w: usize,
) {
    let a0 = &a_buf[idx[0]];
    let a1 = &a_buf[idx[1]];
    let b0 = &b_buf[idx[0]];
    let b1 = &b_buf[idx[1]];

    for i in 0..w {
        let c = i + 1;
        let a = (b0[c] + b1[c]) * 6 + (b0[c - 1] + b1[c - 1] + b0[c + 1] + b1[c + 1]) * 5;
        let b = (a0[c] + a1[c]) * 6 + (a0[c - 1] + a1[c - 1] + a0[c + 1] + a1[c + 1]) * 5;
        tmp[i] = (b - a * src[i].into() + (1 << 8)) >> 9;
    }
}

#[inline(never)]
fn sgr_finish_filter2_row1<P: LrPixel>(
    tmp: &mut [i32; FILTER_OUT_STRIDE],
    src: &[P],
    a1: &[i32; SGR_ROW_LEN],
    b1: &[i32; SGR_ROW_LEN],
    w: usize,
) {
    for i in 0..w {
        let c = i + 1;
        let a = b1[c] * 6 + (b1[c - 1] + b1[c + 1]) * 5;
        let b = a1[c] * 6 + (a1[c - 1] + a1[c + 1]) * 5;
        tmp[i] = (b - a * src[i].into() + (1 << 7)) >> 8;
    }
}

#[inline(never)]
fn sgr_weighted_row1<P: LrPixel>(
    dst: &mut [P],
    t1: &[i32; FILTER_OUT_STRIDE],
    w: usize,
    w1: i32,
    bitdepth_max: i32,
) {
    for i in 0..w {
        let v = w1 * t1[i];
        dst[i] = P::clip(dst[i].into() + ((v + (1 << 10)) >> 11), bitdepth_max);
    }
}

#[inline(never)]
fn sgr_weighted_row2<P: LrPixel>(
    dst: &mut [P],
    t1: &[i32; FILTER_OUT_STRIDE],
    t2: &[i32; FILTER_OUT_STRIDE],
    w: usize,
    w0: i32,
    w1: i32,
    bitdepth_max: i32,
) {
    for i in 0..w {
        let v = w0 * t1[i] + w1 * t2[i];
        dst[i] = P::clip(dst[i].into() + ((v + (1 << 10)) >> 11), bitdepth_max);
    }
}

#[allow(clippy::too_many_arguments)]
fn sgr_finish1<P: LrPixel, S: LrSurface<P>>(
    surface: &mut S,
    dst_y: &mut usize,
    a_buf: &[[i32; SGR_ROW_LEN]; 3],
    b_buf: &[[i32; SGR_ROW_LEN]; 3],
    ab_idx: &mut [usize; 3],
    w: usize,
    w1: i32,
    bitdepth_max: i32,
) {
    let mut tmp = [0i32; FILTER_OUT_STRIDE];
    let row = surface.dst_row_mut(*dst_y);
    sgr_finish_filter_row1(&mut tmp, row, a_buf, b_buf, *ab_idx, w);
    sgr_weighted_row1(row, &tmp, w, w1, bitdepth_max);
    *dst_y += 1;
    ab_idx.rotate_left(1);
}

#[allow(clippy::too_many_arguments)]
fn sgr_finish2<P: LrPixel, S: LrSurface<P>>(
    surface: &mut S,
    dst_y: &mut usize,
    a_buf: &[[i32; SGR_ROW_LEN]; 2],
    b_buf: &[[i32; SGR_ROW_LEN]; 2],
    ab_idx: &mut [usize; 2],
    w: usize,
    rows: usize,
    w1: i32,
    bitdepth_max: i32,
) {
    let mut tmp = [0i32; FILTER_OUT_STRIDE];
    {
        let row0 = surface.dst_row_mut(*dst_y);
        sgr_finish_filter2_row0(&mut tmp, row0, a_buf, b_buf, *ab_idx, w);
        sgr_weighted_row1(row0, &tmp, w, w1, bitdepth_max);
    }
    *dst_y += 1;
    if rows > 1 {
        let row1 = surface.dst_row_mut(*dst_y);
        sgr_finish_filter2_row1(&mut tmp, row1, &a_buf[ab_idx[1]], &b_buf[ab_idx[1]], w);
        sgr_weighted_row1(row1, &tmp, w, w1, bitdepth_max);
        *dst_y += 1;
    }
    ab_idx.rotate_left(1);
}

#[allow(clippy::too_many_arguments)]
fn sgr_finish_mix<P: LrPixel, S: LrSurface<P>>(
    surface: &mut S,
    dst_y: &mut usize,
    a5_buf: &[[i32; SGR_ROW_LEN]; 2],
    b5_buf: &[[i32; SGR_ROW_LEN]; 2],
    ab5_idx: &mut [usize; 2],
    a3_buf: &[[i32; SGR_ROW_LEN]; 4],
    b3_buf: &[[i32; SGR_ROW_LEN]; 4],
    ab3_idx: &mut [usize; 4],
    w: usize,
    rows: usize,
    w0: i32,
    w1: i32,
    bitdepth_max: i32,
) {
    let mut tmp5 = [0i32; FILTER_OUT_STRIDE];
    let mut tmp3 = [0i32; FILTER_OUT_STRIDE];
    {
        let row0 = surface.dst_row_mut(*dst_y);
        sgr_finish_filter2_row0(&mut tmp5, row0, a5_buf, b5_buf, *ab5_idx, w);
        let idx3_0 = [ab3_idx[0], ab3_idx[1], ab3_idx[2]];
        sgr_finish_filter_row1(&mut tmp3, row0, a3_buf, b3_buf, idx3_0, w);
        sgr_weighted_row2(row0, &tmp5, &tmp3, w, w0, w1, bitdepth_max);
    }
    *dst_y += 1;
    if rows > 1 {
        let row1 = surface.dst_row_mut(*dst_y);
        sgr_finish_filter2_row1(&mut tmp5, row1, &a5_buf[ab5_idx[1]], &b5_buf[ab5_idx[1]], w);
        let idx3_1 = [ab3_idx[1], ab3_idx[2], ab3_idx[3]];
        sgr_finish_filter_row1(&mut tmp3, row1, a3_buf, b3_buf, idx3_1, w);
        sgr_weighted_row2(row1, &tmp5, &tmp3, w, w0, w1, bitdepth_max);
        *dst_y += 1;
    }
    ab5_idx.rotate_left(1);
    ab3_idx.rotate_left(1);
}

// ---- SGR public entry points ----

/// Applies the 3x3 Self-Guided Restoration filter (`r1 = 1`) to a `w x h` stripe.
#[allow(clippy::too_many_arguments)]
pub fn sgr_3x3<P: LrPixel, S: LrSurface<P>>(
    surface: &mut S,
    w: usize,
    h: usize,
    s1: i32,
    w1: i32,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    assert!(w <= FILTER_OUT_STRIDE && h > 0);

    enum Tail {
        Vert1,
        Vert2,
        Steady,
    }

    let have_right = edges & LR_HAVE_RIGHT != 0;
    let mut sumsq_buf = [[0i32; SGR_ROW_LEN]; 3];
    let mut sum_buf = [[0i32; SGR_ROW_LEN]; 3];
    let mut a_buf = [[0i32; SGR_ROW_LEN]; 3];
    let mut b_buf = [[0i32; SGR_ROW_LEN]; 3];
    let mut ab_idx = [0usize, 1, 2];

    let mut src_y = 0usize;
    let mut dst_y = 0usize;
    let mut rem = h;

    let mut s3_idx: [usize; 3];
    let mut tail = if edges & LR_HAVE_TOP != 0 {
        s3_idx = [0, 1, 2];
        sgr_box3_row_h(
            &mut sumsq_buf[0],
            &mut sum_buf[0],
            surface.read_src_row(SrcRow::LpfTop(0)),
            w,
            have_right,
        );
        sgr_box3_row_h(
            &mut sumsq_buf[1],
            &mut sum_buf[1],
            surface.read_src_row(SrcRow::LpfTop(1)),
            w,
            have_right,
        );
        sgr_box3_hv(
            &mut sumsq_buf,
            &mut sum_buf,
            &mut s3_idx,
            &mut a_buf[ab_idx[2]],
            &mut b_buf[ab_idx[2]],
            surface.read_src_row(SrcRow::Plane(src_y)),
            w,
            s1,
            have_right,
            bitdepth_max,
        );
        src_y += 1;
        ab_idx.rotate_left(1);
        rem -= 1;

        if rem == 0 {
            Tail::Vert1
        } else {
            sgr_box3_hv(
                &mut sumsq_buf,
                &mut sum_buf,
                &mut s3_idx,
                &mut a_buf[ab_idx[2]],
                &mut b_buf[ab_idx[2]],
                surface.read_src_row(SrcRow::Plane(src_y)),
                w,
                s1,
                have_right,
                bitdepth_max,
            );
            src_y += 1;
            ab_idx.rotate_left(1);
            rem -= 1;
            if rem == 0 {
                Tail::Vert2
            } else {
                Tail::Steady
            }
        }
    } else {
        s3_idx = [0, 0, 0];
        sgr_box3_row_h(
            &mut sumsq_buf[0],
            &mut sum_buf[0],
            surface.read_src_row(SrcRow::Plane(src_y)),
            w,
            have_right,
        );
        src_y += 1;
        sgr_box3_vert::<P>(
            &sumsq_buf,
            &sum_buf,
            &mut s3_idx,
            &mut a_buf[ab_idx[2]],
            &mut b_buf[ab_idx[2]],
            w,
            s1,
            bitdepth_max,
        );
        ab_idx.rotate_left(1);
        rem -= 1;

        if rem == 0 {
            Tail::Vert1
        } else {
            s3_idx[2] = 1;
            sgr_box3_hv(
                &mut sumsq_buf,
                &mut sum_buf,
                &mut s3_idx,
                &mut a_buf[ab_idx[2]],
                &mut b_buf[ab_idx[2]],
                surface.read_src_row(SrcRow::Plane(src_y)),
                w,
                s1,
                have_right,
                bitdepth_max,
            );
            src_y += 1;
            ab_idx.rotate_left(1);
            rem -= 1;
            if rem == 0 {
                Tail::Vert2
            } else {
                s3_idx[2] = 2;
                Tail::Steady
            }
        }
    };

    if matches!(tail, Tail::Steady) {
        while rem > 0 {
            sgr_box3_hv(
                &mut sumsq_buf,
                &mut sum_buf,
                &mut s3_idx,
                &mut a_buf[ab_idx[2]],
                &mut b_buf[ab_idx[2]],
                surface.read_src_row(SrcRow::Plane(src_y)),
                w,
                s1,
                have_right,
                bitdepth_max,
            );
            src_y += 1;
            sgr_finish1(
                surface,
                &mut dst_y,
                &a_buf,
                &b_buf,
                &mut ab_idx,
                w,
                w1,
                bitdepth_max,
            );
            rem -= 1;
        }

        if edges & LR_HAVE_BOTTOM != 0 {
            sgr_box3_hv(
                &mut sumsq_buf,
                &mut sum_buf,
                &mut s3_idx,
                &mut a_buf[ab_idx[2]],
                &mut b_buf[ab_idx[2]],
                surface.read_src_row(SrcRow::LpfBottom(0)),
                w,
                s1,
                have_right,
                bitdepth_max,
            );
            sgr_finish1(
                surface,
                &mut dst_y,
                &a_buf,
                &b_buf,
                &mut ab_idx,
                w,
                w1,
                bitdepth_max,
            );

            sgr_box3_hv(
                &mut sumsq_buf,
                &mut sum_buf,
                &mut s3_idx,
                &mut a_buf[ab_idx[2]],
                &mut b_buf[ab_idx[2]],
                surface.read_src_row(SrcRow::LpfBottom(1)),
                w,
                s1,
                have_right,
                bitdepth_max,
            );
            sgr_finish1(
                surface,
                &mut dst_y,
                &a_buf,
                &b_buf,
                &mut ab_idx,
                w,
                w1,
                bitdepth_max,
            );
            return;
        }
        tail = Tail::Vert2;
    }

    match tail {
        Tail::Vert1 => {
            s3_idx[2] = s3_idx[1];
            sgr_box3_vert::<P>(
                &sumsq_buf,
                &sum_buf,
                &mut s3_idx,
                &mut a_buf[ab_idx[2]],
                &mut b_buf[ab_idx[2]],
                w,
                s1,
                bitdepth_max,
            );
            ab_idx.rotate_left(1);
        }
        Tail::Vert2 => {
            s3_idx[2] = s3_idx[1];
            sgr_box3_vert::<P>(
                &sumsq_buf,
                &sum_buf,
                &mut s3_idx,
                &mut a_buf[ab_idx[2]],
                &mut b_buf[ab_idx[2]],
                w,
                s1,
                bitdepth_max,
            );
            sgr_finish1(
                surface,
                &mut dst_y,
                &a_buf,
                &b_buf,
                &mut ab_idx,
                w,
                w1,
                bitdepth_max,
            );
        }
        Tail::Steady => unreachable!(),
    }

    // output_1
    s3_idx[2] = s3_idx[1];
    sgr_box3_vert::<P>(
        &sumsq_buf,
        &sum_buf,
        &mut s3_idx,
        &mut a_buf[ab_idx[2]],
        &mut b_buf[ab_idx[2]],
        w,
        s1,
        bitdepth_max,
    );
    sgr_finish1(
        surface,
        &mut dst_y,
        &a_buf,
        &b_buf,
        &mut ab_idx,
        w,
        w1,
        bitdepth_max,
    );
}

/// Applies the 5x5 Self-Guided Restoration filter (`r0 = 2`) to a `w x h` stripe.
#[allow(clippy::too_many_arguments)]
pub fn sgr_5x5<P: LrPixel, S: LrSurface<P>>(
    surface: &mut S,
    w: usize,
    h: usize,
    s0: i32,
    w0: i32,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    assert!(w <= FILTER_OUT_STRIDE && h > 0);

    enum Tail {
        Vert1,
        Vert2,
        Odd,
        Steady,
        Output1,
        Output2,
    }

    let have_right = edges & LR_HAVE_RIGHT != 0;
    let mut sumsq_buf = [[0i32; SGR_ROW_LEN]; 5];
    let mut sum_buf = [[0i32; SGR_ROW_LEN]; 5];
    let mut a_buf = [[0i32; SGR_ROW_LEN]; 2];
    let mut b_buf = [[0i32; SGR_ROW_LEN]; 2];
    let mut ab_idx = [0usize, 1];

    let mut src_y = 0usize;
    let mut dst_y = 0usize;
    let mut rem = h;

    let mut s5_idx: [usize; 5];
    let mut tail = if edges & LR_HAVE_TOP != 0 {
        s5_idx = [0, 0, 1, 2, 3];
        sgr_box5_row_h(
            &mut sumsq_buf[0],
            &mut sum_buf[0],
            surface.read_src_row(SrcRow::LpfTop(0)),
            w,
            have_right,
        );
        sgr_box5_row_h(
            &mut sumsq_buf[1],
            &mut sum_buf[1],
            surface.read_src_row(SrcRow::LpfTop(1)),
            w,
            have_right,
        );
        sgr_box5_row_h(
            &mut sumsq_buf[2],
            &mut sum_buf[2],
            surface.read_src_row(SrcRow::Plane(src_y)),
            w,
            have_right,
        );
        src_y += 1;
        rem -= 1;

        if rem == 0 {
            Tail::Vert1
        } else {
            sgr_box5_row_h(
                &mut sumsq_buf[3],
                &mut sum_buf[3],
                surface.read_src_row(SrcRow::Plane(src_y)),
                w,
                have_right,
            );
            src_y += 1;
            sgr_box5_vert::<P>(
                &sumsq_buf,
                &sum_buf,
                &mut s5_idx,
                &mut a_buf[ab_idx[1]],
                &mut b_buf[ab_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            ab_idx.rotate_left(1);
            rem -= 1;

            if rem == 0 {
                Tail::Vert2
            } else {
                s5_idx[3] = 4;
                Tail::Steady
            }
        }
    } else {
        s5_idx = [0, 0, 0, 0, 0];
        sgr_box5_row_h(
            &mut sumsq_buf[0],
            &mut sum_buf[0],
            surface.read_src_row(SrcRow::Plane(src_y)),
            w,
            have_right,
        );
        src_y += 1;
        rem -= 1;

        if rem == 0 {
            Tail::Vert1
        } else {
            s5_idx[4] = 1;
            sgr_box5_row_h(
                &mut sumsq_buf[1],
                &mut sum_buf[1],
                surface.read_src_row(SrcRow::Plane(src_y)),
                w,
                have_right,
            );
            src_y += 1;
            sgr_box5_vert::<P>(
                &sumsq_buf,
                &sum_buf,
                &mut s5_idx,
                &mut a_buf[ab_idx[1]],
                &mut b_buf[ab_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            ab_idx.rotate_left(1);
            rem -= 1;

            if rem == 0 {
                Tail::Vert2
            } else {
                s5_idx[3] = 2;
                s5_idx[4] = 3;
                sgr_box5_row_h(
                    &mut sumsq_buf[2],
                    &mut sum_buf[2],
                    surface.read_src_row(SrcRow::Plane(src_y)),
                    w,
                    have_right,
                );
                src_y += 1;
                rem -= 1;

                if rem == 0 {
                    Tail::Odd
                } else {
                    sgr_box5_row_h(
                        &mut sumsq_buf[3],
                        &mut sum_buf[3],
                        surface.read_src_row(SrcRow::Plane(src_y)),
                        w,
                        have_right,
                    );
                    src_y += 1;
                    sgr_box5_vert::<P>(
                        &sumsq_buf,
                        &sum_buf,
                        &mut s5_idx,
                        &mut a_buf[ab_idx[1]],
                        &mut b_buf[ab_idx[1]],
                        w,
                        s0,
                        bitdepth_max,
                    );
                    sgr_finish2(
                        surface,
                        &mut dst_y,
                        &a_buf,
                        &b_buf,
                        &mut ab_idx,
                        w,
                        2,
                        w0,
                        bitdepth_max,
                    );
                    rem -= 1;

                    if rem == 0 {
                        Tail::Vert2
                    } else {
                        s5_idx[3] = 4;
                        Tail::Steady
                    }
                }
            }
        }
    };

    if matches!(tail, Tail::Steady) {
        let mut broke_odd = false;
        while rem > 0 {
            let slot3 = s5_idx[3];
            sgr_box5_row_h(
                &mut sumsq_buf[slot3],
                &mut sum_buf[slot3],
                surface.read_src_row(SrcRow::Plane(src_y)),
                w,
                have_right,
            );
            src_y += 1;
            rem -= 1;
            if rem == 0 {
                broke_odd = true;
                break;
            }

            let slot4 = s5_idx[4];
            sgr_box5_row_h(
                &mut sumsq_buf[slot4],
                &mut sum_buf[slot4],
                surface.read_src_row(SrcRow::Plane(src_y)),
                w,
                have_right,
            );
            src_y += 1;
            sgr_box5_vert::<P>(
                &sumsq_buf,
                &sum_buf,
                &mut s5_idx,
                &mut a_buf[ab_idx[1]],
                &mut b_buf[ab_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            sgr_finish2(
                surface,
                &mut dst_y,
                &a_buf,
                &b_buf,
                &mut ab_idx,
                w,
                2,
                w0,
                bitdepth_max,
            );
            rem -= 1;
        }

        if broke_odd {
            tail = Tail::Odd;
        } else if edges & LR_HAVE_BOTTOM != 0 {
            let slot3 = s5_idx[3];
            sgr_box5_row_h(
                &mut sumsq_buf[slot3],
                &mut sum_buf[slot3],
                surface.read_src_row(SrcRow::LpfBottom(0)),
                w,
                have_right,
            );
            let slot4 = s5_idx[4];
            sgr_box5_row_h(
                &mut sumsq_buf[slot4],
                &mut sum_buf[slot4],
                surface.read_src_row(SrcRow::LpfBottom(1)),
                w,
                have_right,
            );
            tail = Tail::Output2;
        } else {
            tail = Tail::Vert2;
        }
    }

    match tail {
        Tail::Vert1 => {
            s5_idx[4] = s5_idx[3];
            sgr_box5_vert::<P>(
                &sumsq_buf,
                &sum_buf,
                &mut s5_idx,
                &mut a_buf[ab_idx[1]],
                &mut b_buf[ab_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            ab_idx.rotate_left(1);
            tail = Tail::Output1;
        }
        Tail::Odd => {
            s5_idx[4] = s5_idx[3];
            sgr_box5_vert::<P>(
                &sumsq_buf,
                &sum_buf,
                &mut s5_idx,
                &mut a_buf[ab_idx[1]],
                &mut b_buf[ab_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            sgr_finish2(
                surface,
                &mut dst_y,
                &a_buf,
                &b_buf,
                &mut ab_idx,
                w,
                2,
                w0,
                bitdepth_max,
            );
            tail = Tail::Output1;
        }
        Tail::Vert2 => {
            s5_idx[3] = s5_idx[2];
            s5_idx[4] = s5_idx[2];
            tail = Tail::Output2;
        }
        Tail::Output1 | Tail::Output2 => {}
        Tail::Steady => unreachable!(),
    }

    match tail {
        Tail::Output1 => {
            s5_idx[3] = s5_idx[2];
            s5_idx[4] = s5_idx[2];
            sgr_box5_vert::<P>(
                &sumsq_buf,
                &sum_buf,
                &mut s5_idx,
                &mut a_buf[ab_idx[1]],
                &mut b_buf[ab_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            sgr_finish2(
                surface,
                &mut dst_y,
                &a_buf,
                &b_buf,
                &mut ab_idx,
                w,
                1,
                w0,
                bitdepth_max,
            );
        }
        Tail::Output2 => {
            sgr_box5_vert::<P>(
                &sumsq_buf,
                &sum_buf,
                &mut s5_idx,
                &mut a_buf[ab_idx[1]],
                &mut b_buf[ab_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            sgr_finish2(
                surface,
                &mut dst_y,
                &a_buf,
                &b_buf,
                &mut ab_idx,
                w,
                2,
                w0,
                bitdepth_max,
            );
        }
        _ => unreachable!(),
    }
}

/// Applies the combined 5x5 + 3x3 Self-Guided Restoration filter to a `w x h` stripe.
#[allow(clippy::too_many_arguments)]
pub fn sgr_mix<P: LrPixel, S: LrSurface<P>>(
    surface: &mut S,
    w: usize,
    h: usize,
    s0: i32,
    s1: i32,
    w0: i32,
    w1: i32,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    assert!(w <= FILTER_OUT_STRIDE && h > 0);

    enum Tail {
        Vert1,
        Vert2,
        Odd,
        Steady,
        Output1,
        Output2,
    }

    let have_right = edges & LR_HAVE_RIGHT != 0;

    let mut sumsq5_buf = [[0i32; SGR_ROW_LEN]; 5];
    let mut sum5_buf = [[0i32; SGR_ROW_LEN]; 5];
    let mut sumsq3_buf = [[0i32; SGR_ROW_LEN]; 3];
    let mut sum3_buf = [[0i32; SGR_ROW_LEN]; 3];

    let mut a5_buf = [[0i32; SGR_ROW_LEN]; 2];
    let mut b5_buf = [[0i32; SGR_ROW_LEN]; 2];
    let mut ab5_idx = [0usize, 1];

    let mut a3_buf = [[0i32; SGR_ROW_LEN]; 4];
    let mut b3_buf = [[0i32; SGR_ROW_LEN]; 4];
    let mut ab3_idx = [0usize, 1, 2, 3];

    let mut src_y = 0usize;
    let mut dst_y = 0usize;
    let mut rem = h;

    let mut s5_idx: [usize; 5];
    let mut s3_idx: [usize; 3];

    let mut tail = if edges & LR_HAVE_TOP != 0 {
        s5_idx = [0, 0, 1, 2, 3];
        s3_idx = [0, 1, 2];

        {
            let inp = surface.read_src_row(SrcRow::LpfTop(0));
            sgr_box3_row_h(&mut sumsq3_buf[0], &mut sum3_buf[0], inp, w, have_right);
            sgr_box5_row_h(&mut sumsq5_buf[0], &mut sum5_buf[0], inp, w, have_right);
        }
        {
            let inp = surface.read_src_row(SrcRow::LpfTop(1));
            sgr_box3_row_h(&mut sumsq3_buf[1], &mut sum3_buf[1], inp, w, have_right);
            sgr_box5_row_h(&mut sumsq5_buf[1], &mut sum5_buf[1], inp, w, have_right);
        }
        {
            let inp = surface.read_src_row(SrcRow::Plane(src_y));
            sgr_box3_row_h(&mut sumsq3_buf[2], &mut sum3_buf[2], inp, w, have_right);
            sgr_box5_row_h(&mut sumsq5_buf[2], &mut sum5_buf[2], inp, w, have_right);
        }
        src_y += 1;

        sgr_box3_vert::<P>(
            &sumsq3_buf,
            &sum3_buf,
            &mut s3_idx,
            &mut a3_buf[ab3_idx[3]],
            &mut b3_buf[ab3_idx[3]],
            w,
            s1,
            bitdepth_max,
        );
        ab3_idx.rotate_left(1);
        rem -= 1;

        if rem == 0 {
            Tail::Vert1
        } else {
            {
                let inp = surface.read_src_row(SrcRow::Plane(src_y));
                let slot3 = s3_idx[2];
                sgr_box3_row_h(
                    &mut sumsq3_buf[slot3],
                    &mut sum3_buf[slot3],
                    inp,
                    w,
                    have_right,
                );
                sgr_box5_row_h(&mut sumsq5_buf[3], &mut sum5_buf[3], inp, w, have_right);
            }
            src_y += 1;

            sgr_box5_vert::<P>(
                &sumsq5_buf,
                &sum5_buf,
                &mut s5_idx,
                &mut a5_buf[ab5_idx[1]],
                &mut b5_buf[ab5_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            ab5_idx.rotate_left(1);
            sgr_box3_vert::<P>(
                &sumsq3_buf,
                &sum3_buf,
                &mut s3_idx,
                &mut a3_buf[ab3_idx[3]],
                &mut b3_buf[ab3_idx[3]],
                w,
                s1,
                bitdepth_max,
            );
            ab3_idx.rotate_left(1);
            rem -= 1;

            if rem == 0 {
                Tail::Vert2
            } else {
                s5_idx[3] = 4;
                Tail::Steady
            }
        }
    } else {
        s5_idx = [0, 0, 0, 0, 0];
        s3_idx = [0, 0, 0];

        {
            let inp = surface.read_src_row(SrcRow::Plane(src_y));
            sgr_box3_row_h(&mut sumsq3_buf[0], &mut sum3_buf[0], inp, w, have_right);
            sgr_box5_row_h(&mut sumsq5_buf[0], &mut sum5_buf[0], inp, w, have_right);
        }
        src_y += 1;

        sgr_box3_vert::<P>(
            &sumsq3_buf,
            &sum3_buf,
            &mut s3_idx,
            &mut a3_buf[ab3_idx[3]],
            &mut b3_buf[ab3_idx[3]],
            w,
            s1,
            bitdepth_max,
        );
        ab3_idx.rotate_left(1);
        rem -= 1;

        if rem == 0 {
            Tail::Vert1
        } else {
            s5_idx[4] = 1;
            s3_idx[2] = 1;
            {
                let inp = surface.read_src_row(SrcRow::Plane(src_y));
                sgr_box3_row_h(&mut sumsq3_buf[1], &mut sum3_buf[1], inp, w, have_right);
                sgr_box5_row_h(&mut sumsq5_buf[1], &mut sum5_buf[1], inp, w, have_right);
            }
            src_y += 1;

            sgr_box5_vert::<P>(
                &sumsq5_buf,
                &sum5_buf,
                &mut s5_idx,
                &mut a5_buf[ab5_idx[1]],
                &mut b5_buf[ab5_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            ab5_idx.rotate_left(1);
            sgr_box3_vert::<P>(
                &sumsq3_buf,
                &sum3_buf,
                &mut s3_idx,
                &mut a3_buf[ab3_idx[3]],
                &mut b3_buf[ab3_idx[3]],
                w,
                s1,
                bitdepth_max,
            );
            ab3_idx.rotate_left(1);
            rem -= 1;

            if rem == 0 {
                Tail::Vert2
            } else {
                s5_idx[3] = 2;
                s5_idx[4] = 3;
                s3_idx[2] = 2;
                {
                    let inp = surface.read_src_row(SrcRow::Plane(src_y));
                    sgr_box3_row_h(&mut sumsq3_buf[2], &mut sum3_buf[2], inp, w, have_right);
                    sgr_box5_row_h(&mut sumsq5_buf[2], &mut sum5_buf[2], inp, w, have_right);
                }
                src_y += 1;

                sgr_box3_vert::<P>(
                    &sumsq3_buf,
                    &sum3_buf,
                    &mut s3_idx,
                    &mut a3_buf[ab3_idx[3]],
                    &mut b3_buf[ab3_idx[3]],
                    w,
                    s1,
                    bitdepth_max,
                );
                ab3_idx.rotate_left(1);
                rem -= 1;

                if rem == 0 {
                    Tail::Odd
                } else {
                    {
                        let inp = surface.read_src_row(SrcRow::Plane(src_y));
                        let slot3 = s3_idx[2];
                        sgr_box3_row_h(
                            &mut sumsq3_buf[slot3],
                            &mut sum3_buf[slot3],
                            inp,
                            w,
                            have_right,
                        );
                        sgr_box5_row_h(&mut sumsq5_buf[3], &mut sum5_buf[3], inp, w, have_right);
                    }
                    src_y += 1;

                    sgr_box5_vert::<P>(
                        &sumsq5_buf,
                        &sum5_buf,
                        &mut s5_idx,
                        &mut a5_buf[ab5_idx[1]],
                        &mut b5_buf[ab5_idx[1]],
                        w,
                        s0,
                        bitdepth_max,
                    );
                    sgr_box3_vert::<P>(
                        &sumsq3_buf,
                        &sum3_buf,
                        &mut s3_idx,
                        &mut a3_buf[ab3_idx[3]],
                        &mut b3_buf[ab3_idx[3]],
                        w,
                        s1,
                        bitdepth_max,
                    );
                    sgr_finish_mix(
                        surface,
                        &mut dst_y,
                        &a5_buf,
                        &b5_buf,
                        &mut ab5_idx,
                        &a3_buf,
                        &b3_buf,
                        &mut ab3_idx,
                        w,
                        2,
                        w0,
                        w1,
                        bitdepth_max,
                    );
                    rem -= 1;

                    if rem == 0 {
                        Tail::Vert2
                    } else {
                        s5_idx[3] = 4;
                        Tail::Steady
                    }
                }
            }
        }
    };

    if matches!(tail, Tail::Steady) {
        let mut broke_odd = false;
        while rem > 0 {
            {
                let inp = surface.read_src_row(SrcRow::Plane(src_y));
                let slot3 = s3_idx[2];
                let slot5 = s5_idx[3];
                sgr_box3_row_h(
                    &mut sumsq3_buf[slot3],
                    &mut sum3_buf[slot3],
                    inp,
                    w,
                    have_right,
                );
                sgr_box5_row_h(
                    &mut sumsq5_buf[slot5],
                    &mut sum5_buf[slot5],
                    inp,
                    w,
                    have_right,
                );
            }
            src_y += 1;

            sgr_box3_vert::<P>(
                &sumsq3_buf,
                &sum3_buf,
                &mut s3_idx,
                &mut a3_buf[ab3_idx[3]],
                &mut b3_buf[ab3_idx[3]],
                w,
                s1,
                bitdepth_max,
            );
            ab3_idx.rotate_left(1);
            rem -= 1;
            if rem == 0 {
                broke_odd = true;
                break;
            }

            {
                let inp = surface.read_src_row(SrcRow::Plane(src_y));
                let slot3 = s3_idx[2];
                let slot5 = s5_idx[4];
                sgr_box3_row_h(
                    &mut sumsq3_buf[slot3],
                    &mut sum3_buf[slot3],
                    inp,
                    w,
                    have_right,
                );
                sgr_box5_row_h(
                    &mut sumsq5_buf[slot5],
                    &mut sum5_buf[slot5],
                    inp,
                    w,
                    have_right,
                );
            }
            src_y += 1;

            sgr_box5_vert::<P>(
                &sumsq5_buf,
                &sum5_buf,
                &mut s5_idx,
                &mut a5_buf[ab5_idx[1]],
                &mut b5_buf[ab5_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            sgr_box3_vert::<P>(
                &sumsq3_buf,
                &sum3_buf,
                &mut s3_idx,
                &mut a3_buf[ab3_idx[3]],
                &mut b3_buf[ab3_idx[3]],
                w,
                s1,
                bitdepth_max,
            );
            sgr_finish_mix(
                surface,
                &mut dst_y,
                &a5_buf,
                &b5_buf,
                &mut ab5_idx,
                &a3_buf,
                &b3_buf,
                &mut ab3_idx,
                w,
                2,
                w0,
                w1,
                bitdepth_max,
            );
            rem -= 1;
        }

        if broke_odd {
            tail = Tail::Odd;
        } else if edges & LR_HAVE_BOTTOM != 0 {
            {
                let inp = surface.read_src_row(SrcRow::LpfBottom(0));
                let slot3 = s3_idx[2];
                let slot5 = s5_idx[3];
                sgr_box3_row_h(
                    &mut sumsq3_buf[slot3],
                    &mut sum3_buf[slot3],
                    inp,
                    w,
                    have_right,
                );
                sgr_box5_row_h(
                    &mut sumsq5_buf[slot5],
                    &mut sum5_buf[slot5],
                    inp,
                    w,
                    have_right,
                );
            }
            sgr_box3_vert::<P>(
                &sumsq3_buf,
                &sum3_buf,
                &mut s3_idx,
                &mut a3_buf[ab3_idx[3]],
                &mut b3_buf[ab3_idx[3]],
                w,
                s1,
                bitdepth_max,
            );
            ab3_idx.rotate_left(1);

            {
                let inp = surface.read_src_row(SrcRow::LpfBottom(1));
                let slot3 = s3_idx[2];
                let slot5 = s5_idx[4];
                sgr_box3_row_h(
                    &mut sumsq3_buf[slot3],
                    &mut sum3_buf[slot3],
                    inp,
                    w,
                    have_right,
                );
                sgr_box5_row_h(
                    &mut sumsq5_buf[slot5],
                    &mut sum5_buf[slot5],
                    inp,
                    w,
                    have_right,
                );
            }
            tail = Tail::Output2;
        } else {
            tail = Tail::Vert2;
        }
    }

    match tail {
        Tail::Vert1 => {
            s5_idx[4] = s5_idx[3];
            s3_idx[2] = s3_idx[1];
            sgr_box5_vert::<P>(
                &sumsq5_buf,
                &sum5_buf,
                &mut s5_idx,
                &mut a5_buf[ab5_idx[1]],
                &mut b5_buf[ab5_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            ab5_idx.rotate_left(1);
            sgr_box3_vert::<P>(
                &sumsq3_buf,
                &sum3_buf,
                &mut s3_idx,
                &mut a3_buf[ab3_idx[3]],
                &mut b3_buf[ab3_idx[3]],
                w,
                s1,
                bitdepth_max,
            );
            ab3_idx.rotate_left(1);
            tail = Tail::Output1;
        }
        Tail::Odd => {
            s5_idx[4] = s5_idx[3];
            s3_idx[2] = s3_idx[1];
            sgr_box5_vert::<P>(
                &sumsq5_buf,
                &sum5_buf,
                &mut s5_idx,
                &mut a5_buf[ab5_idx[1]],
                &mut b5_buf[ab5_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            sgr_box3_vert::<P>(
                &sumsq3_buf,
                &sum3_buf,
                &mut s3_idx,
                &mut a3_buf[ab3_idx[3]],
                &mut b3_buf[ab3_idx[3]],
                w,
                s1,
                bitdepth_max,
            );
            sgr_finish_mix(
                surface,
                &mut dst_y,
                &a5_buf,
                &b5_buf,
                &mut ab5_idx,
                &a3_buf,
                &b3_buf,
                &mut ab3_idx,
                w,
                2,
                w0,
                w1,
                bitdepth_max,
            );
            tail = Tail::Output1;
        }
        Tail::Vert2 => {
            s5_idx[3] = s5_idx[2];
            s5_idx[4] = s5_idx[2];
            s3_idx[2] = s3_idx[1];
            sgr_box3_vert::<P>(
                &sumsq3_buf,
                &sum3_buf,
                &mut s3_idx,
                &mut a3_buf[ab3_idx[3]],
                &mut b3_buf[ab3_idx[3]],
                w,
                s1,
                bitdepth_max,
            );
            ab3_idx.rotate_left(1);
            s3_idx[2] = s3_idx[1];
            tail = Tail::Output2;
        }
        Tail::Output1 | Tail::Output2 => {}
        Tail::Steady => unreachable!(),
    }

    match tail {
        Tail::Output1 => {
            s5_idx[3] = s5_idx[2];
            s5_idx[4] = s5_idx[2];
            s3_idx[2] = s3_idx[1];
            sgr_box5_vert::<P>(
                &sumsq5_buf,
                &sum5_buf,
                &mut s5_idx,
                &mut a5_buf[ab5_idx[1]],
                &mut b5_buf[ab5_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            sgr_box3_vert::<P>(
                &sumsq3_buf,
                &sum3_buf,
                &mut s3_idx,
                &mut a3_buf[ab3_idx[3]],
                &mut b3_buf[ab3_idx[3]],
                w,
                s1,
                bitdepth_max,
            );
            ab3_idx.rotate_left(1);
            sgr_finish_mix(
                surface,
                &mut dst_y,
                &a5_buf,
                &b5_buf,
                &mut ab5_idx,
                &a3_buf,
                &b3_buf,
                &mut ab3_idx,
                w,
                1,
                w0,
                w1,
                bitdepth_max,
            );
        }
        Tail::Output2 => {
            sgr_box5_vert::<P>(
                &sumsq5_buf,
                &sum5_buf,
                &mut s5_idx,
                &mut a5_buf[ab5_idx[1]],
                &mut b5_buf[ab5_idx[1]],
                w,
                s0,
                bitdepth_max,
            );
            sgr_box3_vert::<P>(
                &sumsq3_buf,
                &sum3_buf,
                &mut s3_idx,
                &mut a3_buf[ab3_idx[3]],
                &mut b3_buf[ab3_idx[3]],
                w,
                s1,
                bitdepth_max,
            );
            sgr_finish_mix(
                surface,
                &mut dst_y,
                &a5_buf,
                &b5_buf,
                &mut ab5_idx,
                &a3_buf,
                &b3_buf,
                &mut ab3_idx,
                w,
                2,
                w0,
                w1,
                bitdepth_max,
            );
        }
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tables::dav1d_sgr_params;
    use crate::types::LR_HAVE_LEFT;

    struct VecSurface<P> {
        plane: Vec<P>,
        plane_base: isize,
        px_stride: isize,
        left: Vec<[P; 4]>,
        lpf: Vec<P>,
        lpf_base: isize,
        w: usize,
        edges: LrEdgeFlags,
        right_margin: usize,
    }

    impl<P: LrPixel> LrSurface<P> for VecSurface<P> {
        fn read_src_row(&self, row: SrcRow) -> RowInput<'_, P> {
            let have_left = self.edges & LR_HAVE_LEFT != 0;
            let have_right = self.edges & LR_HAVE_RIGHT != 0;
            let len = self.w + if have_right { self.right_margin } else { 0 };
            match row {
                SrcRow::LpfTop(r) => {
                    let base = self.lpf_base + r as isize * self.px_stride;
                    let pixels = &self.lpf[base as usize..base as usize + len];
                    let left3 = if have_left {
                        [
                            self.lpf[(base - 3) as usize],
                            self.lpf[(base - 2) as usize],
                            self.lpf[(base - 1) as usize],
                        ]
                    } else {
                        [pixels[0]; 3]
                    };
                    RowInput { left3, pixels }
                }
                SrcRow::Plane(y) => {
                    let base = self.plane_base + y as isize * self.px_stride;
                    let pixels = &self.plane[base as usize..base as usize + len];
                    let left3 = if have_left {
                        let l = self.left[y];
                        [l[1], l[2], l[3]]
                    } else {
                        [pixels[0]; 3]
                    };
                    RowInput { left3, pixels }
                }
                SrcRow::LpfBottom(r) => {
                    let base = self.lpf_base + (6 + r as isize) * self.px_stride;
                    let pixels = &self.lpf[base as usize..base as usize + len];
                    let left3 = if have_left {
                        [
                            self.lpf[(base - 3) as usize],
                            self.lpf[(base - 2) as usize],
                            self.lpf[(base - 1) as usize],
                        ]
                    } else {
                        [pixels[0]; 3]
                    };
                    RowInput { left3, pixels }
                }
            }
        }

        fn dst_row_mut(&mut self, y: usize) -> &mut [P] {
            let base = (self.plane_base + y as isize * self.px_stride) as usize;
            &mut self.plane[base..base + self.w]
        }
    }

    fn make_pos_and_neg_surfaces<P: LrPixel>(
        w: usize,
        h: usize,
        edges: LrEdgeFlags,
        bitdepth_max: i32,
        right_margin: usize,
        seed_init: u32,
    ) -> (VecSurface<P>, VecSurface<P>) {
        let stride = w + 16;
        let plane_rows = h + 4;
        let lpf_rows = 10;
        let mut seed = seed_init;
        let mut next = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            P::from_int(((seed >> 16) as i32) & bitdepth_max)
        };

        let mut pos_plane = vec![P::default(); stride * plane_rows];
        let mut pos_lpf = vec![P::default(); stride * lpf_rows];
        let mut left = vec![[P::default(); 4]; h];
        for p in pos_plane.iter_mut().chain(pos_lpf.iter_mut()) {
            *p = next();
        }
        for l in &mut left {
            for px in l.iter_mut() {
                *px = next();
            }
        }

        let mut neg_plane = vec![P::default(); stride * plane_rows];
        for y in 0..plane_rows {
            neg_plane[(plane_rows - 1 - y) * stride..(plane_rows - y) * stride]
                .copy_from_slice(&pos_plane[y * stride..(y + 1) * stride]);
        }
        let mut neg_lpf = vec![P::default(); stride * lpf_rows];
        for y in 0..lpf_rows {
            neg_lpf[(lpf_rows - 1 - y) * stride..(lpf_rows - y) * stride]
                .copy_from_slice(&pos_lpf[y * stride..(y + 1) * stride]);
        }

        let pos = VecSurface {
            plane: pos_plane,
            plane_base: (stride + 4) as isize,
            px_stride: stride as isize,
            left: left.clone(),
            lpf: pos_lpf,
            lpf_base: (stride + 4) as isize,
            w,
            edges,
            right_margin,
        };
        let neg = VecSurface {
            plane: neg_plane,
            plane_base: ((plane_rows - 2) * stride + 4) as isize,
            px_stride: -(stride as isize),
            left,
            lpf: neg_lpf,
            lpf_base: ((lpf_rows - 2) * stride + 4) as isize,
            w,
            edges,
            right_margin,
        };
        (pos, neg)
    }

    fn assert_surfaces_equal<P: LrPixel>(
        pos: &VecSurface<P>,
        neg: &VecSurface<P>,
        w: usize,
        h: usize,
        ctx: &str,
    ) {
        for y in 0..h {
            let p_off = (pos.plane_base + y as isize * pos.px_stride) as usize;
            let n_off = (neg.plane_base + y as isize * neg.px_stride) as usize;
            for x in 0..w {
                assert_eq!(
                    pos.plane[p_off + x].into(),
                    neg.plane[n_off + x].into(),
                    "mismatch at ({x}, {y}) for {ctx}"
                );
            }
        }
    }

    fn build_wiener_filter<P: LrPixel>(h_taps: [i16; 3], v_taps: [i16; 3]) -> [[i16; 8]; 2] {
        let mut f = [[0i16; 8]; 2];
        f[0][0] = h_taps[0];
        f[0][6] = h_taps[0];
        f[0][1] = h_taps[1];
        f[0][5] = h_taps[1];
        f[0][2] = h_taps[2];
        f[0][4] = h_taps[2];
        f[0][3] = -(h_taps[0] + h_taps[1] + h_taps[2]) * 2 + if P::IS_8BPC { 0 } else { 128 };
        f[1][0] = v_taps[0];
        f[1][6] = v_taps[0];
        f[1][1] = v_taps[1];
        f[1][5] = v_taps[1];
        f[1][2] = v_taps[2];
        f[1][4] = v_taps[2];
        f[1][3] = 128 - (v_taps[0] + v_taps[1] + v_taps[2]) * 2;
        f
    }

    #[test]
    fn wiener_positive_and_negative_strides_match_all_heights_widths_and_edges() {
        fn check_bpc<P: LrPixel>(bitdepth_max: i32) {
            let filter = build_wiener_filter::<P>([3, -7, 15], [2, -5, 19]);
            for &w in &[1usize, 3, 5, 6, 17] {
                for &h in &[1usize, 2, 3, 4, 5, 6, 9] {
                    for edges in 0u32..16 {
                        let (mut pos, mut neg) = make_pos_and_neg_surfaces::<P>(
                            w,
                            h,
                            edges,
                            bitdepth_max,
                            3,
                            0xABCD_1234,
                        );
                        wiener(&mut pos, w, h, &filter, edges, bitdepth_max);
                        wiener(&mut neg, w, h, &filter, edges, bitdepth_max);
                        assert_surfaces_equal(
                            &pos,
                            &neg,
                            w,
                            h,
                            &format!("wiener max={bitdepth_max} {w}x{h} edges={edges:#x}"),
                        );
                    }
                }
            }
        }

        check_bpc::<u8>(255);
        check_bpc::<u16>(1023);
        check_bpc::<u16>(4095);
    }

    #[test]
    fn wiener_identity_filter_preserves_image_and_clamps_extremes() {
        fn check_identity<P: LrPixel + PartialEq + core::fmt::Debug>(bitdepth_max: i32) {
            let identity = build_wiener_filter::<P>([0, 0, 0], [0, 0, 0]);
            let (mut surf, _neg) =
                make_pos_and_neg_surfaces::<P>(19, 7, 0xf, bitdepth_max, 3, 0x5555_1234);
            let before = surf.plane.clone();
            wiener(&mut surf, 19, 7, &identity, 0xf, bitdepth_max);
            assert_eq!(surf.plane, before);
        }

        check_identity::<u8>(255);
        check_identity::<u16>(1023);
        check_identity::<u16>(4095);
    }

    #[test]
    fn sgr_modes_positive_and_negative_strides_match_all_heights_widths_and_edges() {
        fn check_bpc<P: LrPixel>(bitdepth_max: i32) {
            let [s0_5, _] = dav1d_sgr_params.0[14];
            let [_, s1_3] = dav1d_sgr_params.0[10];
            let [s0_m, s1_m] = dav1d_sgr_params.0[0];

            for &w in &[1usize, 4, 15] {
                for &h in &[1usize, 2, 3, 4, 5, 6, 9] {
                    for edges in 0u32..16 {
                        // 3x3
                        let (mut pos, mut neg) = make_pos_and_neg_surfaces::<P>(
                            w,
                            h,
                            edges,
                            bitdepth_max,
                            2,
                            0x1111_2222,
                        );
                        sgr_3x3(&mut pos, w, h, i32::from(s1_3), 32, edges, bitdepth_max);
                        sgr_3x3(&mut neg, w, h, i32::from(s1_3), 32, edges, bitdepth_max);
                        assert_surfaces_equal(
                            &pos,
                            &neg,
                            w,
                            h,
                            &format!("sgr_3x3 max={bitdepth_max} {w}x{h} edges={edges:#x}"),
                        );

                        // 5x5
                        let (mut pos, mut neg) = make_pos_and_neg_surfaces::<P>(
                            w,
                            h,
                            edges,
                            bitdepth_max,
                            3,
                            0x3333_4444,
                        );
                        sgr_5x5(&mut pos, w, h, i32::from(s0_5), -24, edges, bitdepth_max);
                        sgr_5x5(&mut neg, w, h, i32::from(s0_5), -24, edges, bitdepth_max);
                        assert_surfaces_equal(
                            &pos,
                            &neg,
                            w,
                            h,
                            &format!("sgr_5x5 max={bitdepth_max} {w}x{h} edges={edges:#x}"),
                        );

                        // mix
                        let (mut pos, mut neg) = make_pos_and_neg_surfaces::<P>(
                            w,
                            h,
                            edges,
                            bitdepth_max,
                            3,
                            0x5555_6666,
                        );
                        sgr_mix(
                            &mut pos,
                            w,
                            h,
                            i32::from(s0_m),
                            i32::from(s1_m),
                            -30,
                            96,
                            edges,
                            bitdepth_max,
                        );
                        sgr_mix(
                            &mut neg,
                            w,
                            h,
                            i32::from(s0_m),
                            i32::from(s1_m),
                            -30,
                            96,
                            edges,
                            bitdepth_max,
                        );
                        assert_surfaces_equal(
                            &pos,
                            &neg,
                            w,
                            h,
                            &format!("sgr_mix max={bitdepth_max} {w}x{h} edges={edges:#x}"),
                        );
                    }
                }
            }
        }

        check_bpc::<u8>(255);
        check_bpc::<u16>(1023);
        check_bpc::<u16>(4095);
    }

    #[test]
    fn sgr_preserves_constant_extremes_at_12bit_without_overflow() {
        let [s0, s1] = dav1d_sgr_params.0[0];
        for &val in &[0u16, 4095u16] {
            let mut surf = VecSurface {
                plane: vec![val; 32 * 12],
                plane_base: 32 + 4,
                px_stride: 32,
                left: vec![[val; 4]; 8],
                lpf: vec![val; 32 * 10],
                lpf_base: 32 + 4,
                w: 16,
                edges: 0xf,
                right_margin: 3,
            };
            sgr_mix(
                &mut surf,
                16,
                8,
                i32::from(s0),
                i32::from(s1),
                32,
                96,
                0xf,
                4095,
            );
            assert!(surf.plane.iter().all(|&p| p == val));
        }
    }
}
