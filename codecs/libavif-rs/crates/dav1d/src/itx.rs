/*
 * Copyright © 2018-2019, VideoLAN and dav1d authors
 * Copyright © 2018-2019, Two Orioles, LLC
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

//! Safe generic scalar 1D and 2D inverse transforms for 8-bit and 10/12-bit.
//!
//! Replaces `common/itx_1d.rs`, `b8/itx_tmpl.rs`, and `b16/itx_tmpl.rs`
//! (ported from upstream `src/itx_1d.c` and `src/itx_tmpl.c`). The thin
//! `unsafe extern "C"` DSP table adapters live in [`crate::itx_dsp`].

#![forbid(unsafe_code)]

use crate::common::scan::dav1d_last_nonzero_col_from_eob;
use crate::common::tables::dav1d_txfm_dimensions;
use crate::intra_neighbors::Pixel as NeighborPixel;
use crate::types::DCT_DCT;

/// Sample type for generic inverse transforms (`u8` for 8-bit, `u16` for 10/12-bit).
pub trait Pixel: NeighborPixel {
    /// Returns `(row_clip_min, col_clip_min)` matching upstream `itx_tmpl.c`.
    fn clip_mins(bitdepth_max: i32) -> (i32, i32);
}

impl Pixel for u8 {
    #[inline(always)]
    fn clip_mins(_bitdepth_max: i32) -> (i32, i32) {
        (i32::from(i16::MIN), i32::from(i16::MIN))
    }
}

impl Pixel for u16 {
    #[inline(always)]
    fn clip_mins(bitdepth_max: i32) -> (i32, i32) {
        let row_clip_min = ((!bitdepth_max as u32) << 7) as i32;
        let col_clip_min = ((!bitdepth_max as u32) << 5) as i32;
        (row_clip_min, col_clip_min)
    }
}

/// Transform coefficient type (`i16` for 8-bit, `i32` for 10/12-bit).
pub trait Coef: Copy {
    const ZERO: Self;
    fn to_i32(self) -> i32;
}

impl Coef for i16 {
    const ZERO: Self = 0;

    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }
}

impl Coef for i32 {
    const ZERO: Self = 0;

    #[inline(always)]
    fn to_i32(self) -> i32 {
        self
    }
}

/// Read-modify-write strided 2D destination block of initialized pixels.
///
/// Supports both positive and negative strides without requiring contiguous
/// memory.
pub trait DstRowsMut<P> {
    /// Returns row `y` (`0..height`) as a mutable slice of `width` pixels.
    fn row_mut(&mut self, y: usize) -> &mut [P];
}

#[derive(Copy, Clone, Eq, PartialEq)]
enum Tx1d {
    Dct,
    Adst,
    Identity,
    FlipAdst,
}

/// Maps DSP-table `TxfmType` (`0..16`, named `(vertical, horizontal)` in AV1)
/// to `[first_1d_horizontal, second_1d_vertical]`.
const TX1D_TYPES: [[Tx1d; 2]; 16] = [
    [Tx1d::Dct, Tx1d::Dct],           // DCT_DCT
    [Tx1d::Dct, Tx1d::Adst],          // ADST_DCT
    [Tx1d::Adst, Tx1d::Dct],          // DCT_ADST
    [Tx1d::Adst, Tx1d::Adst],         // ADST_ADST
    [Tx1d::Dct, Tx1d::FlipAdst],      // FLIPADST_DCT
    [Tx1d::FlipAdst, Tx1d::Dct],      // DCT_FLIPADST
    [Tx1d::FlipAdst, Tx1d::FlipAdst], // FLIPADST_FLIPADST
    [Tx1d::FlipAdst, Tx1d::Adst],     // ADST_FLIPADST
    [Tx1d::Adst, Tx1d::FlipAdst],     // FLIPADST_ADST
    [Tx1d::Identity, Tx1d::Identity], // IDTX
    [Tx1d::Identity, Tx1d::Dct],      // V_DCT
    [Tx1d::Dct, Tx1d::Identity],      // H_DCT
    [Tx1d::Identity, Tx1d::Adst],     // V_ADST
    [Tx1d::Adst, Tx1d::Identity],     // H_ADST
    [Tx1d::Identity, Tx1d::FlipAdst], // V_FLIPADST
    [Tx1d::FlipAdst, Tx1d::Identity], // H_FLIPADST
];

#[inline(always)]
fn iclip(v: i32, min: i32, max: i32) -> i32 {
    v.clamp(min, max)
}

fn inv_dct4_1d_internal(c: &mut [i32], stride: usize, min: i32, max: i32, tx64: bool) {
    assert!(stride > 0);
    let in0 = c[0];
    let in1 = c[stride];
    let (t0, t1, t2, t3) = if tx64 {
        let t1 = (in0 * 181 + 128) >> 8;
        let t0 = t1;
        let t2 = (in1 * 1567 + 2048) >> 12;
        let t3 = (in1 * 3784 + 2048) >> 12;
        (t0, t1, t2, t3)
    } else {
        let in2 = c[2 * stride];
        let in3 = c[3 * stride];
        let t0 = ((in0 + in2) * 181 + 128) >> 8;
        let t1 = ((in0 - in2) * 181 + 128) >> 8;
        let t2 = ((in1 * 1567 - in3 * (3784 - 4096) + 2048) >> 12) - in3;
        let t3 = ((in1 * (3784 - 4096) + in3 * 1567 + 2048) >> 12) + in1;
        (t0, t1, t2, t3)
    };
    c[0] = iclip(t0 + t3, min, max);
    c[stride] = iclip(t1 + t2, min, max);
    c[2 * stride] = iclip(t1 - t2, min, max);
    c[3 * stride] = iclip(t0 - t3, min, max);
}

fn inv_dct8_1d_internal(c: &mut [i32], stride: usize, min: i32, max: i32, tx64: bool) {
    assert!(stride > 0);
    inv_dct4_1d_internal(c, stride << 1, min, max, tx64);
    let in1 = c[stride];
    let in3 = c[3 * stride];
    let (t4a, mut t5a, mut t6a, t7a) = if tx64 {
        (
            (in1 * 799 + 2048) >> 12,
            (in3 * -2276 + 2048) >> 12,
            (in3 * 3406 + 2048) >> 12,
            (in1 * 4017 + 2048) >> 12,
        )
    } else {
        let in5 = c[5 * stride];
        let in7 = c[7 * stride];
        (
            ((in1 * 799 - in7 * (4017 - 4096) + 2048) >> 12) - in7,
            (in5 * 1703 - in3 * 1138 + 1024) >> 11,
            (in5 * 1138 + in3 * 1703 + 1024) >> 11,
            ((in1 * (4017 - 4096) + in7 * 799 + 2048) >> 12) + in1,
        )
    };
    let t4 = iclip(t4a + t5a, min, max);
    t5a = iclip(t4a - t5a, min, max);
    let t7 = iclip(t7a + t6a, min, max);
    t6a = iclip(t7a - t6a, min, max);
    let t5 = ((t6a - t5a) * 181 + 128) >> 8;
    let t6 = ((t6a + t5a) * 181 + 128) >> 8;
    let t0 = c[0];
    let t1 = c[2 * stride];
    let t2 = c[4 * stride];
    let t3 = c[6 * stride];
    c[0] = iclip(t0 + t7, min, max);
    c[stride] = iclip(t1 + t6, min, max);
    c[2 * stride] = iclip(t2 + t5, min, max);
    c[3 * stride] = iclip(t3 + t4, min, max);
    c[4 * stride] = iclip(t3 - t4, min, max);
    c[5 * stride] = iclip(t2 - t5, min, max);
    c[6 * stride] = iclip(t1 - t6, min, max);
    c[7 * stride] = iclip(t0 - t7, min, max);
}

fn inv_dct16_1d_internal(c: &mut [i32], stride: usize, min: i32, max: i32, tx64: bool) {
    assert!(stride > 0);
    inv_dct8_1d_internal(c, stride << 1, min, max, tx64);
    let in1 = c[stride];
    let in3 = c[3 * stride];
    let in5 = c[5 * stride];
    let in7 = c[7 * stride];
    let (mut t8a, mut t9a, mut t10a, mut t11a, mut t12a, mut t13a, mut t14a, mut t15a) = if tx64 {
        (
            (in1 * 401 + 2048) >> 12,
            (in7 * -2598 + 2048) >> 12,
            (in5 * 1931 + 2048) >> 12,
            (in3 * -1189 + 2048) >> 12,
            (in3 * 3920 + 2048) >> 12,
            (in5 * 3612 + 2048) >> 12,
            (in7 * 3166 + 2048) >> 12,
            (in1 * 4076 + 2048) >> 12,
        )
    } else {
        let in9 = c[9 * stride];
        let in11 = c[11 * stride];
        let in13 = c[13 * stride];
        let in15 = c[15 * stride];
        (
            ((in1 * 401 - in15 * (4076 - 4096) + 2048) >> 12) - in15,
            (in9 * 1583 - in7 * 1299 + 1024) >> 11,
            ((in5 * 1931 - in11 * (3612 - 4096) + 2048) >> 12) - in11,
            ((in13 * (3920 - 4096) - in3 * 1189 + 2048) >> 12) + in13,
            ((in13 * 1189 + in3 * (3920 - 4096) + 2048) >> 12) + in3,
            ((in5 * (3612 - 4096) + in11 * 1931 + 2048) >> 12) + in5,
            (in9 * 1299 + in7 * 1583 + 1024) >> 11,
            ((in1 * (4076 - 4096) + in15 * 401 + 2048) >> 12) + in1,
        )
    };
    let t8 = iclip(t8a + t9a, min, max);
    let mut t9 = iclip(t8a - t9a, min, max);
    let mut t10 = iclip(t11a - t10a, min, max);
    let mut t11 = iclip(t11a + t10a, min, max);
    let mut t12 = iclip(t12a + t13a, min, max);
    let mut t13 = iclip(t12a - t13a, min, max);
    let mut t14 = iclip(t15a - t14a, min, max);
    let t15 = iclip(t15a + t14a, min, max);
    t9a = ((t14 * 1567 - t9 * (3784 - 4096) + 2048) >> 12) - t9;
    t14a = ((t14 * (3784 - 4096) + t9 * 1567 + 2048) >> 12) + t14;
    t10a = ((-(t13 * (3784 - 4096) + t10 * 1567) + 2048) >> 12) - t13;
    t13a = ((t13 * 1567 - t10 * (3784 - 4096) + 2048) >> 12) - t10;
    t8a = iclip(t8 + t11, min, max);
    t9 = iclip(t9a + t10a, min, max);
    t10 = iclip(t9a - t10a, min, max);
    t11a = iclip(t8 - t11, min, max);
    t12a = iclip(t15 - t12, min, max);
    t13 = iclip(t14a - t13a, min, max);
    t14 = iclip(t14a + t13a, min, max);
    t15a = iclip(t15 + t12, min, max);
    t10a = ((t13 - t10) * 181 + 128) >> 8;
    t13a = ((t13 + t10) * 181 + 128) >> 8;
    t11 = ((t12a - t11a) * 181 + 128) >> 8;
    t12 = ((t12a + t11a) * 181 + 128) >> 8;
    let t0 = c[0];
    let t1 = c[2 * stride];
    let t2 = c[4 * stride];
    let t3 = c[6 * stride];
    let t4 = c[8 * stride];
    let t5 = c[10 * stride];
    let t6 = c[12 * stride];
    let t7 = c[14 * stride];
    c[0] = iclip(t0 + t15a, min, max);
    c[stride] = iclip(t1 + t14, min, max);
    c[2 * stride] = iclip(t2 + t13a, min, max);
    c[3 * stride] = iclip(t3 + t12, min, max);
    c[4 * stride] = iclip(t4 + t11, min, max);
    c[5 * stride] = iclip(t5 + t10a, min, max);
    c[6 * stride] = iclip(t6 + t9, min, max);
    c[7 * stride] = iclip(t7 + t8a, min, max);
    c[8 * stride] = iclip(t7 - t8a, min, max);
    c[9 * stride] = iclip(t6 - t9, min, max);
    c[10 * stride] = iclip(t5 - t10a, min, max);
    c[11 * stride] = iclip(t4 - t11, min, max);
    c[12 * stride] = iclip(t3 - t12, min, max);
    c[13 * stride] = iclip(t2 - t13a, min, max);
    c[14 * stride] = iclip(t1 - t14, min, max);
    c[15 * stride] = iclip(t0 - t15a, min, max);
}

fn inv_dct32_1d_internal(c: &mut [i32], stride: usize, min: i32, max: i32, tx64: bool) {
    assert!(stride > 0);
    inv_dct16_1d_internal(c, stride << 1, min, max, tx64);
    let in1 = c[stride];
    let in3 = c[3 * stride];
    let in5 = c[5 * stride];
    let in7 = c[7 * stride];
    let in9 = c[9 * stride];
    let in11 = c[11 * stride];
    let in13 = c[13 * stride];
    let in15 = c[15 * stride];
    let (
        mut t16a,
        mut t17a,
        mut t18a,
        mut t19a,
        mut t20a,
        mut t21a,
        mut t22a,
        mut t23a,
        mut t24a,
        mut t25a,
        mut t26a,
        mut t27a,
        mut t28a,
        mut t29a,
        mut t30a,
        mut t31a,
    ) = if tx64 {
        (
            (in1 * 201 + 2048) >> 12,
            (in15 * -2751 + 2048) >> 12,
            (in9 * 1751 + 2048) >> 12,
            (in7 * -1380 + 2048) >> 12,
            (in5 * 995 + 2048) >> 12,
            (in11 * -2106 + 2048) >> 12,
            (in13 * 2440 + 2048) >> 12,
            (in3 * -601 + 2048) >> 12,
            (in3 * 4052 + 2048) >> 12,
            (in13 * 3290 + 2048) >> 12,
            (in11 * 3513 + 2048) >> 12,
            (in5 * 3973 + 2048) >> 12,
            (in7 * 3857 + 2048) >> 12,
            (in9 * 3703 + 2048) >> 12,
            (in15 * 3035 + 2048) >> 12,
            (in1 * 4091 + 2048) >> 12,
        )
    } else {
        let in17 = c[17 * stride];
        let in19 = c[19 * stride];
        let in21 = c[21 * stride];
        let in23 = c[23 * stride];
        let in25 = c[25 * stride];
        let in27 = c[27 * stride];
        let in29 = c[29 * stride];
        let in31 = c[31 * stride];
        (
            ((in1 * 201 - in31 * (4091 - 4096) + 2048) >> 12) - in31,
            ((in17 * (3035 - 4096) - in15 * 2751 + 2048) >> 12) + in17,
            ((in9 * 1751 - in23 * (3703 - 4096) + 2048) >> 12) - in23,
            ((in25 * (3857 - 4096) - in7 * 1380 + 2048) >> 12) + in25,
            ((in5 * 995 - in27 * (3973 - 4096) + 2048) >> 12) - in27,
            ((in21 * (3513 - 4096) - in11 * 2106 + 2048) >> 12) + in21,
            (in13 * 1220 - in19 * 1645 + 1024) >> 11,
            ((in29 * (4052 - 4096) - in3 * 601 + 2048) >> 12) + in29,
            ((in29 * 601 + in3 * (4052 - 4096) + 2048) >> 12) + in3,
            (in13 * 1645 + in19 * 1220 + 1024) >> 11,
            ((in21 * 2106 + in11 * (3513 - 4096) + 2048) >> 12) + in11,
            ((in5 * (3973 - 4096) + in27 * 995 + 2048) >> 12) + in5,
            ((in25 * 1380 + in7 * (3857 - 4096) + 2048) >> 12) + in7,
            ((in9 * (3703 - 4096) + in23 * 1751 + 2048) >> 12) + in9,
            ((in17 * 2751 + in15 * (3035 - 4096) + 2048) >> 12) + in15,
            ((in1 * (4091 - 4096) + in31 * 201 + 2048) >> 12) + in1,
        )
    };
    let mut t16 = iclip(t16a + t17a, min, max);
    let mut t17 = iclip(t16a - t17a, min, max);
    let mut t18 = iclip(t19a - t18a, min, max);
    let mut t19 = iclip(t19a + t18a, min, max);
    let mut t20 = iclip(t20a + t21a, min, max);
    let mut t21 = iclip(t20a - t21a, min, max);
    let mut t22 = iclip(t23a - t22a, min, max);
    let mut t23 = iclip(t23a + t22a, min, max);
    let mut t24 = iclip(t24a + t25a, min, max);
    let mut t25 = iclip(t24a - t25a, min, max);
    let mut t26 = iclip(t27a - t26a, min, max);
    let mut t27 = iclip(t27a + t26a, min, max);
    let mut t28 = iclip(t28a + t29a, min, max);
    let mut t29 = iclip(t28a - t29a, min, max);
    let mut t30 = iclip(t31a - t30a, min, max);
    let mut t31 = iclip(t31a + t30a, min, max);
    t17a = ((t30 * 799 - t17 * (4017 - 4096) + 2048) >> 12) - t17;
    t30a = ((t30 * (4017 - 4096) + t17 * 799 + 2048) >> 12) + t30;
    t18a = ((-(t29 * (4017 - 4096) + t18 * 799) + 2048) >> 12) - t29;
    t29a = ((t29 * 799 - t18 * (4017 - 4096) + 2048) >> 12) - t18;
    t21a = (t26 * 1703 - t21 * 1138 + 1024) >> 11;
    t26a = (t26 * 1138 + t21 * 1703 + 1024) >> 11;
    t22a = (-(t25 * 1138 + t22 * 1703) + 1024) >> 11;
    t25a = (t25 * 1703 - t22 * 1138 + 1024) >> 11;
    t16a = iclip(t16 + t19, min, max);
    t17 = iclip(t17a + t18a, min, max);
    t18 = iclip(t17a - t18a, min, max);
    t19a = iclip(t16 - t19, min, max);
    t20a = iclip(t23 - t20, min, max);
    t21 = iclip(t22a - t21a, min, max);
    t22 = iclip(t22a + t21a, min, max);
    t23a = iclip(t23 + t20, min, max);
    t24a = iclip(t24 + t27, min, max);
    t25 = iclip(t25a + t26a, min, max);
    t26 = iclip(t25a - t26a, min, max);
    t27a = iclip(t24 - t27, min, max);
    t28a = iclip(t31 - t28, min, max);
    t29 = iclip(t30a - t29a, min, max);
    t30 = iclip(t30a + t29a, min, max);
    t31a = iclip(t31 + t28, min, max);
    t18a = ((t29 * 1567 - t18 * (3784 - 4096) + 2048) >> 12) - t18;
    t29a = ((t29 * (3784 - 4096) + t18 * 1567 + 2048) >> 12) + t29;
    t19 = ((t28a * 1567 - t19a * (3784 - 4096) + 2048) >> 12) - t19a;
    t28 = ((t28a * (3784 - 4096) + t19a * 1567 + 2048) >> 12) + t28a;
    t20 = ((-(t27a * (3784 - 4096) + t20a * 1567) + 2048) >> 12) - t27a;
    t27 = ((t27a * 1567 - t20a * (3784 - 4096) + 2048) >> 12) - t20a;
    t21a = ((-(t26 * (3784 - 4096) + t21 * 1567) + 2048) >> 12) - t26;
    t26a = ((t26 * 1567 - t21 * (3784 - 4096) + 2048) >> 12) - t21;
    t16 = iclip(t16a + t23a, min, max);
    t17a = iclip(t17 + t22, min, max);
    t18 = iclip(t18a + t21a, min, max);
    t19a = iclip(t19 + t20, min, max);
    t20a = iclip(t19 - t20, min, max);
    t21 = iclip(t18a - t21a, min, max);
    t22a = iclip(t17 - t22, min, max);
    t23 = iclip(t16a - t23a, min, max);
    t24 = iclip(t31a - t24a, min, max);
    t25a = iclip(t30 - t25, min, max);
    t26 = iclip(t29a - t26a, min, max);
    t27a = iclip(t28 - t27, min, max);
    t28a = iclip(t28 + t27, min, max);
    t29 = iclip(t29a + t26a, min, max);
    t30a = iclip(t30 + t25, min, max);
    t31 = iclip(t31a + t24a, min, max);
    t20 = ((t27a - t20a) * 181 + 128) >> 8;
    t27 = ((t27a + t20a) * 181 + 128) >> 8;
    t21a = ((t26 - t21) * 181 + 128) >> 8;
    t26a = ((t26 + t21) * 181 + 128) >> 8;
    t22 = ((t25a - t22a) * 181 + 128) >> 8;
    t25 = ((t25a + t22a) * 181 + 128) >> 8;
    t23a = ((t24 - t23) * 181 + 128) >> 8;
    t24a = ((t24 + t23) * 181 + 128) >> 8;
    let t0 = c[0];
    let t1 = c[2 * stride];
    let t2 = c[4 * stride];
    let t3 = c[6 * stride];
    let t4 = c[8 * stride];
    let t5 = c[10 * stride];
    let t6 = c[12 * stride];
    let t7 = c[14 * stride];
    let t8 = c[16 * stride];
    let t9 = c[18 * stride];
    let t10 = c[20 * stride];
    let t11 = c[22 * stride];
    let t12 = c[24 * stride];
    let t13 = c[26 * stride];
    let t14 = c[28 * stride];
    let t15 = c[30 * stride];
    c[0] = iclip(t0 + t31, min, max);
    c[stride] = iclip(t1 + t30a, min, max);
    c[2 * stride] = iclip(t2 + t29, min, max);
    c[3 * stride] = iclip(t3 + t28a, min, max);
    c[4 * stride] = iclip(t4 + t27, min, max);
    c[5 * stride] = iclip(t5 + t26a, min, max);
    c[6 * stride] = iclip(t6 + t25, min, max);
    c[7 * stride] = iclip(t7 + t24a, min, max);
    c[8 * stride] = iclip(t8 + t23a, min, max);
    c[9 * stride] = iclip(t9 + t22, min, max);
    c[10 * stride] = iclip(t10 + t21a, min, max);
    c[11 * stride] = iclip(t11 + t20, min, max);
    c[12 * stride] = iclip(t12 + t19a, min, max);
    c[13 * stride] = iclip(t13 + t18, min, max);
    c[14 * stride] = iclip(t14 + t17a, min, max);
    c[15 * stride] = iclip(t15 + t16, min, max);
    c[16 * stride] = iclip(t15 - t16, min, max);
    c[17 * stride] = iclip(t14 - t17a, min, max);
    c[18 * stride] = iclip(t13 - t18, min, max);
    c[19 * stride] = iclip(t12 - t19a, min, max);
    c[20 * stride] = iclip(t11 - t20, min, max);
    c[21 * stride] = iclip(t10 - t21a, min, max);
    c[22 * stride] = iclip(t9 - t22, min, max);
    c[23 * stride] = iclip(t8 - t23a, min, max);
    c[24 * stride] = iclip(t7 - t24a, min, max);
    c[25 * stride] = iclip(t6 - t25, min, max);
    c[26 * stride] = iclip(t5 - t26a, min, max);
    c[27 * stride] = iclip(t4 - t27, min, max);
    c[28 * stride] = iclip(t3 - t28a, min, max);
    c[29 * stride] = iclip(t2 - t29, min, max);
    c[30 * stride] = iclip(t1 - t30a, min, max);
    c[31 * stride] = iclip(t0 - t31, min, max);
}

fn inv_dct64_1d(c: &mut [i32], stride: usize, min: i32, max: i32) {
    assert!(stride > 0);
    inv_dct32_1d_internal(c, stride << 1, min, max, true);
    let in1 = c[stride];
    let in3 = c[3 * stride];
    let in5 = c[5 * stride];
    let in7 = c[7 * stride];
    let in9 = c[9 * stride];
    let in11 = c[11 * stride];
    let in13 = c[13 * stride];
    let in15 = c[15 * stride];
    let in17 = c[17 * stride];
    let in19 = c[19 * stride];
    let in21 = c[21 * stride];
    let in23 = c[23 * stride];
    let in25 = c[25 * stride];
    let in27 = c[27 * stride];
    let in29 = c[29 * stride];
    let in31 = c[31 * stride];
    let mut t32a = (in1 * 101 + 2048) >> 12;
    let mut t33a = (in31 * -2824 + 2048) >> 12;
    let mut t34a = (in17 * 1660 + 2048) >> 12;
    let mut t35a = (in15 * -1474 + 2048) >> 12;
    let mut t36a = (in9 * 897 + 2048) >> 12;
    let mut t37a = (in23 * -2191 + 2048) >> 12;
    let mut t38a = (in25 * 2359 + 2048) >> 12;
    let mut t39a = (in7 * -700 + 2048) >> 12;
    let mut t40a = (in5 * 501 + 2048) >> 12;
    let mut t41a = (in27 * -2520 + 2048) >> 12;
    let mut t42a = (in21 * 2019 + 2048) >> 12;
    let mut t43a = (in11 * -1092 + 2048) >> 12;
    let mut t44a = (in13 * 1285 + 2048) >> 12;
    let mut t45a = (in19 * -1842 + 2048) >> 12;
    let mut t46a = (in29 * 2675 + 2048) >> 12;
    let mut t47a = (in3 * -301 + 2048) >> 12;
    let mut t48a = (in3 * 4085 + 2048) >> 12;
    let mut t49a = (in29 * 3102 + 2048) >> 12;
    let mut t50a = (in19 * 3659 + 2048) >> 12;
    let mut t51a = (in13 * 3889 + 2048) >> 12;
    let mut t52a = (in11 * 3948 + 2048) >> 12;
    let mut t53a = (in21 * 3564 + 2048) >> 12;
    let mut t54a = (in27 * 3229 + 2048) >> 12;
    let mut t55a = (in5 * 4065 + 2048) >> 12;
    let mut t56a = (in7 * 4036 + 2048) >> 12;
    let mut t57a = (in25 * 3349 + 2048) >> 12;
    let mut t58a = (in23 * 3461 + 2048) >> 12;
    let mut t59a = (in9 * 3996 + 2048) >> 12;
    let mut t60a = (in15 * 3822 + 2048) >> 12;
    let mut t61a = (in17 * 3745 + 2048) >> 12;
    let mut t62a = (in31 * 2967 + 2048) >> 12;
    let mut t63a = (in1 * 4095 + 2048) >> 12;
    let mut t32 = iclip(t32a + t33a, min, max);
    let mut t33 = iclip(t32a - t33a, min, max);
    let mut t34 = iclip(t35a - t34a, min, max);
    let mut t35 = iclip(t35a + t34a, min, max);
    let mut t36 = iclip(t36a + t37a, min, max);
    let mut t37 = iclip(t36a - t37a, min, max);
    let mut t38 = iclip(t39a - t38a, min, max);
    let mut t39 = iclip(t39a + t38a, min, max);
    let mut t40 = iclip(t40a + t41a, min, max);
    let mut t41 = iclip(t40a - t41a, min, max);
    let mut t42 = iclip(t43a - t42a, min, max);
    let mut t43 = iclip(t43a + t42a, min, max);
    let mut t44 = iclip(t44a + t45a, min, max);
    let mut t45 = iclip(t44a - t45a, min, max);
    let mut t46 = iclip(t47a - t46a, min, max);
    let mut t47 = iclip(t47a + t46a, min, max);
    let mut t48 = iclip(t48a + t49a, min, max);
    let mut t49 = iclip(t48a - t49a, min, max);
    let mut t50 = iclip(t51a - t50a, min, max);
    let mut t51 = iclip(t51a + t50a, min, max);
    let mut t52 = iclip(t52a + t53a, min, max);
    let mut t53 = iclip(t52a - t53a, min, max);
    let mut t54 = iclip(t55a - t54a, min, max);
    let mut t55 = iclip(t55a + t54a, min, max);
    let mut t56 = iclip(t56a + t57a, min, max);
    let mut t57 = iclip(t56a - t57a, min, max);
    let mut t58 = iclip(t59a - t58a, min, max);
    let mut t59 = iclip(t59a + t58a, min, max);
    let mut t60 = iclip(t60a + t61a, min, max);
    let mut t61 = iclip(t60a - t61a, min, max);
    let mut t62 = iclip(t63a - t62a, min, max);
    let mut t63 = iclip(t63a + t62a, min, max);
    t33a = ((t33 * (4096 - 4076) + t62 * 401 + 2048) >> 12) - t33;
    t34a = ((t34 * -401 + t61 * (4096 - 4076) + 2048) >> 12) - t61;
    t37a = (t37 * -1299 + t58 * 1583 + 1024) >> 11;
    t38a = (t38 * -1583 + t57 * -1299 + 1024) >> 11;
    t41a = ((t41 * (4096 - 3612) + t54 * 1931 + 2048) >> 12) - t41;
    t42a = ((t42 * -1931 + t53 * (4096 - 3612) + 2048) >> 12) - t53;
    t45a = ((t45 * -1189 + t50 * (3920 - 4096) + 2048) >> 12) + t50;
    t46a = ((t46 * (4096 - 3920) + t49 * -1189 + 2048) >> 12) - t46;
    t49a = ((t46 * -1189 + t49 * (3920 - 4096) + 2048) >> 12) + t49;
    t50a = ((t45 * (3920 - 4096) + t50 * 1189 + 2048) >> 12) + t45;
    t53a = ((t42 * (4096 - 3612) + t53 * 1931 + 2048) >> 12) - t42;
    t54a = ((t41 * 1931 + t54 * (3612 - 4096) + 2048) >> 12) + t54;
    t57a = (t38 * -1299 + t57 * 1583 + 1024) >> 11;
    t58a = (t37 * 1583 + t58 * 1299 + 1024) >> 11;
    t61a = ((t34 * (4096 - 4076) + t61 * 401 + 2048) >> 12) - t34;
    t62a = ((t33 * 401 + t62 * (4076 - 4096) + 2048) >> 12) + t62;
    t32a = iclip(t32 + t35, min, max);
    t33 = iclip(t33a + t34a, min, max);
    t34 = iclip(t33a - t34a, min, max);
    t35a = iclip(t32 - t35, min, max);
    t36a = iclip(t39 - t36, min, max);
    t37 = iclip(t38a - t37a, min, max);
    t38 = iclip(t38a + t37a, min, max);
    t39a = iclip(t39 + t36, min, max);
    t40a = iclip(t40 + t43, min, max);
    t41 = iclip(t41a + t42a, min, max);
    t42 = iclip(t41a - t42a, min, max);
    t43a = iclip(t40 - t43, min, max);
    t44a = iclip(t47 - t44, min, max);
    t45 = iclip(t46a - t45a, min, max);
    t46 = iclip(t46a + t45a, min, max);
    t47a = iclip(t47 + t44, min, max);
    t48a = iclip(t48 + t51, min, max);
    t49 = iclip(t49a + t50a, min, max);
    t50 = iclip(t49a - t50a, min, max);
    t51a = iclip(t48 - t51, min, max);
    t52a = iclip(t55 - t52, min, max);
    t53 = iclip(t54a - t53a, min, max);
    t54 = iclip(t54a + t53a, min, max);
    t55a = iclip(t55 + t52, min, max);
    t56a = iclip(t56 + t59, min, max);
    t57 = iclip(t57a + t58a, min, max);
    t58 = iclip(t57a - t58a, min, max);
    t59a = iclip(t56 - t59, min, max);
    t60a = iclip(t63 - t60, min, max);
    t61 = iclip(t62a - t61a, min, max);
    t62 = iclip(t62a + t61a, min, max);
    t63a = iclip(t63 + t60, min, max);
    t34a = ((t34 * (4096 - 4017) + t61 * 799 + 2048) >> 12) - t34;
    t35 = ((t35a * (4096 - 4017) + t60a * 799 + 2048) >> 12) - t35a;
    t36 = ((t36a * -799 + t59a * (4096 - 4017) + 2048) >> 12) - t59a;
    t37a = ((t37 * -799 + t58 * (4096 - 4017) + 2048) >> 12) - t58;
    t42a = (t42 * -1138 + t53 * 1703 + 1024) >> 11;
    t43 = (t43a * -1138 + t52a * 1703 + 1024) >> 11;
    t44 = (t44a * -1703 + t51a * -1138 + 1024) >> 11;
    t45a = (t45 * -1703 + t50 * -1138 + 1024) >> 11;
    t50a = (t45 * -1138 + t50 * 1703 + 1024) >> 11;
    t51 = (t44a * -1138 + t51a * 1703 + 1024) >> 11;
    t52 = (t43a * 1703 + t52a * 1138 + 1024) >> 11;
    t53a = (t42 * 1703 + t53 * 1138 + 1024) >> 11;
    t58a = ((t37 * (4096 - 4017) + t58 * 799 + 2048) >> 12) - t37;
    t59 = ((t36a * (4096 - 4017) + t59a * 799 + 2048) >> 12) - t36a;
    t60 = ((t35a * 799 + t60a * (4017 - 4096) + 2048) >> 12) + t60a;
    t61a = ((t34 * 799 + t61 * (4017 - 4096) + 2048) >> 12) + t61;
    t32 = iclip(t32a + t39a, min, max);
    t33a = iclip(t33 + t38, min, max);
    t34 = iclip(t34a + t37a, min, max);
    t35a = iclip(t35 + t36, min, max);
    t36a = iclip(t35 - t36, min, max);
    t37 = iclip(t34a - t37a, min, max);
    t38a = iclip(t33 - t38, min, max);
    t39 = iclip(t32a - t39a, min, max);
    t40 = iclip(t47a - t40a, min, max);
    t41a = iclip(t46 - t41, min, max);
    t42 = iclip(t45a - t42a, min, max);
    t43a = iclip(t44 - t43, min, max);
    t44a = iclip(t44 + t43, min, max);
    t45 = iclip(t45a + t42a, min, max);
    t46a = iclip(t46 + t41, min, max);
    t47 = iclip(t47a + t40a, min, max);
    t48 = iclip(t48a + t55a, min, max);
    t49a = iclip(t49 + t54, min, max);
    t50 = iclip(t50a + t53a, min, max);
    t51a = iclip(t51 + t52, min, max);
    t52a = iclip(t51 - t52, min, max);
    t53 = iclip(t50a - t53a, min, max);
    t54a = iclip(t49 - t54, min, max);
    t55 = iclip(t48a - t55a, min, max);
    t56 = iclip(t63a - t56a, min, max);
    t57a = iclip(t62 - t57, min, max);
    t58 = iclip(t61a - t58a, min, max);
    t59a = iclip(t60 - t59, min, max);
    t60a = iclip(t60 + t59, min, max);
    t61 = iclip(t61a + t58a, min, max);
    t62a = iclip(t62 + t57, min, max);
    t63 = iclip(t63a + t56a, min, max);
    t36 = ((t36a * (4096 - 3784) + t59a * 1567 + 2048) >> 12) - t36a;
    t37a = ((t37 * (4096 - 3784) + t58 * 1567 + 2048) >> 12) - t37;
    t38 = ((t38a * (4096 - 3784) + t57a * 1567 + 2048) >> 12) - t38a;
    t39a = ((t39 * (4096 - 3784) + t56 * 1567 + 2048) >> 12) - t39;
    t40a = ((t40 * -1567 + t55 * (4096 - 3784) + 2048) >> 12) - t55;
    t41 = ((t41a * -1567 + t54a * (4096 - 3784) + 2048) >> 12) - t54a;
    t42a = ((t42 * -1567 + t53 * (4096 - 3784) + 2048) >> 12) - t53;
    t43 = ((t43a * -1567 + t52a * (4096 - 3784) + 2048) >> 12) - t52a;
    t52 = ((t43a * (4096 - 3784) + t52a * 1567 + 2048) >> 12) - t43a;
    t53a = ((t42 * (4096 - 3784) + t53 * 1567 + 2048) >> 12) - t42;
    t54 = ((t41a * (4096 - 3784) + t54a * 1567 + 2048) >> 12) - t41a;
    t55a = ((t40 * (4096 - 3784) + t55 * 1567 + 2048) >> 12) - t40;
    t56a = ((t39 * 1567 + t56 * (3784 - 4096) + 2048) >> 12) + t56;
    t57 = ((t38a * 1567 + t57a * (3784 - 4096) + 2048) >> 12) + t57a;
    t58a = ((t37 * 1567 + t58 * (3784 - 4096) + 2048) >> 12) + t58;
    t59 = ((t36a * 1567 + t59a * (3784 - 4096) + 2048) >> 12) + t59a;
    t32a = iclip(t32 + t47, min, max);
    t33 = iclip(t33a + t46a, min, max);
    t34a = iclip(t34 + t45, min, max);
    t35 = iclip(t35a + t44a, min, max);
    t36a = iclip(t36 + t43, min, max);
    t37 = iclip(t37a + t42a, min, max);
    t38a = iclip(t38 + t41, min, max);
    t39 = iclip(t39a + t40a, min, max);
    t40 = iclip(t39a - t40a, min, max);
    t41a = iclip(t38 - t41, min, max);
    t42 = iclip(t37a - t42a, min, max);
    t43a = iclip(t36 - t43, min, max);
    t44 = iclip(t35a - t44a, min, max);
    t45a = iclip(t34 - t45, min, max);
    t46 = iclip(t33a - t46a, min, max);
    t47a = iclip(t32 - t47, min, max);
    t48a = iclip(t63 - t48, min, max);
    t49 = iclip(t62a - t49a, min, max);
    t50a = iclip(t61 - t50, min, max);
    t51 = iclip(t60a - t51a, min, max);
    t52a = iclip(t59 - t52, min, max);
    t53 = iclip(t58a - t53a, min, max);
    t54a = iclip(t57 - t54, min, max);
    t55 = iclip(t56a - t55a, min, max);
    t56 = iclip(t56a + t55a, min, max);
    t57a = iclip(t57 + t54, min, max);
    t58 = iclip(t58a + t53a, min, max);
    t59a = iclip(t59 + t52, min, max);
    t60 = iclip(t60a + t51a, min, max);
    t61a = iclip(t61 + t50, min, max);
    t62 = iclip(t62a + t49a, min, max);
    t63a = iclip(t63 + t48, min, max);
    t40a = ((t55 - t40) * 181 + 128) >> 8;
    t41 = ((t54a - t41a) * 181 + 128) >> 8;
    t42a = ((t53 - t42) * 181 + 128) >> 8;
    t43 = ((t52a - t43a) * 181 + 128) >> 8;
    t44a = ((t51 - t44) * 181 + 128) >> 8;
    t45 = ((t50a - t45a) * 181 + 128) >> 8;
    t46a = ((t49 - t46) * 181 + 128) >> 8;
    t47 = ((t48a - t47a) * 181 + 128) >> 8;
    t48 = ((t47a + t48a) * 181 + 128) >> 8;
    t49a = ((t46 + t49) * 181 + 128) >> 8;
    t50 = ((t45a + t50a) * 181 + 128) >> 8;
    t51a = ((t44 + t51) * 181 + 128) >> 8;
    t52 = ((t43a + t52a) * 181 + 128) >> 8;
    t53a = ((t42 + t53) * 181 + 128) >> 8;
    t54 = ((t41a + t54a) * 181 + 128) >> 8;
    t55a = ((t40 + t55) * 181 + 128) >> 8;
    let t0 = c[0];
    let t1 = c[2 * stride];
    let t2 = c[4 * stride];
    let t3 = c[6 * stride];
    let t4 = c[8 * stride];
    let t5 = c[10 * stride];
    let t6 = c[12 * stride];
    let t7 = c[14 * stride];
    let t8 = c[16 * stride];
    let t9 = c[18 * stride];
    let t10 = c[20 * stride];
    let t11 = c[22 * stride];
    let t12 = c[24 * stride];
    let t13 = c[26 * stride];
    let t14 = c[28 * stride];
    let t15 = c[30 * stride];
    let t16 = c[32 * stride];
    let t17 = c[34 * stride];
    let t18 = c[36 * stride];
    let t19 = c[38 * stride];
    let t20 = c[40 * stride];
    let t21 = c[42 * stride];
    let t22 = c[44 * stride];
    let t23 = c[46 * stride];
    let t24 = c[48 * stride];
    let t25 = c[50 * stride];
    let t26 = c[52 * stride];
    let t27 = c[54 * stride];
    let t28 = c[56 * stride];
    let t29 = c[58 * stride];
    let t30 = c[60 * stride];
    let t31 = c[62 * stride];
    c[0] = iclip(t0 + t63a, min, max);
    c[stride] = iclip(t1 + t62, min, max);
    c[2 * stride] = iclip(t2 + t61a, min, max);
    c[3 * stride] = iclip(t3 + t60, min, max);
    c[4 * stride] = iclip(t4 + t59a, min, max);
    c[5 * stride] = iclip(t5 + t58, min, max);
    c[6 * stride] = iclip(t6 + t57a, min, max);
    c[7 * stride] = iclip(t7 + t56, min, max);
    c[8 * stride] = iclip(t8 + t55a, min, max);
    c[9 * stride] = iclip(t9 + t54, min, max);
    c[10 * stride] = iclip(t10 + t53a, min, max);
    c[11 * stride] = iclip(t11 + t52, min, max);
    c[12 * stride] = iclip(t12 + t51a, min, max);
    c[13 * stride] = iclip(t13 + t50, min, max);
    c[14 * stride] = iclip(t14 + t49a, min, max);
    c[15 * stride] = iclip(t15 + t48, min, max);
    c[16 * stride] = iclip(t16 + t47, min, max);
    c[17 * stride] = iclip(t17 + t46a, min, max);
    c[18 * stride] = iclip(t18 + t45, min, max);
    c[19 * stride] = iclip(t19 + t44a, min, max);
    c[20 * stride] = iclip(t20 + t43, min, max);
    c[21 * stride] = iclip(t21 + t42a, min, max);
    c[22 * stride] = iclip(t22 + t41, min, max);
    c[23 * stride] = iclip(t23 + t40a, min, max);
    c[24 * stride] = iclip(t24 + t39, min, max);
    c[25 * stride] = iclip(t25 + t38a, min, max);
    c[26 * stride] = iclip(t26 + t37, min, max);
    c[27 * stride] = iclip(t27 + t36a, min, max);
    c[28 * stride] = iclip(t28 + t35, min, max);
    c[29 * stride] = iclip(t29 + t34a, min, max);
    c[30 * stride] = iclip(t30 + t33, min, max);
    c[31 * stride] = iclip(t31 + t32a, min, max);
    c[32 * stride] = iclip(t31 - t32a, min, max);
    c[33 * stride] = iclip(t30 - t33, min, max);
    c[34 * stride] = iclip(t29 - t34a, min, max);
    c[35 * stride] = iclip(t28 - t35, min, max);
    c[36 * stride] = iclip(t27 - t36a, min, max);
    c[37 * stride] = iclip(t26 - t37, min, max);
    c[38 * stride] = iclip(t25 - t38a, min, max);
    c[39 * stride] = iclip(t24 - t39, min, max);
    c[40 * stride] = iclip(t23 - t40a, min, max);
    c[41 * stride] = iclip(t22 - t41, min, max);
    c[42 * stride] = iclip(t21 - t42a, min, max);
    c[43 * stride] = iclip(t20 - t43, min, max);
    c[44 * stride] = iclip(t19 - t44a, min, max);
    c[45 * stride] = iclip(t18 - t45, min, max);
    c[46 * stride] = iclip(t17 - t46a, min, max);
    c[47 * stride] = iclip(t16 - t47, min, max);
    c[48 * stride] = iclip(t15 - t48, min, max);
    c[49 * stride] = iclip(t14 - t49a, min, max);
    c[50 * stride] = iclip(t13 - t50, min, max);
    c[51 * stride] = iclip(t12 - t51a, min, max);
    c[52 * stride] = iclip(t11 - t52, min, max);
    c[53 * stride] = iclip(t10 - t53a, min, max);
    c[54 * stride] = iclip(t9 - t54, min, max);
    c[55 * stride] = iclip(t8 - t55a, min, max);
    c[56 * stride] = iclip(t7 - t56, min, max);
    c[57 * stride] = iclip(t6 - t57a, min, max);
    c[58 * stride] = iclip(t5 - t58, min, max);
    c[59 * stride] = iclip(t4 - t59a, min, max);
    c[60 * stride] = iclip(t3 - t60, min, max);
    c[61 * stride] = iclip(t2 - t61a, min, max);
    c[62 * stride] = iclip(t1 - t62, min, max);
    c[63 * stride] = iclip(t0 - t63a, min, max);
}

#[inline(always)]
fn out_idx<const N: usize, const FLIP: bool>(k: usize, stride: usize) -> usize {
    if FLIP {
        (N - 1 - k) * stride
    } else {
        k * stride
    }
}

fn inv_adst4_1d<const FLIP: bool>(c: &mut [i32], stride: usize) {
    assert!(stride > 0);
    let in0 = c[0];
    let in1 = c[stride];
    let in2 = c[2 * stride];
    let in3 = c[3 * stride];
    c[out_idx::<4, FLIP>(0, stride)] =
        ((1321 * in0 + (3803 - 4096) * in2 + (2482 - 4096) * in3 + (3344 - 4096) * in1 + 2048)
            >> 12)
            + in2
            + in3
            + in1;
    c[out_idx::<4, FLIP>(1, stride)] =
        (((2482 - 4096) * in0 - 1321 * in2 - (3803 - 4096) * in3 + (3344 - 4096) * in1 + 2048)
            >> 12)
            + in0
            - in3
            + in1;
    c[out_idx::<4, FLIP>(2, stride)] = (209 * (in0 - in2 + in3) + 128) >> 8;
    c[out_idx::<4, FLIP>(3, stride)] =
        (((3803 - 4096) * in0 + (2482 - 4096) * in2 - 1321 * in3 - (3344 - 4096) * in1 + 2048)
            >> 12)
            + in0
            + in2
            - in1;
}

fn inv_adst8_1d<const FLIP: bool>(c: &mut [i32], stride: usize, min: i32, max: i32) {
    assert!(stride > 0);
    let in0 = c[0];
    let in1 = c[stride];
    let in2 = c[2 * stride];
    let in3 = c[3 * stride];
    let in4 = c[4 * stride];
    let in5 = c[5 * stride];
    let in6 = c[6 * stride];
    let in7 = c[7 * stride];
    let t0a = (((4076 - 4096) * in7 + 401 * in0 + 2048) >> 12) + in7;
    let t1a = ((401 * in7 - (4076 - 4096) * in0 + 2048) >> 12) - in0;
    let t2a = (((3612 - 4096) * in5 + 1931 * in2 + 2048) >> 12) + in5;
    let t3a = ((1931 * in5 - (3612 - 4096) * in2 + 2048) >> 12) - in2;
    let mut t4a = (1299 * in3 + 1583 * in4 + 1024) >> 11;
    let mut t5a = (1583 * in3 - 1299 * in4 + 1024) >> 11;
    let mut t6a = ((1189 * in1 + (3920 - 4096) * in6 + 2048) >> 12) + in6;
    let mut t7a = (((3920 - 4096) * in1 - 1189 * in6 + 2048) >> 12) + in1;
    let t0 = iclip(t0a + t4a, min, max);
    let t1 = iclip(t1a + t5a, min, max);
    let mut t2 = iclip(t2a + t6a, min, max);
    let mut t3 = iclip(t3a + t7a, min, max);
    let t4 = iclip(t0a - t4a, min, max);
    let t5 = iclip(t1a - t5a, min, max);
    let mut t6 = iclip(t2a - t6a, min, max);
    let mut t7 = iclip(t3a - t7a, min, max);
    t4a = (((3784 - 4096) * t4 + 1567 * t5 + 2048) >> 12) + t4;
    t5a = ((1567 * t4 - (3784 - 4096) * t5 + 2048) >> 12) - t5;
    t6a = (((3784 - 4096) * t7 - 1567 * t6 + 2048) >> 12) + t7;
    t7a = ((1567 * t7 + (3784 - 4096) * t6 + 2048) >> 12) + t6;
    c[out_idx::<8, FLIP>(0, stride)] = iclip(t0 + t2, min, max);
    c[out_idx::<8, FLIP>(7, stride)] = -iclip(t1 + t3, min, max);
    t2 = iclip(t0 - t2, min, max);
    t3 = iclip(t1 - t3, min, max);
    c[out_idx::<8, FLIP>(1, stride)] = -iclip(t4a + t6a, min, max);
    c[out_idx::<8, FLIP>(6, stride)] = iclip(t5a + t7a, min, max);
    t6 = iclip(t4a - t6a, min, max);
    t7 = iclip(t5a - t7a, min, max);
    c[out_idx::<8, FLIP>(3, stride)] = -(((t2 + t3) * 181 + 128) >> 8);
    c[out_idx::<8, FLIP>(4, stride)] = ((t2 - t3) * 181 + 128) >> 8;
    c[out_idx::<8, FLIP>(2, stride)] = ((t6 + t7) * 181 + 128) >> 8;
    c[out_idx::<8, FLIP>(5, stride)] = -(((t6 - t7) * 181 + 128) >> 8);
}

fn inv_adst16_1d<const FLIP: bool>(c: &mut [i32], stride: usize, min: i32, max: i32) {
    assert!(stride > 0);
    let in0 = c[0];
    let in1 = c[stride];
    let in2 = c[2 * stride];
    let in3 = c[3 * stride];
    let in4 = c[4 * stride];
    let in5 = c[5 * stride];
    let in6 = c[6 * stride];
    let in7 = c[7 * stride];
    let in8 = c[8 * stride];
    let in9 = c[9 * stride];
    let in10 = c[10 * stride];
    let in11 = c[11 * stride];
    let in12 = c[12 * stride];
    let in13 = c[13 * stride];
    let in14 = c[14 * stride];
    let in15 = c[15 * stride];
    let mut t0 = ((in15 * (4091 - 4096) + in0 * 201 + 2048) >> 12) + in15;
    let mut t1 = ((in15 * 201 - in0 * (4091 - 4096) + 2048) >> 12) - in0;
    let mut t2 = ((in13 * (3973 - 4096) + in2 * 995 + 2048) >> 12) + in13;
    let mut t3 = ((in13 * 995 - in2 * (3973 - 4096) + 2048) >> 12) - in2;
    let mut t4 = ((in11 * (3703 - 4096) + in4 * 1751 + 2048) >> 12) + in11;
    let mut t5 = ((in11 * 1751 - in4 * (3703 - 4096) + 2048) >> 12) - in4;
    let mut t6 = (in9 * 1645 + in6 * 1220 + 1024) >> 11;
    let mut t7 = (in9 * 1220 - in6 * 1645 + 1024) >> 11;
    let mut t8 = ((in7 * 2751 + in8 * (3035 - 4096) + 2048) >> 12) + in8;
    let mut t9 = ((in7 * (3035 - 4096) - in8 * 2751 + 2048) >> 12) + in7;
    let mut t10 = ((in5 * 2106 + in10 * (3513 - 4096) + 2048) >> 12) + in10;
    let mut t11 = ((in5 * (3513 - 4096) - in10 * 2106 + 2048) >> 12) + in5;
    let mut t12 = ((in3 * 1380 + in12 * (3857 - 4096) + 2048) >> 12) + in12;
    let mut t13 = ((in3 * (3857 - 4096) - in12 * 1380 + 2048) >> 12) + in3;
    let mut t14 = ((in1 * 601 + in14 * (4052 - 4096) + 2048) >> 12) + in14;
    let mut t15 = ((in1 * (4052 - 4096) - in14 * 601 + 2048) >> 12) + in1;
    let t0a = iclip(t0 + t8, min, max);
    let t1a = iclip(t1 + t9, min, max);
    let mut t2a = iclip(t2 + t10, min, max);
    let mut t3a = iclip(t3 + t11, min, max);
    let mut t4a = iclip(t4 + t12, min, max);
    let mut t5a = iclip(t5 + t13, min, max);
    let mut t6a = iclip(t6 + t14, min, max);
    let mut t7a = iclip(t7 + t15, min, max);
    let mut t8a = iclip(t0 - t8, min, max);
    let mut t9a = iclip(t1 - t9, min, max);
    let mut t10a = iclip(t2 - t10, min, max);
    let mut t11a = iclip(t3 - t11, min, max);
    let mut t12a = iclip(t4 - t12, min, max);
    let mut t13a = iclip(t5 - t13, min, max);
    let mut t14a = iclip(t6 - t14, min, max);
    let mut t15a = iclip(t7 - t15, min, max);
    t8 = ((t8a * (4017 - 4096) + t9a * 799 + 2048) >> 12) + t8a;
    t9 = ((t8a * 799 - t9a * (4017 - 4096) + 2048) >> 12) - t9a;
    t10 = ((t10a * 2276 + t11a * (3406 - 4096) + 2048) >> 12) + t11a;
    t11 = ((t10a * (3406 - 4096) - t11a * 2276 + 2048) >> 12) + t10a;
    t12 = ((t13a * (4017 - 4096) - t12a * 799 + 2048) >> 12) + t13a;
    t13 = ((t13a * 799 + t12a * (4017 - 4096) + 2048) >> 12) + t12a;
    t14 = ((t15a * 2276 - t14a * (3406 - 4096) + 2048) >> 12) - t14a;
    t15 = ((t15a * (3406 - 4096) + t14a * 2276 + 2048) >> 12) + t15a;
    t0 = iclip(t0a + t4a, min, max);
    t1 = iclip(t1a + t5a, min, max);
    t2 = iclip(t2a + t6a, min, max);
    t3 = iclip(t3a + t7a, min, max);
    t4 = iclip(t0a - t4a, min, max);
    t5 = iclip(t1a - t5a, min, max);
    t6 = iclip(t2a - t6a, min, max);
    t7 = iclip(t3a - t7a, min, max);
    t8a = iclip(t8 + t12, min, max);
    t9a = iclip(t9 + t13, min, max);
    t10a = iclip(t10 + t14, min, max);
    t11a = iclip(t11 + t15, min, max);
    t12a = iclip(t8 - t12, min, max);
    t13a = iclip(t9 - t13, min, max);
    t14a = iclip(t10 - t14, min, max);
    t15a = iclip(t11 - t15, min, max);
    t4a = ((t4 * (3784 - 4096) + t5 * 1567 + 2048) >> 12) + t4;
    t5a = ((t4 * 1567 - t5 * (3784 - 4096) + 2048) >> 12) - t5;
    t6a = ((t7 * (3784 - 4096) - t6 * 1567 + 2048) >> 12) + t7;
    t7a = ((t7 * 1567 + t6 * (3784 - 4096) + 2048) >> 12) + t6;
    t12 = ((t12a * (3784 - 4096) + t13a * 1567 + 2048) >> 12) + t12a;
    t13 = ((t12a * 1567 - t13a * (3784 - 4096) + 2048) >> 12) - t13a;
    t14 = ((t15a * (3784 - 4096) - t14a * 1567 + 2048) >> 12) + t15a;
    t15 = ((t15a * 1567 + t14a * (3784 - 4096) + 2048) >> 12) + t14a;
    c[out_idx::<16, FLIP>(0, stride)] = iclip(t0 + t2, min, max);
    c[out_idx::<16, FLIP>(15, stride)] = -iclip(t1 + t3, min, max);
    t2a = iclip(t0 - t2, min, max);
    t3a = iclip(t1 - t3, min, max);
    c[out_idx::<16, FLIP>(3, stride)] = -iclip(t4a + t6a, min, max);
    c[out_idx::<16, FLIP>(12, stride)] = iclip(t5a + t7a, min, max);
    t6 = iclip(t4a - t6a, min, max);
    t7 = iclip(t5a - t7a, min, max);
    c[out_idx::<16, FLIP>(1, stride)] = -iclip(t8a + t10a, min, max);
    c[out_idx::<16, FLIP>(14, stride)] = iclip(t9a + t11a, min, max);
    t10 = iclip(t8a - t10a, min, max);
    t11 = iclip(t9a - t11a, min, max);
    c[out_idx::<16, FLIP>(2, stride)] = iclip(t12 + t14, min, max);
    c[out_idx::<16, FLIP>(13, stride)] = -iclip(t13 + t15, min, max);
    t14a = iclip(t12 - t14, min, max);
    t15a = iclip(t13 - t15, min, max);
    c[out_idx::<16, FLIP>(7, stride)] = -(((t2a + t3a) * 181 + 128) >> 8);
    c[out_idx::<16, FLIP>(8, stride)] = ((t2a - t3a) * 181 + 128) >> 8;
    c[out_idx::<16, FLIP>(4, stride)] = ((t6 + t7) * 181 + 128) >> 8;
    c[out_idx::<16, FLIP>(11, stride)] = -(((t6 - t7) * 181 + 128) >> 8);
    c[out_idx::<16, FLIP>(6, stride)] = ((t10 + t11) * 181 + 128) >> 8;
    c[out_idx::<16, FLIP>(9, stride)] = -(((t10 - t11) * 181 + 128) >> 8);
    c[out_idx::<16, FLIP>(5, stride)] = -(((t14a + t15a) * 181 + 128) >> 8);
    c[out_idx::<16, FLIP>(10, stride)] = ((t14a - t15a) * 181 + 128) >> 8;
}

fn inv_identity4_1d(c: &mut [i32], stride: usize) {
    assert!(stride > 0);
    for i in 0..4 {
        let v = c[i * stride];
        c[i * stride] = v + ((v * 1697 + 2048) >> 12);
    }
}

fn inv_identity8_1d(c: &mut [i32], stride: usize) {
    assert!(stride > 0);
    for i in 0..8 {
        c[i * stride] *= 2;
    }
}

fn inv_identity16_1d(c: &mut [i32], stride: usize) {
    assert!(stride > 0);
    for i in 0..16 {
        let v = c[i * stride];
        c[i * stride] = 2 * v + ((v * 1697 + 1024) >> 11);
    }
}

fn inv_identity32_1d(c: &mut [i32], stride: usize) {
    assert!(stride > 0);
    for i in 0..32 {
        c[i * stride] *= 4;
    }
}

fn inv_wht4_1d(c: &mut [i32], stride: usize) {
    assert!(stride > 0);
    let in0 = c[0];
    let in1 = c[stride];
    let in2 = c[2 * stride];
    let in3 = c[3 * stride];
    let t0 = in0 + in1;
    let t2 = in2 - in3;
    let t4 = (t0 - t2) >> 1;
    let t3 = t4 - in3;
    let t1 = t4 - in1;
    c[0] = t0 - t3;
    c[stride] = t3;
    c[2 * stride] = t1;
    c[3 * stride] = t2 + t1;
}

#[inline(always)]
fn run_1d(log_size: usize, kind: Tx1d, c: &mut [i32], stride: usize, min: i32, max: i32) {
    match (log_size, kind) {
        (0, Tx1d::Dct) => inv_dct4_1d_internal(c, stride, min, max, false),
        (0, Tx1d::Adst) => inv_adst4_1d::<false>(c, stride),
        (0, Tx1d::Identity) => inv_identity4_1d(c, stride),
        (0, Tx1d::FlipAdst) => inv_adst4_1d::<true>(c, stride),
        (1, Tx1d::Dct) => inv_dct8_1d_internal(c, stride, min, max, false),
        (1, Tx1d::Adst) => inv_adst8_1d::<false>(c, stride, min, max),
        (1, Tx1d::Identity) => inv_identity8_1d(c, stride),
        (1, Tx1d::FlipAdst) => inv_adst8_1d::<true>(c, stride, min, max),
        (2, Tx1d::Dct) => inv_dct16_1d_internal(c, stride, min, max, false),
        (2, Tx1d::Adst) => inv_adst16_1d::<false>(c, stride, min, max),
        (2, Tx1d::Identity) => inv_identity16_1d(c, stride),
        (2, Tx1d::FlipAdst) => inv_adst16_1d::<true>(c, stride, min, max),
        (3, Tx1d::Dct) => inv_dct32_1d_internal(c, stride, min, max, false),
        (3, Tx1d::Identity) => inv_identity32_1d(c, stride),
        (4, Tx1d::Dct) => inv_dct64_1d(c, stride, min, max),
        _ => unreachable!("unsupported 1D inverse transform size {log_size}"),
    }
}

/// Core 2D inverse transform and residual addition into `dst`, using `tmp`
/// (`tmp.len() >= w * h`) as zero-initialized scratch storage.
#[inline(always)]
fn inv_txfm_add_with_tmp<P: Pixel, C: Coef>(
    tmp: &mut [i32],
    dst: &mut impl DstRowsMut<P>,
    coeff: &mut [C],
    eob: i32,
    tx: usize,
    shift: u8,
    txtp: usize,
    bitdepth_max: i32,
) {
    let t_dim = &dav1d_txfm_dimensions[tx];
    let w = 4 * usize::from(t_dim.w);
    let h = 4 * usize::from(t_dim.h);
    let sw = w.min(32);
    let sh = h.min(32);
    let is_rect2 = w * 2 == h || h * 2 == w;
    let rnd: i32 = (1 << shift) >> 1;

    let [first_1d, second_1d] = TX1D_TYPES[txtp];
    let (row_clip_min, col_clip_min) = P::clip_mins(bitdepth_max);
    let row_clip_max = !row_clip_min;
    let col_clip_max = !col_clip_min;

    let last_nonzero_col = if second_1d == Tx1d::Identity && first_1d != Tx1d::Identity {
        (sh - 1).min(eob as usize)
    } else if first_1d == Tx1d::Identity && second_1d != Tx1d::Identity {
        (eob as usize) >> (usize::from(t_dim.lw) + 2)
    } else {
        usize::from(dav1d_last_nonzero_col_from_eob[tx][eob as usize])
    };
    assert!(last_nonzero_col < sh);

    let lw = usize::from(t_dim.lw);
    let lh = usize::from(t_dim.lh);

    for y in 0..=last_nonzero_col {
        let row = &mut tmp[y * w..(y + 1) * w];
        if is_rect2 {
            for x in 0..sw {
                row[x] = (coeff[y + x * sh].to_i32() * 181 + 128) >> 8;
            }
        } else {
            for x in 0..sw {
                row[x] = coeff[y + x * sh].to_i32();
            }
        }
        run_1d(lw, first_1d, row, 1, row_clip_min, row_clip_max);
    }

    coeff[..sw * sh].fill(C::ZERO);

    for v in &mut tmp[..w * sh] {
        *v = iclip((*v + rnd) >> shift, col_clip_min, col_clip_max);
    }

    for x in 0..w {
        run_1d(lh, second_1d, &mut tmp[x..], w, col_clip_min, col_clip_max);
    }

    for y in 0..h {
        let dst_row = &mut dst.row_mut(y)[..w];
        let tmp_row = &tmp[y * w..(y + 1) * w];
        for (px, &val) in dst_row.iter_mut().zip(tmp_row) {
            let cur: i32 = (*px).into();
            *px = P::from_int(iclip(cur + ((val + 8) >> 4), 0, bitdepth_max));
        }
    }
}

/// 2D inverse transform and residual addition into `dst`.
///
/// `txtp` is the DSP-table `TxfmType` (`0..16`, i.e., `DCT_DCT..=H_FLIPADST`).
/// Zeroes the used portion of `coeff`, matching upstream `itx_tmpl.c`.
pub fn inv_txfm_add<P: Pixel, C: Coef>(
    dst: &mut impl DstRowsMut<P>,
    coeff: &mut [C],
    eob: i32,
    tx: usize,
    shift: u8,
    txtp: usize,
    bitdepth_max: i32,
) {
    let t_dim = &dav1d_txfm_dimensions[tx];
    let w = 4 * usize::from(t_dim.w);
    let h = 4 * usize::from(t_dim.h);
    assert!((4..=64).contains(&w));
    assert!((4..=64).contains(&h));
    assert!(eob >= 0);

    let has_dconly = i32::from(txtp == DCT_DCT as usize);
    let is_rect2 = w * 2 == h || h * 2 == w;
    let rnd: i32 = (1 << shift) >> 1;

    if eob < has_dconly {
        let mut dc = coeff[0].to_i32();
        coeff[0] = C::ZERO;
        if is_rect2 {
            dc = (dc * 181 + 128) >> 8;
        }
        dc = (dc * 181 + 128) >> 8;
        dc = (dc + rnd) >> shift;
        dc = (dc * 181 + 128 + 2048) >> 12;
        for y in 0..h {
            let row = &mut dst.row_mut(y)[..w];
            for px in row.iter_mut() {
                let cur: i32 = (*px).into();
                *px = P::from_int(iclip(cur + dc, 0, bitdepth_max));
            }
        }
        return;
    }

    // Size the stack scratch buffer to the transform area so small blocks
    // (such as 4x4) do not zero 16 KiB on every call.
    match w * h {
        16 => {
            let mut tmp = [0i32; 16];
            inv_txfm_add_with_tmp(&mut tmp, dst, coeff, eob, tx, shift, txtp, bitdepth_max);
        }
        32 => {
            let mut tmp = [0i32; 32];
            inv_txfm_add_with_tmp(&mut tmp, dst, coeff, eob, tx, shift, txtp, bitdepth_max);
        }
        64 => {
            let mut tmp = [0i32; 64];
            inv_txfm_add_with_tmp(&mut tmp, dst, coeff, eob, tx, shift, txtp, bitdepth_max);
        }
        128 => {
            let mut tmp = [0i32; 128];
            inv_txfm_add_with_tmp(&mut tmp, dst, coeff, eob, tx, shift, txtp, bitdepth_max);
        }
        256 => {
            let mut tmp = [0i32; 256];
            inv_txfm_add_with_tmp(&mut tmp, dst, coeff, eob, tx, shift, txtp, bitdepth_max);
        }
        512 => {
            let mut tmp = [0i32; 512];
            inv_txfm_add_with_tmp(&mut tmp, dst, coeff, eob, tx, shift, txtp, bitdepth_max);
        }
        1024 => {
            let mut tmp = [0i32; 1024];
            inv_txfm_add_with_tmp(&mut tmp, dst, coeff, eob, tx, shift, txtp, bitdepth_max);
        }
        2048 => {
            let mut tmp = [0i32; 2048];
            inv_txfm_add_with_tmp(&mut tmp, dst, coeff, eob, tx, shift, txtp, bitdepth_max);
        }
        _ => {
            let mut tmp = [0i32; 4096];
            inv_txfm_add_with_tmp(&mut tmp, dst, coeff, eob, tx, shift, txtp, bitdepth_max);
        }
    }
}

/// 4x4 lossless Walsh-Hadamard inverse transform and residual addition.
///
/// Zeroes all 16 coefficients in `coeff`, matching upstream `itx_tmpl.c`.
pub fn inv_txfm_add_wht_wht_4x4<P: Pixel, C: Coef>(
    dst: &mut impl DstRowsMut<P>,
    coeff: &mut [C],
    bitdepth_max: i32,
) {
    let mut tmp = [0i32; 16];
    for y in 0..4 {
        let row = &mut tmp[y * 4..(y + 1) * 4];
        for x in 0..4 {
            row[x] = coeff[y + x * 4].to_i32() >> 2;
        }
        inv_wht4_1d(row, 1);
    }
    coeff[..16].fill(C::ZERO);
    for x in 0..4 {
        inv_wht4_1d(&mut tmp[x..], 4);
    }
    for y in 0..4 {
        let dst_row = &mut dst.row_mut(y)[..4];
        let tmp_row = &tmp[y * 4..(y + 1) * 4];
        for (px, &val) in dst_row.iter_mut().zip(tmp_row) {
            let cur: i32 = (*px).into();
            *px = P::from_int(iclip(cur + val, 0, bitdepth_max));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct VecRows<P> {
        buf: Vec<P>,
        origin: isize,
        stride: isize,
        width: usize,
        height: usize,
    }

    impl<P: Copy> VecRows<P> {
        fn new(init: &[P], width: usize, height: usize, stride: isize) -> Self {
            let abs_stride = stride.unsigned_abs();
            assert!(abs_stride >= width);
            let mut buf = vec![init[0]; abs_stride * height];
            let origin = if stride >= 0 {
                0
            } else {
                ((height - 1) * abs_stride) as isize
            };
            for y in 0..height {
                let start = (origin + y as isize * stride) as usize;
                buf[start..start + width].copy_from_slice(&init[y * width..(y + 1) * width]);
            }
            Self {
                buf,
                origin,
                stride,
                width,
                height,
            }
        }

        fn to_vec(&self) -> Vec<P> {
            let mut out = Vec::with_capacity(self.width * self.height);
            for y in 0..self.height {
                let start = (self.origin + y as isize * self.stride) as usize;
                out.extend_from_slice(&self.buf[start..start + self.width]);
            }
            out
        }
    }

    impl<P> DstRowsMut<P> for VecRows<P> {
        fn row_mut(&mut self, y: usize) -> &mut [P] {
            let start = (self.origin + y as isize * self.stride) as usize;
            &mut self.buf[start..start + self.width]
        }
    }

    #[test]
    fn negative_stride_matches_positive_stride_for_itx_and_wht() {
        let pixels8: Vec<u8> = (0..16).map(|i| (i * 15 + 7) as u8).collect();
        let coeff8: [i16; 16] = [
            120, -40, 15, 8, -32, 22, -9, 4, 18, -11, 6, -3, 5, -2, 1, -1,
        ];

        for txtp in 0..16usize {
            let mut pos = VecRows::new(&pixels8, 4, 4, 8);
            let mut neg = VecRows::new(&pixels8, 4, 4, -8);
            let mut c_pos = coeff8;
            let mut c_neg = coeff8;
            inv_txfm_add(&mut pos, &mut c_pos, 15, 0, 0, txtp, 255);
            inv_txfm_add(&mut neg, &mut c_neg, 15, 0, 0, txtp, 255);
            assert_eq!(pos.to_vec(), neg.to_vec(), "txtp {txtp}");
            assert_eq!(c_pos, [0; 16]);
            assert_eq!(c_neg, [0; 16]);
        }

        // DC-only fast path zeroes only coeff[0] and matches across positive/negative stride.
        let mut pos_dc = VecRows::new(&pixels8, 4, 4, 8);
        let mut neg_dc = VecRows::new(&pixels8, 4, 4, -8);
        let mut c_pos = coeff8;
        let mut c_neg = coeff8;
        inv_txfm_add(&mut pos_dc, &mut c_pos, 0, 0, 0, DCT_DCT as usize, 255);
        inv_txfm_add(&mut neg_dc, &mut c_neg, 0, 0, 0, DCT_DCT as usize, 255);
        assert_eq!(pos_dc.to_vec(), neg_dc.to_vec());
        assert_eq!(c_pos[0], 0);
        assert_eq!(c_pos[1..], coeff8[1..]);

        // WHT 4x4 10-bit positive vs negative stride.
        let pixels16: Vec<u16> = (0..16).map(|i| (i * 60 + 13) as u16).collect();
        let coeff16: [i32; 16] = [
            400, -120, 48, 24, -88, 60, -28, 12, 44, -32, 16, -8, 12, -4, 4, -4,
        ];
        let mut w_pos = VecRows::new(&pixels16, 4, 4, 8);
        let mut w_neg = VecRows::new(&pixels16, 4, 4, -8);
        let mut cw_pos = coeff16;
        let mut cw_neg = coeff16;
        inv_txfm_add_wht_wht_4x4(&mut w_pos, &mut cw_pos, 1023);
        inv_txfm_add_wht_wht_4x4(&mut w_neg, &mut cw_neg, 1023);
        assert_eq!(w_pos.to_vec(), w_neg.to_vec());
        assert_eq!(cw_pos, [0; 16]);
        assert_eq!(cw_neg, [0; 16]);
    }
}
