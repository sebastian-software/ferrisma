/*
 * Copyright © 2018, Niklas Haas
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

//! Safe, bit-depth-generic scalar film grain synthesis and application.
//!
//! One implementation for both 8-bit (`u8`/`i8`) and 10/12-bit (`u16`/`i16`)
//! content, replacing upstream's duplicated `src/filmgrain_tmpl.c`. The C-ABI
//! DSP entry points are the thin wrappers in `b8/filmgrain_tmpl.rs` and
//! `b16/filmgrain_tmpl.rs`.

#![forbid(unsafe_code)]

use core::mem::MaybeUninit;

use crate::common::tables::dav1d_gaussian_sequence;
use crate::intra_neighbors::Pixel;
use crate::types::{
    Dav1dFilmGrainData, FG_BLOCK_SIZE as FG_BLOCK_SIZE_I32, GRAIN_HEIGHT as GRAIN_HEIGHT_I32,
    GRAIN_WIDTH as GRAIN_WIDTH_I32,
};

pub(crate) const GRAIN_WIDTH: usize = GRAIN_WIDTH_I32 as usize;
pub(crate) const GRAIN_HEIGHT: usize = GRAIN_HEIGHT_I32 as usize;
pub(crate) const SUB_GRAIN_WIDTH: usize = 44;
pub(crate) const SUB_GRAIN_HEIGHT: usize = 38;
pub(crate) const FG_BLOCK_SIZE: usize = FG_BLOCK_SIZE_I32 as usize;
const AR_PAD: usize = 3;

/// Film grain LUT entry type: `i8` for 8-bit content, `i16` for 10/12-bit.
pub(crate) trait GrainEntry: Copy {
    #[cfg(test)]
    const ZERO: Self;
    fn to_i32(self) -> i32;
    fn from_i32(value: i32) -> Self;
}

impl GrainEntry for i8 {
    #[cfg(test)]
    const ZERO: Self = 0;

    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn from_i32(value: i32) -> Self {
        value as i8
    }
}

impl GrainEntry for i16 {
    #[cfg(test)]
    const ZERO: Self = 0;

    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn from_i32(value: i32) -> Self {
        value as i16
    }
}

/// Associates a picture sample type with its film grain LUT entry type.
pub(crate) trait FilmGrainPixel: Pixel {
    type Entry: GrainEntry;
    const IS_8BIT: bool;
    fn to_i32(self) -> i32;
    fn to_usize(self) -> usize;
}

impl FilmGrainPixel for u8 {
    type Entry = i8;
    const IS_8BIT: bool = true;

    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn to_usize(self) -> usize {
        usize::from(self)
    }
}

impl FilmGrainPixel for u16 {
    type Entry = i16;
    const IS_8BIT: bool = false;

    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn to_usize(self) -> usize {
        usize::from(self)
    }
}

/// Output sample slot for film grain application: [`MaybeUninit<P>`] at the
/// FFI/picture boundary so uninitialized output rows are never borrowed as
/// `&mut [P]`, and `P` directly in safe unit tests.
pub(crate) trait PixelSlot<P: Copy>: Copy {
    fn from_pixel(p: P) -> Self;
}

impl<P: Copy> PixelSlot<P> for MaybeUninit<P> {
    #[inline(always)]
    fn from_pixel(p: P) -> Self {
        MaybeUninit::new(p)
    }
}

#[cfg(test)]
impl<P: Copy> PixelSlot<P> for P {
    #[inline(always)]
    fn from_pixel(p: P) -> Self {
        p
    }
}

#[inline(always)]
fn bitdepth_min_8(bitdepth_max: i32) -> i32 {
    debug_assert!(bitdepth_max > 0);
    32 - (bitdepth_max as u32).leading_zeros() as i32 - 8
}

#[inline(always)]
fn iclip(v: i32, min: i32, max: i32) -> i32 {
    debug_assert!(min <= max);
    v.max(min).min(max)
}

#[inline(always)]
fn get_random_number(bits: u32, state: &mut u32) -> i32 {
    let r = *state as i32;
    let bit = ((r ^ (r >> 1) ^ (r >> 3) ^ (r >> 12)) & 1) as u32;
    *state = ((r >> 1) as u32) | (bit << 15);
    ((*state >> (16 - bits)) & ((1u32 << bits) - 1)) as i32
}

#[inline(always)]
fn round2(x: i32, shift: u32) -> i32 {
    debug_assert!(shift < 31);
    (x + ((1i32 << shift) >> 1)) >> shift
}

#[inline(always)]
fn init_row_seeds(base_seed: u32, row_num: i32, rows: usize) -> [u32; 2] {
    let mut seed = [0u32; 2];
    for (i, s) in seed[..rows].iter_mut().enumerate() {
        let r = row_num.wrapping_sub(i as i32);
        let mut val = base_seed;
        val ^= ((r.wrapping_mul(37).wrapping_add(178) & 0xff) << 8) as u32;
        val ^= (r.wrapping_mul(173).wrapping_add(105) & 0xff) as u32;
        *s = val;
    }
    seed
}

/// Synthesizes the `82 x 73` luma film grain template into `buf`.
pub(crate) fn generate_grain_y<E: GrainEntry>(
    buf: &mut [[E; GRAIN_WIDTH]; GRAIN_HEIGHT],
    data: &Dav1dFilmGrainData,
    bitdepth_max: i32,
) {
    let bd_min_8 = bitdepth_min_8(bitdepth_max);
    let mut seed = data.seed;
    let shift = (4 - bd_min_8 + data.grain_scale_shift) as u32;
    let grain_ctr = 128 << bd_min_8;
    let grain_min = -grain_ctr;
    let grain_max = grain_ctr - 1;

    for row in buf.iter_mut() {
        for slot in row.iter_mut() {
            let value = get_random_number(11, &mut seed) as usize;
            *slot = E::from_i32(round2(i32::from(dav1d_gaussian_sequence[value]), shift));
        }
    }

    let ar_lag = data.ar_coeff_lag;
    let ar_shift = data.ar_coeff_shift as u32;
    for y in AR_PAD..GRAIN_HEIGHT {
        for x in AR_PAD..GRAIN_WIDTH - AR_PAD {
            let mut coeff_idx = 0usize;
            let mut sum = 0i32;
            for dy in -ar_lag..=0 {
                let row = &buf[(y as isize + dy as isize) as usize];
                for dx in -ar_lag..=ar_lag {
                    if dx == 0 && dy == 0 {
                        break;
                    }
                    sum += i32::from(data.ar_coeffs_y[coeff_idx])
                        * row[(x as isize + dx as isize) as usize].to_i32();
                    coeff_idx += 1;
                }
            }
            let grain = buf[y][x].to_i32() + round2(sum, ar_shift);
            buf[y][x] = E::from_i32(iclip(grain, grain_min, grain_max));
        }
    }
}

/// Synthesizes a chroma film grain template (`44x38`, `44x73`, or `82x73`
/// depending on `(subx, suby)`) into the leading `chroma_h x chroma_w` prefix
/// of `buf`.
///
/// `buf_y` is only read when `data.num_y_points != 0`.
pub(crate) fn generate_grain_uv<E: GrainEntry>(
    buf: &mut [[E; GRAIN_WIDTH]],
    buf_y: Option<&[[E; GRAIN_WIDTH]; GRAIN_HEIGHT]>,
    data: &Dav1dFilmGrainData,
    uv: usize,
    subx: bool,
    suby: bool,
    bitdepth_max: i32,
) {
    let bd_min_8 = bitdepth_min_8(bitdepth_max);
    let mut seed = data.seed ^ if uv != 0 { 0x49d8 } else { 0xb524 };
    let shift = (4 - bd_min_8 + data.grain_scale_shift) as u32;
    let grain_ctr = 128 << bd_min_8;
    let grain_min = -grain_ctr;
    let grain_max = grain_ctr - 1;

    let chroma_w = if subx { SUB_GRAIN_WIDTH } else { GRAIN_WIDTH };
    let chroma_h = if suby { SUB_GRAIN_HEIGHT } else { GRAIN_HEIGHT };
    let sx = usize::from(subx);
    let sy = usize::from(suby);

    for row in &mut buf[..chroma_h] {
        for slot in &mut row[..chroma_w] {
            let value = get_random_number(11, &mut seed) as usize;
            *slot = E::from_i32(round2(i32::from(dav1d_gaussian_sequence[value]), shift));
        }
    }

    let ar_lag = data.ar_coeff_lag;
    let ar_shift = data.ar_coeff_shift as u32;
    let coeffs = &data.ar_coeffs_uv[uv];
    let has_y = data.num_y_points != 0;

    for y in AR_PAD..chroma_h {
        for x in AR_PAD..chroma_w - AR_PAD {
            let mut coeff_idx = 0usize;
            let mut sum = 0i32;
            for dy in -ar_lag..=0 {
                let row = &buf[(y as isize + dy as isize) as usize];
                for dx in -ar_lag..=ar_lag {
                    if dx == 0 && dy == 0 {
                        if !has_y {
                            break;
                        }
                        let buf_y = buf_y.expect("luma grain LUT required when num_y_points != 0");
                        let mut luma = 0i32;
                        let luma_x = ((x - AR_PAD) << sx) + AR_PAD;
                        let luma_y = ((y - AR_PAD) << sy) + AR_PAD;
                        for i in 0..=sy {
                            for j in 0..=sx {
                                luma += buf_y[luma_y + i][luma_x + j].to_i32();
                            }
                        }
                        luma = round2(luma, (sx + sy) as u32);
                        sum += luma * i32::from(coeffs[coeff_idx]);
                        break;
                    }
                    sum += i32::from(coeffs[coeff_idx])
                        * row[(x as isize + dx as isize) as usize].to_i32();
                    coeff_idx += 1;
                }
            }
            let grain = buf[y][x].to_i32() + round2(sum, ar_shift);
            buf[y][x] = E::from_i32(iclip(grain, grain_min, grain_max));
        }
    }
}

#[inline(always)]
fn lut_offset<const SX: usize, const SY: usize>(
    randval: i32,
    bx_off: usize,
    by_off: usize,
) -> (usize, usize) {
    let rv = randval as usize;
    let offx = 3 + (2 >> SX) * (3 + (rv >> 4)) + (FG_BLOCK_SIZE >> SX) * bx_off;
    let offy = 3 + (2 >> SY) * (3 + (rv & 0xf)) + (FG_BLOCK_SIZE >> SY) * by_off;
    (offx, offy)
}

/// Applies synthesized luma film grain to a horizontal strip of `bh <= 32` rows
/// and `pw` columns.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fgy_32x32xn<P: FilmGrainPixel, D: PixelSlot<P>>(
    dst_rows: &mut [&mut [D]],
    src_rows: &[&[P]],
    data: &Dav1dFilmGrainData,
    pw: usize,
    scaling: &[u8],
    grain_lut: &[&[P::Entry]],
    row_num: i32,
    bitdepth_max: i32,
) {
    let bh = dst_rows.len();
    assert_eq!(src_rows.len(), bh);
    assert!(bh <= FG_BLOCK_SIZE);
    if bh == 0 || pw == 0 {
        return;
    }
    assert!(bitdepth_max >= 255 && scaling.len() > bitdepth_max as usize);

    let overlap = data.overlap_flag != 0;
    let rows = 1 + usize::from(overlap && row_num > 0);
    let bd_min_8 = bitdepth_min_8(bitdepth_max);
    let grain_ctr = 128 << bd_min_8;
    let grain_min = -grain_ctr;
    let grain_max = grain_ctr - 1;

    let (min_value, max_value) = if data.clip_to_restricted_range != 0 {
        (16 << bd_min_8, 235 << bd_min_8)
    } else {
        (0, bitdepth_max)
    };

    let mut seed = init_row_seeds(data.seed, row_num, rows);
    let mut offsets = [[0i32; 2]; 2];
    let scaling_shift = data.scaling_shift as u32;
    debug_assert!(scaling_shift < 31);
    let scaling_round = (1i32 << scaling_shift) >> 1;
    const W: [[i32; 2]; 2] = [[27, 17], [17, 27]];
    let scaling_8: Option<&[u8; 256]> = if P::IS_8BIT {
        Some(scaling[..256].try_into().unwrap())
    } else {
        None
    };

    #[inline(always)]
    fn scale_y<P: FilmGrainPixel>(scaling: &[u8], scaling_8: Option<&[u8; 256]>, src_px: P) -> i32 {
        if let Some(tbl) = scaling_8 {
            i32::from(tbl[src_px.to_usize() & 0xff])
        } else {
            i32::from(scaling[src_px.to_usize()])
        }
    }

    let mut bx = 0usize;
    while bx < pw {
        let bw = FG_BLOCK_SIZE.min(pw - bx);
        if overlap && bx != 0 {
            for i in 0..rows {
                offsets[1][i] = offsets[0][i];
            }
        }
        for i in 0..rows {
            offsets[0][i] = get_random_number(8, &mut seed[i]);
        }

        let ystart = if overlap && row_num != 0 {
            2.min(bh)
        } else {
            0
        };
        let xstart = if overlap && bx != 0 { 2.min(bw) } else { 0 };

        let (offx_00, offy_00) = lut_offset::<0, 0>(offsets[0][0], 0, 0);
        let (offx_10, offy_10) = if xstart != 0 {
            lut_offset::<0, 0>(offsets[1][0], 1, 0)
        } else {
            (0, 0)
        };
        let (offx_01, offy_01) = if ystart != 0 {
            lut_offset::<0, 0>(offsets[0][1], 0, 1)
        } else {
            (0, 0)
        };
        let (offx_11, offy_11) = if xstart != 0 && ystart != 0 {
            lut_offset::<0, 0>(offsets[1][1], 1, 1)
        } else {
            (0, 0)
        };

        for (y_rel, ((dst_row, src_row), grain_row)) in dst_rows[ystart..bh]
            .iter_mut()
            .zip(&src_rows[ystart..bh])
            .zip(&grain_lut[offy_00 + ystart..offy_00 + bh])
            .enumerate()
        {
            let src_blk = &src_row[bx..bx + bw];
            let dst_blk = &mut dst_row[bx..bx + bw];
            let grain_cur = &grain_row[offx_00..offx_00 + bw];

            for ((dst, &src_px), &grain_entry) in dst_blk[xstart..]
                .iter_mut()
                .zip(&src_blk[xstart..])
                .zip(&grain_cur[xstart..])
            {
                let src_val = src_px.to_i32();
                let noise = (scale_y(scaling, scaling_8, src_px) * grain_entry.to_i32()
                    + scaling_round)
                    >> scaling_shift;
                *dst = D::from_pixel(P::from_int(iclip(src_val + noise, min_value, max_value)));
            }

            if xstart != 0 {
                let grain_old = &grain_lut[offy_10 + ystart + y_rel][offx_10..offx_10 + xstart];
                for x in 0..xstart {
                    let grain = grain_cur[x].to_i32();
                    let old = grain_old[x].to_i32();
                    let grain = iclip(
                        (old * W[x][0] + grain * W[x][1] + 16) >> 5,
                        grain_min,
                        grain_max,
                    );
                    let src_px = src_blk[x];
                    let src_val = src_px.to_i32();
                    let noise = (scale_y(scaling, scaling_8, src_px) * grain + scaling_round)
                        >> scaling_shift;
                    dst_blk[x] =
                        D::from_pixel(P::from_int(iclip(src_val + noise, min_value, max_value)));
                }
            }
        }

        for y in 0..ystart {
            let src_blk = &src_rows[y][bx..bx + bw];
            let dst_blk = &mut dst_rows[y][bx..bx + bw];
            let grain_cur = &grain_lut[offy_00 + y][offx_00..offx_00 + bw];
            let grain_top = &grain_lut[offy_01 + y][offx_01..offx_01 + bw];
            let wy0 = W[y][0];
            let wy1 = W[y][1];

            for (((dst, &src_px), &g_cur), &g_top) in dst_blk[xstart..]
                .iter_mut()
                .zip(&src_blk[xstart..])
                .zip(&grain_cur[xstart..])
                .zip(&grain_top[xstart..])
            {
                let grain = iclip(
                    (g_top.to_i32() * wy0 + g_cur.to_i32() * wy1 + 16) >> 5,
                    grain_min,
                    grain_max,
                );
                let src_val = src_px.to_i32();
                let noise =
                    (scale_y(scaling, scaling_8, src_px) * grain + scaling_round) >> scaling_shift;
                *dst = D::from_pixel(P::from_int(iclip(src_val + noise, min_value, max_value)));
            }

            if xstart != 0 {
                let grain_old = &grain_lut[offy_10 + y][offx_10..offx_10 + xstart];
                let grain_old_top = &grain_lut[offy_11 + y][offx_11..offx_11 + xstart];
                for x in 0..xstart {
                    let top = iclip(
                        (grain_old_top[x].to_i32() * W[x][0]
                            + grain_top[x].to_i32() * W[x][1]
                            + 16)
                            >> 5,
                        grain_min,
                        grain_max,
                    );
                    let grain = iclip(
                        (grain_old[x].to_i32() * W[x][0] + grain_cur[x].to_i32() * W[x][1] + 16)
                            >> 5,
                        grain_min,
                        grain_max,
                    );
                    let grain = iclip((top * wy0 + grain * wy1 + 16) >> 5, grain_min, grain_max);
                    let src_px = src_blk[x];
                    let src_val = src_px.to_i32();
                    let noise = (scale_y(scaling, scaling_8, src_px) * grain + scaling_round)
                        >> scaling_shift;
                    dst_blk[x] =
                        D::from_pixel(P::from_int(iclip(src_val + noise, min_value, max_value)));
                }
            }
        }

        bx += FG_BLOCK_SIZE;
    }
}

/// Applies synthesized chroma film grain to a horizontal strip of `bh` rows and
/// `pw` columns for compile-time chroma subsampling `(SX, SY)`.
///
/// `luma_rows[y]` must provide row `y << SY` of the corresponding luma strip,
/// with at least `pw << SX` initialized samples.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fguv_32x32xn<P: FilmGrainPixel, D: PixelSlot<P>, const SX: usize, const SY: usize>(
    dst_rows: &mut [&mut [D]],
    src_rows: &[&[P]],
    luma_rows: &[&[P]],
    data: &Dav1dFilmGrainData,
    pw: usize,
    scaling: &[u8],
    grain_lut: &[&[P::Entry]],
    row_num: i32,
    uv: usize,
    is_id: bool,
    bitdepth_max: i32,
) {
    if data.chroma_scaling_from_luma != 0 {
        fguv_32x32xn_inner::<P, D, SX, SY, true>(
            dst_rows,
            src_rows,
            luma_rows,
            data,
            pw,
            scaling,
            grain_lut,
            row_num,
            uv,
            is_id,
            bitdepth_max,
        );
    } else {
        fguv_32x32xn_inner::<P, D, SX, SY, false>(
            dst_rows,
            src_rows,
            luma_rows,
            data,
            pw,
            scaling,
            grain_lut,
            row_num,
            uv,
            is_id,
            bitdepth_max,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn fguv_32x32xn_inner<
    P: FilmGrainPixel,
    D: PixelSlot<P>,
    const SX: usize,
    const SY: usize,
    const CSFL: bool,
>(
    dst_rows: &mut [&mut [D]],
    src_rows: &[&[P]],
    luma_rows: &[&[P]],
    data: &Dav1dFilmGrainData,
    pw: usize,
    scaling: &[u8],
    grain_lut: &[&[P::Entry]],
    row_num: i32,
    uv: usize,
    is_id: bool,
    bitdepth_max: i32,
) {
    let bh = dst_rows.len();
    assert_eq!(src_rows.len(), bh);
    assert_eq!(luma_rows.len(), bh);
    assert!(bh <= (FG_BLOCK_SIZE >> SY));
    if bh == 0 || pw == 0 {
        return;
    }
    assert!(bitdepth_max >= 255 && scaling.len() > bitdepth_max as usize);

    let overlap = data.overlap_flag != 0;
    let rows = 1 + usize::from(overlap && row_num > 0);
    let bd_min_8 = bitdepth_min_8(bitdepth_max);
    let grain_ctr = 128 << bd_min_8;
    let grain_min = -grain_ctr;
    let grain_max = grain_ctr - 1;

    let (min_value, max_value) = if data.clip_to_restricted_range != 0 {
        (16 << bd_min_8, (if is_id { 235 } else { 240 }) << bd_min_8)
    } else {
        (0, bitdepth_max)
    };

    let mut seed = init_row_seeds(data.seed, row_num, rows);
    let mut offsets = [[0i32; 2]; 2];
    let scaling_shift = data.scaling_shift as u32;
    debug_assert!(scaling_shift < 31);
    let scaling_round = (1i32 << scaling_shift) >> 1;
    let uv_luma_mult = if CSFL { 0 } else { data.uv_luma_mult[uv] };
    let uv_mult = if CSFL { 0 } else { data.uv_mult[uv] };
    let uv_offset = if CSFL {
        0
    } else {
        data.uv_offset[uv] * (1 << bd_min_8)
    };

    const W: [[[i32; 2]; 2]; 2] = [[[27, 17], [17, 27]], [[23, 22], [0, 0]]];
    let scaling_8: Option<&[u8; 256]> = if P::IS_8BIT {
        Some(scaling[..256].try_into().unwrap())
    } else {
        None
    };

    #[inline(always)]
    fn apply_uv_pixel<P: FilmGrainPixel, D: PixelSlot<P>, const CSFL: bool>(
        avg: i32,
        src_px: P,
        grain: i32,
        scaling: &[u8],
        scaling_8: Option<&[u8; 256]>,
        scaling_shift: u32,
        scaling_round: i32,
        uv_luma_mult: i32,
        uv_mult: i32,
        uv_offset: i32,
        bitdepth_max: i32,
        min_value: i32,
        max_value: i32,
    ) -> D {
        let src_val = src_px.to_i32();
        let val = if CSFL {
            avg
        } else {
            let combined = avg * uv_luma_mult + src_val * uv_mult;
            iclip((combined >> 6) + uv_offset, 0, bitdepth_max)
        };
        let scale = if let Some(tbl) = scaling_8 {
            i32::from(tbl[(val as usize) & 0xff])
        } else {
            i32::from(scaling[val as usize])
        };
        let noise = (scale * grain + scaling_round) >> scaling_shift;
        D::from_pixel(P::from_int(iclip(src_val + noise, min_value, max_value)))
    }

    let block_step = FG_BLOCK_SIZE >> SX;
    let mut bx = 0usize;
    while bx < pw {
        let bw = block_step.min(pw - bx);
        if overlap && bx != 0 {
            for i in 0..rows {
                offsets[1][i] = offsets[0][i];
            }
        }
        for i in 0..rows {
            offsets[0][i] = get_random_number(8, &mut seed[i]);
        }

        let ystart = if overlap && row_num != 0 {
            (2 >> SY).min(bh)
        } else {
            0
        };
        let xstart = if overlap && bx != 0 {
            (2 >> SX).min(bw)
        } else {
            0
        };

        let (offx_00, offy_00) = lut_offset::<SX, SY>(offsets[0][0], 0, 0);
        let (offx_10, offy_10) = if xstart != 0 {
            lut_offset::<SX, SY>(offsets[1][0], 1, 0)
        } else {
            (0, 0)
        };
        let (offx_01, offy_01) = if ystart != 0 {
            lut_offset::<SX, SY>(offsets[0][1], 0, 1)
        } else {
            (0, 0)
        };
        let (offx_11, offy_11) = if xstart != 0 && ystart != 0 {
            lut_offset::<SX, SY>(offsets[1][1], 1, 1)
        } else {
            (0, 0)
        };

        for (y_rel, (((dst_row, src_row), luma_row), grain_row)) in dst_rows[ystart..bh]
            .iter_mut()
            .zip(&src_rows[ystart..bh])
            .zip(&luma_rows[ystart..bh])
            .zip(&grain_lut[offy_00 + ystart..offy_00 + bh])
            .enumerate()
        {
            let src_blk = &src_row[bx..bx + bw];
            let dst_blk = &mut dst_row[bx..bx + bw];
            let grain_cur = &grain_row[offx_00..offx_00 + bw];

            if SX != 0 {
                let luma_blk = &luma_row[(bx << 1)..((bx + bw) << 1)];
                let (luma_pairs, _) = luma_blk.as_chunks::<2>();
                for (((dst, &src_px), &[l0, l1]), &grain_entry) in dst_blk[xstart..]
                    .iter_mut()
                    .zip(&src_blk[xstart..])
                    .zip(&luma_pairs[xstart..])
                    .zip(&grain_cur[xstart..])
                {
                    let avg = (l0.to_i32() + l1.to_i32() + 1) >> 1;
                    *dst = apply_uv_pixel::<P, D, CSFL>(
                        avg,
                        src_px,
                        grain_entry.to_i32(),
                        scaling,
                        scaling_8,
                        scaling_shift,
                        scaling_round,
                        uv_luma_mult,
                        uv_mult,
                        uv_offset,
                        bitdepth_max,
                        min_value,
                        max_value,
                    );
                }

                if xstart != 0 {
                    let grain_old = &grain_lut[offy_10 + ystart + y_rel][offx_10..offx_10 + xstart];
                    for x in 0..xstart {
                        let grain = iclip(
                            (grain_old[x].to_i32() * W[SX][x][0]
                                + grain_cur[x].to_i32() * W[SX][x][1]
                                + 16)
                                >> 5,
                            grain_min,
                            grain_max,
                        );
                        let [l0, l1] = luma_pairs[x];
                        let avg = (l0.to_i32() + l1.to_i32() + 1) >> 1;
                        dst_blk[x] = apply_uv_pixel::<P, D, CSFL>(
                            avg,
                            src_blk[x],
                            grain,
                            scaling,
                            scaling_8,
                            scaling_shift,
                            scaling_round,
                            uv_luma_mult,
                            uv_mult,
                            uv_offset,
                            bitdepth_max,
                            min_value,
                            max_value,
                        );
                    }
                }
            } else {
                let luma_blk = &luma_row[bx..bx + bw];
                for (((dst, &src_px), &luma_px), &grain_entry) in dst_blk[xstart..]
                    .iter_mut()
                    .zip(&src_blk[xstart..])
                    .zip(&luma_blk[xstart..])
                    .zip(&grain_cur[xstart..])
                {
                    *dst = apply_uv_pixel::<P, D, CSFL>(
                        luma_px.to_i32(),
                        src_px,
                        grain_entry.to_i32(),
                        scaling,
                        scaling_8,
                        scaling_shift,
                        scaling_round,
                        uv_luma_mult,
                        uv_mult,
                        uv_offset,
                        bitdepth_max,
                        min_value,
                        max_value,
                    );
                }

                if xstart != 0 {
                    let grain_old = &grain_lut[offy_10 + ystart + y_rel][offx_10..offx_10 + xstart];
                    for x in 0..xstart {
                        let grain = iclip(
                            (grain_old[x].to_i32() * W[SX][x][0]
                                + grain_cur[x].to_i32() * W[SX][x][1]
                                + 16)
                                >> 5,
                            grain_min,
                            grain_max,
                        );
                        dst_blk[x] = apply_uv_pixel::<P, D, CSFL>(
                            luma_blk[x].to_i32(),
                            src_blk[x],
                            grain,
                            scaling,
                            scaling_8,
                            scaling_shift,
                            scaling_round,
                            uv_luma_mult,
                            uv_mult,
                            uv_offset,
                            bitdepth_max,
                            min_value,
                            max_value,
                        );
                    }
                }
            }
        }

        for y in 0..ystart {
            let src_blk = &src_rows[y][bx..bx + bw];
            let dst_blk = &mut dst_rows[y][bx..bx + bw];
            let luma_row = luma_rows[y];
            let grain_cur = &grain_lut[offy_00 + y][offx_00..offx_00 + bw];
            let grain_top = &grain_lut[offy_01 + y][offx_01..offx_01 + bw];
            let wy0 = W[SY][y][0];
            let wy1 = W[SY][y][1];

            if SX != 0 {
                let luma_blk = &luma_row[(bx << 1)..((bx + bw) << 1)];
                let (luma_pairs, _) = luma_blk.as_chunks::<2>();
                for ((((dst, &src_px), &[l0, l1]), &g_cur), &g_top) in dst_blk[xstart..]
                    .iter_mut()
                    .zip(&src_blk[xstart..])
                    .zip(&luma_pairs[xstart..])
                    .zip(&grain_cur[xstart..])
                    .zip(&grain_top[xstart..])
                {
                    let grain = iclip(
                        (g_top.to_i32() * wy0 + g_cur.to_i32() * wy1 + 16) >> 5,
                        grain_min,
                        grain_max,
                    );
                    let avg = (l0.to_i32() + l1.to_i32() + 1) >> 1;
                    *dst = apply_uv_pixel::<P, D, CSFL>(
                        avg,
                        src_px,
                        grain,
                        scaling,
                        scaling_8,
                        scaling_shift,
                        scaling_round,
                        uv_luma_mult,
                        uv_mult,
                        uv_offset,
                        bitdepth_max,
                        min_value,
                        max_value,
                    );
                }

                if xstart != 0 {
                    let grain_old = &grain_lut[offy_10 + y][offx_10..offx_10 + xstart];
                    let grain_old_top = &grain_lut[offy_11 + y][offx_11..offx_11 + xstart];
                    for x in 0..xstart {
                        let top = iclip(
                            (grain_old_top[x].to_i32() * W[SX][x][0]
                                + grain_top[x].to_i32() * W[SX][x][1]
                                + 16)
                                >> 5,
                            grain_min,
                            grain_max,
                        );
                        let grain = iclip(
                            (grain_old[x].to_i32() * W[SX][x][0]
                                + grain_cur[x].to_i32() * W[SX][x][1]
                                + 16)
                                >> 5,
                            grain_min,
                            grain_max,
                        );
                        let grain =
                            iclip((top * wy0 + grain * wy1 + 16) >> 5, grain_min, grain_max);
                        let [l0, l1] = luma_pairs[x];
                        let avg = (l0.to_i32() + l1.to_i32() + 1) >> 1;
                        dst_blk[x] = apply_uv_pixel::<P, D, CSFL>(
                            avg,
                            src_blk[x],
                            grain,
                            scaling,
                            scaling_8,
                            scaling_shift,
                            scaling_round,
                            uv_luma_mult,
                            uv_mult,
                            uv_offset,
                            bitdepth_max,
                            min_value,
                            max_value,
                        );
                    }
                }
            } else {
                let luma_blk = &luma_row[bx..bx + bw];
                for ((((dst, &src_px), &luma_px), &g_cur), &g_top) in dst_blk[xstart..]
                    .iter_mut()
                    .zip(&src_blk[xstart..])
                    .zip(&luma_blk[xstart..])
                    .zip(&grain_cur[xstart..])
                    .zip(&grain_top[xstart..])
                {
                    let grain = iclip(
                        (g_top.to_i32() * wy0 + g_cur.to_i32() * wy1 + 16) >> 5,
                        grain_min,
                        grain_max,
                    );
                    *dst = apply_uv_pixel::<P, D, CSFL>(
                        luma_px.to_i32(),
                        src_px,
                        grain,
                        scaling,
                        scaling_8,
                        scaling_shift,
                        scaling_round,
                        uv_luma_mult,
                        uv_mult,
                        uv_offset,
                        bitdepth_max,
                        min_value,
                        max_value,
                    );
                }

                if xstart != 0 {
                    let grain_old = &grain_lut[offy_10 + y][offx_10..offx_10 + xstart];
                    let grain_old_top = &grain_lut[offy_11 + y][offx_11..offx_11 + xstart];
                    for x in 0..xstart {
                        let top = iclip(
                            (grain_old_top[x].to_i32() * W[SX][x][0]
                                + grain_top[x].to_i32() * W[SX][x][1]
                                + 16)
                                >> 5,
                            grain_min,
                            grain_max,
                        );
                        let grain = iclip(
                            (grain_old[x].to_i32() * W[SX][x][0]
                                + grain_cur[x].to_i32() * W[SX][x][1]
                                + 16)
                                >> 5,
                            grain_min,
                            grain_max,
                        );
                        let grain =
                            iclip((top * wy0 + grain * wy1 + 16) >> 5, grain_min, grain_max);
                        dst_blk[x] = apply_uv_pixel::<P, D, CSFL>(
                            luma_blk[x].to_i32(),
                            src_blk[x],
                            grain,
                            scaling,
                            scaling_8,
                            scaling_shift,
                            scaling_round,
                            uv_luma_mult,
                            uv_mult,
                            uv_offset,
                            bitdepth_max,
                            min_value,
                            max_value,
                        );
                    }
                }
            }
        }

        bx += block_step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fg_apply::generate_scaling;

    fn sample_fg_data() -> Dav1dFilmGrainData {
        let mut data = Dav1dFilmGrainData {
            seed: 0x1234,
            num_y_points: 3,
            y_points: [[0; 2]; 14],
            chroma_scaling_from_luma: 0,
            num_uv_points: [2, 2],
            uv_points: [[[0; 2]; 10]; 2],
            scaling_shift: 8,
            ar_coeff_lag: 3,
            ar_coeffs_y: [0; 24],
            ar_coeffs_uv: [[0; 28]; 2],
            ar_coeff_shift: 7,
            grain_scale_shift: 0,
            uv_mult: [64, -40],
            uv_luma_mult: [32, 48],
            uv_offset: [16, -24],
            overlap_flag: 1,
            clip_to_restricted_range: 0,
        };
        data.y_points[0] = [0, 40];
        data.y_points[1] = [128, 180];
        data.y_points[2] = [255, 220];
        data.uv_points[0][0] = [0, 60];
        data.uv_points[0][1] = [255, 200];
        data.uv_points[1][0] = [0, 80];
        data.uv_points[1][1] = [255, 160];
        for (i, c) in data.ar_coeffs_y.iter_mut().enumerate() {
            *c = (((i as i32 * 7) % 21) - 10) as i8;
        }
        for uv in 0..2 {
            for (i, c) in data.ar_coeffs_uv[uv].iter_mut().enumerate() {
                *c = ((((i as i32 + uv as i32 * 3) * 5) % 19) - 9) as i8;
            }
        }
        data
    }

    #[test]
    fn generate_grain_y_bounds_and_ar_filtering_all_bitdepths() {
        let base = sample_fg_data();

        // 8-bit
        for lag in 0..=3 {
            let mut data = base;
            data.ar_coeff_lag = lag;
            let mut lut = [[0i8; GRAIN_WIDTH]; GRAIN_HEIGHT];
            generate_grain_y(&mut lut, &data, 255);
            let mut lut_repeat = [[0i8; GRAIN_WIDTH]; GRAIN_HEIGHT];
            generate_grain_y(&mut lut_repeat, &data, 255);
            assert_eq!(lut, lut_repeat);

            for y in AR_PAD..GRAIN_HEIGHT {
                for x in AR_PAD..GRAIN_WIDTH - AR_PAD {
                    assert!((-128..=127).contains(&i32::from(lut[y][x])));
                }
            }
        }

        // 10-bit and 12-bit
        for bitdepth_max in [1023, 4095] {
            let grain_ctr = 128 << bitdepth_min_8(bitdepth_max);
            let mut data0 = base;
            data0.ar_coeff_lag = 0;
            let mut lut0 = [[0i16; GRAIN_WIDTH]; GRAIN_HEIGHT];
            generate_grain_y(&mut lut0, &data0, bitdepth_max);

            let mut data3 = base;
            data3.ar_coeff_lag = 3;
            let mut lut3 = [[0i16; GRAIN_WIDTH]; GRAIN_HEIGHT];
            generate_grain_y(&mut lut3, &data3, bitdepth_max);

            // Top border rows [0..AR_PAD] and side borders are untouched by AR filtering.
            assert_eq!(&lut0[..AR_PAD], &lut3[..AR_PAD]);
            for y in AR_PAD..GRAIN_HEIGHT {
                assert_eq!(&lut0[y][..AR_PAD], &lut3[y][..AR_PAD]);
                assert_eq!(
                    &lut0[y][GRAIN_WIDTH - AR_PAD..],
                    &lut3[y][GRAIN_WIDTH - AR_PAD..]
                );
                for x in AR_PAD..GRAIN_WIDTH - AR_PAD {
                    let v = i32::from(lut3[y][x]);
                    assert!((-grain_ctr..grain_ctr).contains(&v));
                }
            }
            assert_ne!(lut0, lut3, "AR lag 3 should modify interior samples");
        }
    }

    #[test]
    fn generate_grain_uv_all_subsamplings_and_luma_dependency() {
        let mut data = sample_fg_data();
        let mut lut_y_a = [[0i16; GRAIN_WIDTH]; GRAIN_HEIGHT];
        generate_grain_y(&mut lut_y_a, &data, 1023);
        let mut data_b = data;
        data_b.seed ^= 0x00ff;
        let mut lut_y_b = [[0i16; GRAIN_WIDTH]; GRAIN_HEIGHT];
        generate_grain_y(&mut lut_y_b, &data_b, 1023);

        for (subx, suby) in [(true, true), (true, false), (false, false)] {
            let cw = if subx { SUB_GRAIN_WIDTH } else { GRAIN_WIDTH };
            let ch = if suby { SUB_GRAIN_HEIGHT } else { GRAIN_HEIGHT };

            // With num_y_points == 0, buf_y is None and unused columns remain untouched.
            data.num_y_points = 0;
            let sentinel = 0x5a5ai16;
            let mut uv_no_y = [[sentinel; GRAIN_WIDTH]; GRAIN_HEIGHT];
            generate_grain_uv(&mut uv_no_y, None, &data, 0, subx, suby, 1023);
            for y in 0..ch {
                for x in cw..GRAIN_WIDTH {
                    assert_eq!(uv_no_y[y][x], sentinel);
                }
            }
            for y in ch..GRAIN_HEIGHT {
                assert_eq!(uv_no_y[y], [sentinel; GRAIN_WIDTH]);
            }

            // With num_y_points != 0, changing buf_y changes the chroma LUT.
            data.num_y_points = 3;
            let mut uv_with_ya = [[0i16; GRAIN_WIDTH]; GRAIN_HEIGHT];
            let mut uv_with_yb = [[0i16; GRAIN_WIDTH]; GRAIN_HEIGHT];
            let mut uv_plane1 = [[0i16; GRAIN_WIDTH]; GRAIN_HEIGHT];
            generate_grain_uv(&mut uv_with_ya, Some(&lut_y_a), &data, 0, subx, suby, 1023);
            generate_grain_uv(&mut uv_with_yb, Some(&lut_y_b), &data, 0, subx, suby, 1023);
            generate_grain_uv(&mut uv_plane1, Some(&lut_y_a), &data, 1, subx, suby, 1023);

            assert_ne!(uv_with_ya[..ch], uv_with_yb[..ch]);
            assert_ne!(uv_with_ya[..ch], uv_plane1[..ch]);
        }
    }

    #[test]
    fn fgy_overlap_and_restricted_range_clipping_8_10_12bit() {
        fn run_for_bitdepth<P: FilmGrainPixel + PartialEq + core::fmt::Debug>(bpc: i32) {
            let bitdepth_max = (1 << bpc) - 1;
            let bd_min_8 = bpc - 8;
            let mut data = sample_fg_data();
            data.scaling_shift = 8;
            let mut lut = [[P::Entry::ZERO; GRAIN_WIDTH]; GRAIN_HEIGHT];
            generate_grain_y(&mut lut, &data, bitdepth_max);
            let mut scaling = [0u8; 4096];
            scaling[..(bitdepth_max + 1) as usize].fill(255);

            let pw = 70usize;
            let bh = 32usize;
            let src_buf: Vec<Vec<P>> = (0..bh)
                .map(|y| {
                    (0..pw)
                        .map(|x| {
                            let v = match (x + y) % 3 {
                                0 => 0,
                                1 => bitdepth_max / 2,
                                _ => bitdepth_max,
                            };
                            P::from_int(v)
                        })
                        .collect()
                })
                .collect();
            let src_rows: Vec<&[P]> = src_buf.iter().map(Vec::as_slice).collect();
            let grain_rows: [&[P::Entry]; GRAIN_HEIGHT] = core::array::from_fn(|y| &lut[y][..]);

            let run = |overlap: bool, restricted: bool, row_num: i32, h: usize| -> Vec<Vec<P>> {
                let mut d = data;
                d.overlap_flag = i32::from(overlap);
                d.clip_to_restricted_range = i32::from(restricted);
                let mut dst_buf: Vec<Vec<P>> = vec![vec![P::from_int(0); pw]; h];
                let mut dst_rows: Vec<&mut [P]> =
                    dst_buf.iter_mut().map(Vec::as_mut_slice).collect();
                fgy_32x32xn(
                    &mut dst_rows,
                    &src_rows[..h],
                    &d,
                    pw,
                    &scaling[..(bitdepth_max + 1) as usize],
                    &grain_rows,
                    row_num,
                    bitdepth_max,
                );
                dst_buf
            };

            // Verify overlap affects only the 2-pixel left block borders and top 2 rows.
            let no_ov = run(false, false, 3, bh);
            let with_ov = run(true, false, 3, bh);
            let mut overlap_diffs = 0usize;
            for y in 0..bh {
                for x in 0..pw {
                    let in_x_overlap = x >= FG_BLOCK_SIZE && (x % FG_BLOCK_SIZE) < 2;
                    let in_y_overlap = y < 2;
                    if !in_x_overlap && !in_y_overlap {
                        assert_eq!(
                            no_ov[y][x], with_ov[y][x],
                            "non-overlap pixel ({x}, {y}) diverged for {bpc}-bit"
                        );
                    } else if no_ov[y][x] != with_ov[y][x] {
                        overlap_diffs += 1;
                    }
                }
            }
            assert!(
                overlap_diffs > 0,
                "expected overlap blending to change border samples for {bpc}-bit"
            );

            // Also test short trailing strip (bh = 1) with vertical overlap active.
            let short = run(true, false, 3, 1);
            assert_eq!(short[0], with_ov[0]);

            // Verify restricted range clips strictly to [16<<bd, 235<<bd], while full range
            // reaches outside those bounds.
            let restricted = run(true, true, 3, bh);
            let lo = 16 << bd_min_8;
            let hi = 235 << bd_min_8;
            let mut saw_outside_full = false;
            for y in 0..bh {
                for x in 0..pw {
                    let rv: i32 = restricted[y][x].into();
                    assert!(
                        (lo..=hi).contains(&rv),
                        "restricted sample {rv} out of [{lo}, {hi}] for {bpc}-bit"
                    );
                    let fv: i32 = with_ov[y][x].into();
                    if fv < lo || fv > hi {
                        saw_outside_full = true;
                    }
                }
            }
            assert!(
                saw_outside_full,
                "full-range output should exceed restricted bounds for {bpc}-bit"
            );
        }

        run_for_bitdepth::<u8>(8);
        run_for_bitdepth::<u16>(10);
        run_for_bitdepth::<u16>(12);
    }

    #[test]
    fn fguv_subsamplings_csfl_overlap_and_identity_clipping() {
        fn run_for_bitdepth<P: FilmGrainPixel + PartialEq + core::fmt::Debug>(bpc: i32) {
            let bitdepth_max = (1 << bpc) - 1;
            let bd_min_8 = bpc - 8;
            let data = sample_fg_data();
            let mut lut_y = [[P::Entry::ZERO; GRAIN_WIDTH]; GRAIN_HEIGHT];
            generate_grain_y(&mut lut_y, &data, bitdepth_max);

            let mut scaling = [0u8; 4096];
            generate_scaling(
                bpc,
                &data.uv_points[0][..data.num_uv_points[0] as usize],
                &mut scaling,
            );

            for (sx, sy) in [(1usize, 1usize), (1, 0), (0, 0)] {
                let cw = if sx != 0 {
                    SUB_GRAIN_WIDTH
                } else {
                    GRAIN_WIDTH
                };
                let ch = if sy != 0 {
                    SUB_GRAIN_HEIGHT
                } else {
                    GRAIN_HEIGHT
                };
                let mut lut_uv = [[P::Entry::ZERO; GRAIN_WIDTH]; GRAIN_HEIGHT];
                generate_grain_uv(
                    &mut lut_uv[..ch],
                    Some(&lut_y),
                    &data,
                    0,
                    sx != 0,
                    sy != 0,
                    bitdepth_max,
                );
                let grain_rows: Vec<&[P::Entry]> = (0..ch).map(|y| &lut_uv[y][..cw]).collect();

                let pw = 70 >> sx;
                let bh = FG_BLOCK_SIZE >> sy;
                let luma_w = pw << sx;
                let src_buf: Vec<Vec<P>> = (0..bh)
                    .map(|y| {
                        (0..pw)
                            .map(|x| P::from_int(((x * 29 + y * 53) as i32) & bitdepth_max))
                            .collect()
                    })
                    .collect();
                let luma_buf: Vec<Vec<P>> = (0..bh)
                    .map(|y| {
                        (0..luma_w)
                            .map(|x| P::from_int(((x * 13 + y * 41) as i32) & bitdepth_max))
                            .collect()
                    })
                    .collect();
                let src_rows: Vec<&[P]> = src_buf.iter().map(Vec::as_slice).collect();
                let luma_rows: Vec<&[P]> = luma_buf.iter().map(Vec::as_slice).collect();

                let call_fguv = |dst_rows: &mut [&mut [P]],
                                 src_r: &[&[P]],
                                 luma_r: &[&[P]],
                                 d: &Dav1dFilmGrainData,
                                 sc: &[u8],
                                 rn: i32,
                                 is_id: bool| match (sx, sy) {
                    (1, 1) => fguv_32x32xn::<P, P, 1, 1>(
                        dst_rows,
                        src_r,
                        luma_r,
                        d,
                        pw,
                        sc,
                        &grain_rows,
                        rn,
                        0,
                        is_id,
                        bitdepth_max,
                    ),
                    (1, 0) => fguv_32x32xn::<P, P, 1, 0>(
                        dst_rows,
                        src_r,
                        luma_r,
                        d,
                        pw,
                        sc,
                        &grain_rows,
                        rn,
                        0,
                        is_id,
                        bitdepth_max,
                    ),
                    (0, 0) => fguv_32x32xn::<P, P, 0, 0>(
                        dst_rows,
                        src_r,
                        luma_r,
                        d,
                        pw,
                        sc,
                        &grain_rows,
                        rn,
                        0,
                        is_id,
                        bitdepth_max,
                    ),
                    _ => unreachable!(),
                };

                let run = |overlap: bool, csfl: bool, restricted: bool, is_id: bool| {
                    let mut d = data;
                    d.overlap_flag = i32::from(overlap);
                    d.chroma_scaling_from_luma = i32::from(csfl);
                    d.clip_to_restricted_range = i32::from(restricted);
                    let mut dst_buf = vec![vec![P::from_int(0); pw]; bh];
                    let mut dst_rows: Vec<&mut [P]> =
                        dst_buf.iter_mut().map(Vec::as_mut_slice).collect();
                    call_fguv(
                        &mut dst_rows,
                        &src_rows,
                        &luma_rows,
                        &d,
                        &scaling[..(bitdepth_max + 1) as usize],
                        2,
                        is_id,
                    );
                    dst_buf
                };

                let no_ov = run(false, false, false, false);
                let with_ov = run(true, false, false, false);
                let block_step = FG_BLOCK_SIZE >> sx;
                let x_ov = 2 >> sx;
                let y_ov = 2 >> sy;
                for y in 0..bh {
                    for x in 0..pw {
                        let in_x_ov = x >= block_step && (x % block_step) < x_ov;
                        let in_y_ov = y < y_ov;
                        if !in_x_ov && !in_y_ov {
                            assert_eq!(no_ov[y][x], with_ov[y][x]);
                        }
                    }
                }

                // CSFL produces a different result than affine uv_mult/uv_luma_mult/uv_offset.
                let with_csfl = run(true, true, false, false);
                assert_ne!(with_ov, with_csfl);

                // Restricted range upper bound differs between identity (235) and YCbCr (240).
                let high_src = vec![vec![P::from_int(bitdepth_max); pw]; bh];
                let high_src_rows: Vec<&[P]> = high_src.iter().map(Vec::as_slice).collect();
                let mut d = data;
                d.clip_to_restricted_range = 1;
                d.chroma_scaling_from_luma = 1;
                let mut max_scaling = [0u8; 4096];
                max_scaling[..(bitdepth_max + 1) as usize].fill(255);
                let mut dst_id = vec![vec![P::from_int(0); pw]; bh];
                let mut dst_ycc = vec![vec![P::from_int(0); pw]; bh];
                {
                    let mut rows_id: Vec<&mut [P]> =
                        dst_id.iter_mut().map(Vec::as_mut_slice).collect();
                    call_fguv(
                        &mut rows_id,
                        &high_src_rows,
                        &luma_rows,
                        &d,
                        &max_scaling[..(bitdepth_max + 1) as usize],
                        0,
                        true,
                    );
                }
                {
                    let mut rows_ycc: Vec<&mut [P]> =
                        dst_ycc.iter_mut().map(Vec::as_mut_slice).collect();
                    call_fguv(
                        &mut rows_ycc,
                        &high_src_rows,
                        &luma_rows,
                        &d,
                        &max_scaling[..(bitdepth_max + 1) as usize],
                        0,
                        false,
                    );
                }
                let lo = 16 << bd_min_8;
                let hi_id = 235 << bd_min_8;
                let hi_ycc = 240 << bd_min_8;
                let mut saw_above_235 = false;
                for y in 0..bh {
                    for x in 0..pw {
                        let vid: i32 = dst_id[y][x].into();
                        let vycc: i32 = dst_ycc[y][x].into();
                        assert!((lo..=hi_id).contains(&vid));
                        assert!((lo..=hi_ycc).contains(&vycc));
                        if vycc > hi_id {
                            saw_above_235 = true;
                        }
                    }
                }
                assert!(
                    saw_above_235,
                    "non-identity restricted chroma should reach above 235<<bd"
                );
            }
        }

        run_for_bitdepth::<u8>(8);
        run_for_bitdepth::<u16>(10);
        run_for_bitdepth::<u16>(12);
    }
}
