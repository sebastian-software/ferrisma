/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/av1/encoder/arm/encodetxb_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original; only the AOM_ARCH_AARCH64 branches are retained. C locals that the
// original leaves uninitialized start zeroed here.
#![allow(unused_mut, unused_parens, unused_variables, unused_braces, clippy::all)]

use crate::av1::common::common_data::{tx_size_high, tx_size_wide};
use crate::av1::common::txb_common::{get_txb_bhl, get_txb_high, get_txb_wide};
use crate::simd::av1__encoder__arm__txfm_neon::{
    array_ref, load_s32x4, load_tran_low_s16q, load_u8x16, store_u8x16,
};
use crate::types::tran_low_t;
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

// av1/common/enums.h and av1/common/entropy.h
type TX_SIZE = u8;
type TX_CLASS = u8;
const TX_PAD_HOR: i32 = 4;
const TX_PAD_BOTTOM: i32 = 4;
const TX_PAD_END: i32 = 16;
const SIG_COEF_CONTEXTS_2D: u8 = 26;
const TX_CLASS_2D: TX_CLASS = 0;
const TX_CLASS_HORIZ: TX_CLASS = 1;

#[repr(C, align(16))]
struct Aligned16<T>(T);

#[inline]
#[target_feature(enable = "neon")]
fn txb_init_levels_neon_impl(
    coeff: &[tran_low_t],
    width: usize,
    height: usize,
    levels: &mut [MaybeUninit<u8>],
) {
    let stride: usize = height + TX_PAD_HOR as usize;
    levels[stride * width..stride * width + TX_PAD_BOTTOM as usize * stride + TX_PAD_END as usize]
        .fill(MaybeUninit::new(0));

    let zeros: int32x4_t = vdupq_n_s32(0);
    if height == 4 {
        let (coeff_chunks, _) = coeff.as_chunks::<8>();
        let (level_chunks, _) = levels[..width * 8].as_chunks_mut::<16>();
        for (c, dst) in coeff_chunks.iter().zip(level_chunks.iter_mut()) {
            let (c_lo, c_hi) = c.split_first_chunk::<4>().unwrap();
            let c_hi: &[i32; 4] = c_hi.try_into().unwrap();
            let coeffA: int32x4_t = load_s32x4(c_lo);
            let coeffB: int32x4_t = load_s32x4(c_hi);
            let coeffAB: int16x8_t = vcombine_s16(vqmovn_s32(coeffA), vqmovn_s32(coeffB));
            let absAB: int16x8_t = vqabsq_s16(coeffAB);
            let absABs: int8x8_t = vqmovn_s16(absAB);
            let absAB8: int8x16_t = vcombine_s8(absABs, vreinterpret_s8_s32(vget_low_s32(zeros)));
            let lsAB: uint8x16_t =
                vreinterpretq_u8_s32(vzip1q_s32(vreinterpretq_s32_s8(absAB8), zeros));
            store_u8x16(dst, lsAB);
        }
    } else if height == 8 {
        let (coeff_chunks, _) = coeff.as_chunks::<8>();
        let (level_rows, _) = levels[..width * 12].as_chunks_mut::<12>();
        for (c, row) in coeff_chunks.iter().zip(level_rows.iter_mut()) {
            let coeffAB: int16x8_t = load_tran_low_s16q(c);
            let absAB: int16x8_t = vqabsq_s16(coeffAB);
            let absAB8: uint8x8_t = vreinterpret_u8_s8(vqmovn_s16(absAB));
            let (dst, pad) = row.split_first_chunk_mut::<8>().unwrap();
            let b = vget_lane_u64::<0>(vreinterpret_u64_u8(absAB8)).to_ne_bytes();
            for i in 0..8 {
                dst[i].write(b[i]);
            }
            pad.fill(MaybeUninit::new(0));
        }
    } else if height == 16 {
        let (coeff_chunks, _) = coeff.as_chunks::<16>();
        let (level_rows, _) = levels[..width * 20].as_chunks_mut::<20>();
        for (c, row) in coeff_chunks.iter().zip(level_rows.iter_mut()) {
            let (c0, c1) = c.split_first_chunk::<8>().unwrap();
            let c1: &[i32; 8] = c1.try_into().unwrap();
            let coeffAB: int16x8_t = load_tran_low_s16q(c0);
            let coeffCD: int16x8_t = load_tran_low_s16q(c1);
            let absAB: int16x8_t = vqabsq_s16(coeffAB);
            let absCD: int16x8_t = vqabsq_s16(coeffCD);
            let absABCD: uint8x16_t =
                vreinterpretq_u8_s8(vcombine_s8(vqmovn_s16(absAB), vqmovn_s16(absCD)));
            let (dst, pad) = row.split_first_chunk_mut::<16>().unwrap();
            store_u8x16(dst, absABCD);
            pad.fill(MaybeUninit::new(0));
        }
    } else {
        // height == 32 (stride == 36)
        let (coeff_rows, _) = coeff.as_chunks::<32>();
        let (level_rows, _) = levels[..width * 36].as_chunks_mut::<36>();
        for (crow, lrow) in coeff_rows.iter().zip(level_rows.iter_mut()) {
            let (c_chunks, _) = crow.as_chunks::<16>();
            let (l_chunks, pad) = lrow.as_chunks_mut::<16>();
            for (c, dst) in c_chunks.iter().zip(l_chunks.iter_mut()) {
                let (c0, c1) = c.split_first_chunk::<8>().unwrap();
                let c1: &[i32; 8] = c1.try_into().unwrap();
                let coeffAB: int16x8_t = load_tran_low_s16q(c0);
                let coeffCD: int16x8_t = load_tran_low_s16q(c1);
                let absAB: int16x8_t = vqabsq_s16(coeffAB);
                let absCD: int16x8_t = vqabsq_s16(coeffCD);
                let absABCD: uint8x16_t =
                    vreinterpretq_u8_s8(vcombine_s8(vqmovn_s16(absAB), vqmovn_s16(absCD)));
                store_u8x16(dst, absABCD);
            }
            pad.fill(MaybeUninit::new(0));
        }
    }
}

// SAFETY: caller guarantees `width >= 4` and `height >= 4` are valid transform
// block dimensions (`height` is 4, 8, 16, or 32; `width` is a multiple of 2
// when `height == 4`), `coeff` points to `width * height` readable `tran_low_t`
// elements, and `levels` points to `(width + TX_PAD_BOTTOM) * (height +
// TX_PAD_HOR) + TX_PAD_END` writable (possibly uninitialized) `u8` elements
// not overlapping `coeff`.
pub unsafe extern "C-unwind" fn av1_txb_init_levels_neon(
    coeff: *const tran_low_t,
    width: i32,
    height: i32,
    levels: *mut u8,
) {
    let w = width as usize;
    let h = height as usize;
    let stride = h + TX_PAD_HOR as usize;
    let total_levels = (w + TX_PAD_BOTTOM as usize) * stride + TX_PAD_END as usize;
    let coeff_slice = core::slice::from_raw_parts(coeff, w * h);
    let levels_slice =
        core::slice::from_raw_parts_mut(levels.cast::<MaybeUninit<u8>>(), total_levels);
    txb_init_levels_neon_impl(coeff_slice, w, h, levels_slice);
}

// get_4_nz_map_contexts_2d coefficients:
static c_4_po_2d: Aligned16<[[u8; 16]; 2]> = Aligned16([
    [0, 1, 6, 6, 1, 6, 6, 21, 6, 6, 21, 21, 6, 21, 21, 21],
    [0, 16, 16, 16, 16, 16, 16, 16, 6, 6, 21, 21, 6, 21, 21, 21],
]);

// get_4_nz_map_contexts_hor coefficients:
const SIG_COEF_CONTEXTS_2D_X4_051010: u32 = SIG_COEF_CONTEXTS_2D as u32
    + ((SIG_COEF_CONTEXTS_2D as u32 + 5) << 8)
    + ((SIG_COEF_CONTEXTS_2D as u32 + 10) << 16)
    + ((SIG_COEF_CONTEXTS_2D as u32 + 10) << 24);

const S: u8 = SIG_COEF_CONTEXTS_2D;

// get_4_nz_map_contexts_ver coefficients:
static c_4_po_hor: Aligned16<[u8; 16]> = Aligned16([
    S + 0, S + 0, S + 0, S + 0, S + 5, S + 5, S + 5, S + 5, S + 10, S + 10, S + 10, S + 10,
    S + 10, S + 10, S + 10, S + 10,
]);

// get_8_coeff_contexts_2d coefficients:
// if (width == 8)
static c_8_po_2d_8: Aligned16<[[u8; 16]; 2]> = Aligned16([
    [0, 1, 6, 6, 21, 21, 21, 21, 1, 6, 6, 21, 21, 21, 21, 21],
    [6, 6, 21, 21, 21, 21, 21, 21, 6, 21, 21, 21, 21, 21, 21, 21],
]);
// if (width < 8)
static c_8_po_2d_l: Aligned16<[[u8; 16]; 2]> = Aligned16([
    [0, 11, 6, 6, 21, 21, 21, 21, 11, 11, 6, 21, 21, 21, 21, 21],
    [11, 11, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21],
]);

// if (width > 8)
static c_8_po_2d_g: Aligned16<[[u8; 16]; 2]> = Aligned16([
    [0, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16],
    [6, 6, 21, 21, 21, 21, 21, 21, 6, 21, 21, 21, 21, 21, 21, 21],
]);

// get_4_nz_map_contexts_ver coefficients:
static c_8_po_ver: Aligned16<[u8; 16]> = Aligned16([
    S + 0, S + 5, S + 10, S + 10, S + 10, S + 10, S + 10, S + 10, S + 0, S + 5, S + 10, S + 10,
    S + 10, S + 10, S + 10, S + 10,
]);

// get_16n_coeff_contexts_2d coefficients:
// real_width == real_height
static c_16_po_2d_e: Aligned16<[[u8; 16]; 4]> = Aligned16([
    [0, 1, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21],
    [1, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21],
    [6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21],
    [6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21],
]);

// real_width < real_height
static c_16_po_2d_g: Aligned16<[[u8; 16]; 3]> = Aligned16([
    [0, 11, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21],
    [11, 11, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21],
    [11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21],
]);

// real_width > real_height
static c_16_po_2d_l: Aligned16<[[u8; 16]; 3]> = Aligned16([
    [16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16],
    [6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21],
    [6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21],
]);

// get_16n_coeff_contexts_hor coefficients:
static c_16_po_ver: Aligned16<[u8; 16]> = Aligned16([
    S + 0, S + 5, S + 10, S + 10, S + 10, S + 10, S + 10, S + 10, S + 10, S + 10, S + 10, S + 10,
    S + 10, S + 10, S + 10, S + 10,
]);

// end of coefficients declaration area

#[inline]
#[target_feature(enable = "neon")]
fn load_8bit_4x4_from_win<const OFF: usize>(win: &[u8; 64]) -> uint8x16_t {
    const STRIDE: usize = 8;
    let w0 = u32::from_ne_bytes(*array_ref::<u8, 4>(win, OFF));
    let w1 = u32::from_ne_bytes(*array_ref::<u8, 4>(win, OFF + STRIDE));
    let w2 = u32::from_ne_bytes(*array_ref::<u8, 4>(win, OFF + 2 * STRIDE));
    let w3 = u32::from_ne_bytes(*array_ref::<u8, 4>(win, OFF + 3 * STRIDE));
    let v = vdupq_n_u32(w0);
    let v = vsetq_lane_u32::<1>(w1, v);
    let v = vsetq_lane_u32::<2>(w2, v);
    let v = vsetq_lane_u32::<3>(w3, v);
    vreinterpretq_u8_u32(v)
}

#[inline]
#[target_feature(enable = "neon")]
fn load_8bit_8x2_from_win<const OFF: usize>(win: &[u8; 68]) -> uint8x16_t {
    const STRIDE: usize = 12;
    let lo = vcreate_u64(u64::from_ne_bytes(*array_ref::<u8, 8>(win, OFF)));
    let hi = vcreate_u64(u64::from_ne_bytes(*array_ref::<u8, 8>(win, OFF + STRIDE)));
    vreinterpretq_u8_u64(vcombine_u64(lo, hi))
}

#[inline]
#[target_feature(enable = "neon")]
fn load_levels_4x4x5<const O0: usize, const O1: usize, const O2: usize>(
    win: &[u8; 64],
) -> [uint8x16_t; 5] {
    [
        load_8bit_4x4_from_win::<1>(win),
        load_8bit_4x4_from_win::<8>(win),
        load_8bit_4x4_from_win::<O0>(win),
        load_8bit_4x4_from_win::<O1>(win),
        load_8bit_4x4_from_win::<O2>(win),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn load_levels_8x2x5<const O0: usize, const O1: usize, const O2: usize>(
    win: &[u8; 68],
) -> [uint8x16_t; 5] {
    [
        load_8bit_8x2_from_win::<1>(win),
        load_8bit_8x2_from_win::<12>(win),
        load_8bit_8x2_from_win::<O0>(win),
        load_8bit_8x2_from_win::<O1>(win),
        load_8bit_8x2_from_win::<O2>(win),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn load_levels_16x1x5<
    const STRIDE: usize,
    const O0: usize,
    const O1: usize,
    const O2: usize,
    const WIN: usize,
>(
    win: &[u8; WIN],
) -> [uint8x16_t; 5] {
    [
        load_u8x16(array_ref(win, 1)),
        load_u8x16(array_ref(win, STRIDE)),
        load_u8x16(array_ref(win, O0)),
        load_u8x16(array_ref(win, O1)),
        load_u8x16(array_ref(win, O2)),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn get_coeff_contexts_kernel(mut level: [uint8x16_t; 5]) -> uint8x16_t {
    let const_3: uint8x16_t = vdupq_n_u8(3);
    let const_4: uint8x16_t = vdupq_n_u8(4);
    let mut count = vminq_u8(level[0], const_3);
    level[1] = vminq_u8(level[1], const_3);
    level[2] = vminq_u8(level[2], const_3);
    level[3] = vminq_u8(level[3], const_3);
    level[4] = vminq_u8(level[4], const_3);
    count = vaddq_u8(count, level[1]);
    count = vaddq_u8(count, level[2]);
    count = vaddq_u8(count, level[3]);
    count = vaddq_u8(count, level[4]);
    count = vrshrq_n_u8::<1>(count);
    vminq_u8(count, const_4)
}

#[inline]
#[target_feature(enable = "neon")]
fn get_4_nz_map_contexts_2d(
    levels: &[u8],
    width: usize,
    coeff_contexts: &mut [MaybeUninit<u8>],
) {
    let pos_to_offset_large: uint8x16_t = vdupq_n_u8(21);
    let mut pos_to_offset: uint8x16_t = if width == 4 {
        load_u8x16(&c_4_po_2d.0[0])
    } else {
        load_u8x16(&c_4_po_2d.0[1])
    };
    debug_assert!(width % 4 == 0);
    let (cc_chunks, _) = coeff_contexts.as_chunks_mut::<16>();
    let mut lv = 0usize;
    for dst in cc_chunks {
        let win: &[u8; 64] = array_ref(levels, lv);
        let level = load_levels_4x4x5::<2, 9, 16>(win);
        let count = vaddq_u8(get_coeff_contexts_kernel(level), pos_to_offset);
        store_u8x16(dst, count);
        pos_to_offset = pos_to_offset_large;
        lv += 32;
    }
    coeff_contexts[0].write(0);
}

#[inline]
#[target_feature(enable = "neon")]
fn get_4_nz_map_contexts_ver(
    levels: &[u8],
    width: usize,
    coeff_contexts: &mut [MaybeUninit<u8>],
) {
    let pos_to_offset: uint8x16_t =
        vreinterpretq_u8_u32(vdupq_n_u32(SIG_COEF_CONTEXTS_2D_X4_051010));
    debug_assert!(width % 4 == 0);
    let (cc_chunks, _) = coeff_contexts.as_chunks_mut::<16>();
    let mut lv = 0usize;
    for dst in cc_chunks {
        let win: &[u8; 64] = array_ref(levels, lv);
        let level = load_levels_4x4x5::<2, 3, 4>(win);
        let count = vaddq_u8(get_coeff_contexts_kernel(level), pos_to_offset);
        store_u8x16(dst, count);
        lv += 32;
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn get_4_nz_map_contexts_hor(
    levels: &[u8],
    width: usize,
    coeff_contexts: &mut [MaybeUninit<u8>],
) {
    let pos_to_offset_large: uint8x16_t = vdupq_n_u8(SIG_COEF_CONTEXTS_2D + 10);
    let mut pos_to_offset: uint8x16_t = load_u8x16(&c_4_po_hor.0);
    debug_assert!(width % 4 == 0);
    let (cc_chunks, _) = coeff_contexts.as_chunks_mut::<16>();
    let mut lv = 0usize;
    for dst in cc_chunks {
        let win: &[u8; 64] = array_ref(levels, lv);
        let level = load_levels_4x4x5::<16, 24, 32>(win);
        let count = vaddq_u8(get_coeff_contexts_kernel(level), pos_to_offset);
        store_u8x16(dst, count);
        pos_to_offset = pos_to_offset_large;
        lv += 32;
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn get_8_coeff_contexts_2d(
    levels: &[u8],
    width: usize,
    coeff_contexts: &mut [MaybeUninit<u8>],
) {
    debug_assert!(width % 2 == 0);
    let mut pos_to_offset: [uint8x16_t; 3] = if width == 8 {
        [
            load_u8x16(&c_8_po_2d_8.0[0]),
            load_u8x16(&c_8_po_2d_8.0[1]),
            vdupq_n_u8(21),
        ]
    } else if width < 8 {
        [
            load_u8x16(&c_8_po_2d_l.0[0]),
            load_u8x16(&c_8_po_2d_l.0[1]),
            vdupq_n_u8(21),
        ]
    } else {
        [
            load_u8x16(&c_8_po_2d_g.0[0]),
            load_u8x16(&c_8_po_2d_g.0[1]),
            vdupq_n_u8(21),
        ]
    };
    let (cc_chunks, _) = coeff_contexts.as_chunks_mut::<16>();
    let mut lv = 0usize;
    for dst in cc_chunks {
        let win: &[u8; 68] = array_ref(levels, lv);
        let level = load_levels_8x2x5::<2, 13, 24>(win);
        let count = vaddq_u8(get_coeff_contexts_kernel(level), pos_to_offset[0]);
        store_u8x16(dst, count);
        pos_to_offset[0] = pos_to_offset[1];
        pos_to_offset[1] = pos_to_offset[2];
        lv += 24;
    }
    coeff_contexts[0].write(0);
}

#[inline]
#[target_feature(enable = "neon")]
fn get_8_coeff_contexts_ver(
    levels: &[u8],
    width: usize,
    coeff_contexts: &mut [MaybeUninit<u8>],
) {
    let pos_to_offset: uint8x16_t = load_u8x16(&c_8_po_ver.0);
    debug_assert!(width % 2 == 0);
    let (cc_chunks, _) = coeff_contexts.as_chunks_mut::<16>();
    let mut lv = 0usize;
    for dst in cc_chunks {
        let win: &[u8; 68] = array_ref(levels, lv);
        let level = load_levels_8x2x5::<2, 3, 4>(win);
        let count = vaddq_u8(get_coeff_contexts_kernel(level), pos_to_offset);
        store_u8x16(dst, count);
        lv += 24;
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn get_8_coeff_contexts_hor(
    levels: &[u8],
    width: usize,
    coeff_contexts: &mut [MaybeUninit<u8>],
) {
    let pos_to_offset_large: uint8x16_t = vdupq_n_u8(SIG_COEF_CONTEXTS_2D + 10);
    let mut pos_to_offset: uint8x16_t = vcombine_u8(
        vdup_n_u8(SIG_COEF_CONTEXTS_2D + 0),
        vdup_n_u8(SIG_COEF_CONTEXTS_2D + 5),
    );
    debug_assert!(width % 2 == 0);
    let (cc_chunks, _) = coeff_contexts.as_chunks_mut::<16>();
    let mut lv = 0usize;
    for dst in cc_chunks {
        let win: &[u8; 68] = array_ref(levels, lv);
        let level = load_levels_8x2x5::<24, 36, 48>(win);
        let count = vaddq_u8(get_coeff_contexts_kernel(level), pos_to_offset);
        store_u8x16(dst, count);
        pos_to_offset = pos_to_offset_large;
        lv += 24;
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn get_16n_coeff_contexts_2d<
    const HEIGHT: usize,
    const STRIDE: usize,
    const O0: usize,
    const O1: usize,
    const O2: usize,
    const WIN: usize,
>(
    levels: &[u8],
    real_width: i32,
    real_height: i32,
    width: usize,
    coeff_contexts: &mut [MaybeUninit<u8>],
) {
    let v21 = vdupq_n_u8(21);
    let (mut pos_to_offset, mut pos_to_offset_large) = if real_width == real_height {
        (
            [
                load_u8x16(&c_16_po_2d_e.0[0]),
                load_u8x16(&c_16_po_2d_e.0[1]),
                load_u8x16(&c_16_po_2d_e.0[2]),
                load_u8x16(&c_16_po_2d_e.0[3]),
                v21,
            ],
            [v21, v21, v21],
        )
    } else if real_width < real_height {
        let p2 = load_u8x16(&c_16_po_2d_g.0[2]);
        (
            [
                load_u8x16(&c_16_po_2d_g.0[0]),
                load_u8x16(&c_16_po_2d_g.0[1]),
                p2,
                p2,
                p2,
            ],
            [v21, v21, v21],
        )
    } else {
        let p0 = load_u8x16(&c_16_po_2d_l.0[0]);
        let v16 = vdupq_n_u8(16);
        (
            [
                p0,
                p0,
                load_u8x16(&c_16_po_2d_l.0[1]),
                load_u8x16(&c_16_po_2d_l.0[2]),
                v21,
            ],
            [v16, v16, v21],
        )
    };
    let (cc_chunks, _) = coeff_contexts.as_chunks_mut::<16>();
    let mut lv = 0usize;
    let mut cc_idx = 0usize;
    for _ in 0..width {
        for _ in 0..(HEIGHT / 16) {
            let win: &[u8; WIN] = array_ref(levels, lv);
            let level = load_levels_16x1x5::<STRIDE, O0, O1, O2, WIN>(win);
            let count = vaddq_u8(get_coeff_contexts_kernel(level), pos_to_offset[0]);
            store_u8x16(&mut cc_chunks[cc_idx], count);
            lv += 16;
            cc_idx += 1;
            pos_to_offset[0] = pos_to_offset_large[0];
        }
        pos_to_offset[0] = pos_to_offset[1];
        pos_to_offset[1] = pos_to_offset[2];
        pos_to_offset[2] = pos_to_offset[3];
        pos_to_offset[3] = pos_to_offset[4];
        pos_to_offset_large[0] = pos_to_offset_large[1];
        pos_to_offset_large[1] = pos_to_offset_large[2];
        lv += TX_PAD_HOR as usize;
    }
    coeff_contexts[0].write(0);
}

#[inline]
#[target_feature(enable = "neon")]
fn get_16n_coeff_contexts_ver<
    const HEIGHT: usize,
    const STRIDE: usize,
    const O0: usize,
    const O1: usize,
    const O2: usize,
    const WIN: usize,
>(
    levels: &[u8],
    width: usize,
    coeff_contexts: &mut [MaybeUninit<u8>],
) {
    let pos_to_offset_large: uint8x16_t = vdupq_n_u8(SIG_COEF_CONTEXTS_2D + 10);
    let (cc_chunks, _) = coeff_contexts.as_chunks_mut::<16>();
    let mut lv = 0usize;
    let mut cc_idx = 0usize;
    for _ in 0..width {
        let mut pos_to_offset: uint8x16_t = load_u8x16(&c_16_po_ver.0);
        for _ in 0..(HEIGHT / 16) {
            let win: &[u8; WIN] = array_ref(levels, lv);
            let level = load_levels_16x1x5::<STRIDE, O0, O1, O2, WIN>(win);
            let count = vaddq_u8(get_coeff_contexts_kernel(level), pos_to_offset);
            store_u8x16(&mut cc_chunks[cc_idx], count);
            pos_to_offset = pos_to_offset_large;
            lv += 16;
            cc_idx += 1;
        }
        lv += TX_PAD_HOR as usize;
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn get_16n_coeff_contexts_hor<
    const HEIGHT: usize,
    const STRIDE: usize,
    const O0: usize,
    const O1: usize,
    const O2: usize,
    const WIN: usize,
>(
    levels: &[u8],
    width: usize,
    coeff_contexts: &mut [MaybeUninit<u8>],
) {
    let mut pos_to_offset: [uint8x16_t; 3] = [
        vdupq_n_u8(SIG_COEF_CONTEXTS_2D + 0),
        vdupq_n_u8(SIG_COEF_CONTEXTS_2D + 5),
        vdupq_n_u8(SIG_COEF_CONTEXTS_2D + 10),
    ];
    let (cc_chunks, _) = coeff_contexts.as_chunks_mut::<16>();
    let mut lv = 0usize;
    let mut cc_idx = 0usize;
    for _ in 0..width {
        for _ in 0..(HEIGHT / 16) {
            let win: &[u8; WIN] = array_ref(levels, lv);
            let level = load_levels_16x1x5::<STRIDE, O0, O1, O2, WIN>(win);
            let count = vaddq_u8(get_coeff_contexts_kernel(level), pos_to_offset[0]);
            store_u8x16(&mut cc_chunks[cc_idx], count);
            lv += 16;
            cc_idx += 1;
        }
        pos_to_offset[0] = pos_to_offset[1];
        pos_to_offset[1] = pos_to_offset[2];
        lv += TX_PAD_HOR as usize;
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn get_nz_map_contexts_neon_impl(
    levels: &[u8],
    last_pos: usize,
    last_idx: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    width: usize,
    height: usize,
    coefficients: &mut [MaybeUninit<u8>],
) {
    let real_width: i32 = tx_size_wide[tx_size as usize];
    let real_height: i32 = tx_size_high[tx_size as usize];

    if tx_class == TX_CLASS_2D {
        if height == 4 {
            get_4_nz_map_contexts_2d(levels, width, coefficients);
        } else if height == 8 {
            get_8_coeff_contexts_2d(levels, width, coefficients);
        } else if height == 16 {
            get_16n_coeff_contexts_2d::<16, 20, 2, 21, 40, 56>(
                levels,
                real_width,
                real_height,
                width,
                coefficients,
            );
        } else {
            get_16n_coeff_contexts_2d::<32, 36, 2, 37, 72, 88>(
                levels,
                real_width,
                real_height,
                width,
                coefficients,
            );
        }
    } else if tx_class == TX_CLASS_HORIZ {
        if height == 4 {
            get_4_nz_map_contexts_hor(levels, width, coefficients);
        } else if height == 8 {
            get_8_coeff_contexts_hor(levels, width, coefficients);
        } else if height == 16 {
            get_16n_coeff_contexts_hor::<16, 20, 40, 60, 80, 96>(levels, width, coefficients);
        } else {
            get_16n_coeff_contexts_hor::<32, 36, 72, 108, 144, 160>(levels, width, coefficients);
        }
    } else {
        // TX_CLASS_VERT
        if height == 4 {
            get_4_nz_map_contexts_ver(levels, width, coefficients);
        } else if height == 8 {
            get_8_coeff_contexts_ver(levels, width, coefficients);
        } else if height == 16 {
            get_16n_coeff_contexts_ver::<16, 20, 2, 3, 4, 36>(levels, width, coefficients);
        } else {
            get_16n_coeff_contexts_ver::<32, 36, 2, 3, 4, 52>(levels, width, coefficients);
        }
    }
    let bhl: i32 = get_txb_bhl(tx_size);
    let w_i32 = width as i32;
    let ctx = if last_idx <= (w_i32 << bhl) / 8 {
        1u8
    } else if last_idx <= (w_i32 << bhl) / 4 {
        2u8
    } else {
        3u8
    };
    coefficients[last_pos].write(ctx);
}

// Note: levels[] must be in the range [0, 127], inclusive.
// SAFETY: caller guarantees `eob >= 1`, `tx_size` is a valid `TX_SIZE`,
// `coeff_contexts` is 16-byte aligned and points to `get_txb_wide(tx_size) *
// get_txb_high(tx_size)` writable (possibly uninitialized) `i8` entries (or at
// least 1 entry when `eob == 1`) not overlapping `levels` or `scan`, and when
// `eob > 1`, `scan` is readable at `eob - 1` with `scan[eob - 1] < width *
// height` and `levels` points to a padded level buffer of `(width +
// TX_PAD_BOTTOM) * (height + TX_PAD_HOR) + TX_PAD_END` readable `u8` entries.
pub unsafe extern "C-unwind" fn av1_get_nz_map_contexts_neon(
    levels: *const u8,
    scan: *const i16,
    eob: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    coeff_contexts: *mut i8,
) {
    let last_idx: i32 = eob - 1;
    if last_idx == 0 {
        *coeff_contexts.add(0) = 0;
        return;
    }
    /* coeff_contexts must be 16 byte aligned. */
    debug_assert!(coeff_contexts as isize & 0xf == 0);
    let width = get_txb_wide(tx_size) as usize;
    let height = get_txb_high(tx_size) as usize;
    let stride = height + TX_PAD_HOR as usize;
    let levels_len = (width + TX_PAD_BOTTOM as usize) * stride + TX_PAD_END as usize;
    let levels_slice = core::slice::from_raw_parts(levels, levels_len);
    let last_pos = *scan.offset(last_idx as isize) as usize;
    let coefficients = core::slice::from_raw_parts_mut(
        coeff_contexts.cast::<MaybeUninit<u8>>(),
        width * height,
    );
    get_nz_map_contexts_neon_impl(
        levels_slice,
        last_pos,
        last_idx,
        tx_size,
        tx_class,
        width,
        height,
        coefficients,
    );
}
