/*
 * Copyright (c) 2023, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Shared safe NEON load/store/transpose helpers and 1D transform dispatch
// tables used by the ARM64 NEON encoder kernels under `simd/av1/encoder/arm/`.
#![forbid(unsafe_code)]
#![allow(dead_code)]

use core::arch::aarch64::*;
use core::mem::MaybeUninit;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Txfm1dKind {
    Dct,
    Adst,
    Idtx,
}

pub(crate) const COL_TXFM_KIND: [Option<Txfm1dKind>; 16] = [
    Some(Txfm1dKind::Dct),  // DCT_DCT
    Some(Txfm1dKind::Adst), // ADST_DCT
    Some(Txfm1dKind::Dct),  // DCT_ADST
    Some(Txfm1dKind::Adst), // ADST_ADST
    Some(Txfm1dKind::Adst), // FLIPADST_DCT
    Some(Txfm1dKind::Dct),  // DCT_FLIPADST
    Some(Txfm1dKind::Adst), // FLIPADST_FLIPADST
    Some(Txfm1dKind::Adst), // ADST_FLIPADST
    Some(Txfm1dKind::Adst), // FLIPADST_ADST
    Some(Txfm1dKind::Idtx), // IDTX
    Some(Txfm1dKind::Dct),  // V_DCT
    Some(Txfm1dKind::Idtx), // H_DCT
    Some(Txfm1dKind::Adst), // V_ADST
    Some(Txfm1dKind::Idtx), // H_ADST
    Some(Txfm1dKind::Adst), // V_FLIPADST
    Some(Txfm1dKind::Idtx), // H_FLIPADST
];

pub(crate) const ROW_TXFM_KIND: [Option<Txfm1dKind>; 16] = [
    Some(Txfm1dKind::Dct),  // DCT_DCT
    Some(Txfm1dKind::Dct),  // ADST_DCT
    Some(Txfm1dKind::Adst), // DCT_ADST
    Some(Txfm1dKind::Adst), // ADST_ADST
    Some(Txfm1dKind::Dct),  // FLIPADST_DCT
    Some(Txfm1dKind::Adst), // DCT_FLIPADST
    Some(Txfm1dKind::Adst), // FLIPADST_FLIPADST
    Some(Txfm1dKind::Adst), // ADST_FLIPADST
    Some(Txfm1dKind::Adst), // FLIPADST_ADST
    Some(Txfm1dKind::Idtx), // IDTX
    Some(Txfm1dKind::Idtx), // V_DCT
    Some(Txfm1dKind::Dct),  // H_DCT
    Some(Txfm1dKind::Idtx), // V_ADST
    Some(Txfm1dKind::Adst), // H_ADST
    Some(Txfm1dKind::Idtx), // V_FLIPADST
    Some(Txfm1dKind::Adst), // H_FLIPADST
];

pub(crate) const COL_LBD_TXFM32_KIND: [Option<Txfm1dKind>; 16] = [
    Some(Txfm1dKind::Dct), // DCT_DCT
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(Txfm1dKind::Idtx), // IDTX
    Some(Txfm1dKind::Dct),  // V_DCT
    Some(Txfm1dKind::Idtx), // H_DCT
    None,
    None,
    None,
    None,
];

pub(crate) const ROW_LBD_TXFM32_KIND: [Option<Txfm1dKind>; 16] = [
    Some(Txfm1dKind::Dct), // DCT_DCT
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(Txfm1dKind::Idtx), // IDTX
    Some(Txfm1dKind::Idtx), // V_DCT
    Some(Txfm1dKind::Dct),  // H_DCT
    None,
    None,
    None,
    None,
];

pub(crate) const HIGHBD_TXFM32_KIND: [Option<Txfm1dKind>; 16] = [
    Some(Txfm1dKind::Dct), // DCT_DCT
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(Txfm1dKind::Idtx), // IDTX
    None,
    None,
    None,
    None,
    None,
    None,
];

#[inline(always)]
pub(crate) fn array_ref<T, const N: usize>(s: &[T], offset: usize) -> &[T; N] {
    s[offset..offset + N].try_into().unwrap()
}

#[inline(always)]
pub(crate) fn array_mut<T, const N: usize>(s: &mut [T], offset: usize) -> &mut [T; N] {
    (&mut s[offset..offset + N]).try_into().unwrap()
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn zero_s16x4() -> int16x4_t {
    vdup_n_s16(0)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn zero_s16x8() -> int16x8_t {
    vdupq_n_s16(0)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn zero_s32x4() -> int32x4_t {
    vdupq_n_s32(0)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_s16x4(s: &[i16; 4]) -> int16x4_t {
    let b = (s[0] as u16 as u64)
        | ((s[1] as u16 as u64) << 16)
        | ((s[2] as u16 as u64) << 32)
        | ((s[3] as u16 as u64) << 48);
    vreinterpret_s16_u64(vcreate_u64(b))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_s16x8(s: &[i16; 8]) -> int16x8_t {
    let v = vdupq_n_s16(s[0]);
    let v = vsetq_lane_s16::<1>(s[1], v);
    let v = vsetq_lane_s16::<2>(s[2], v);
    let v = vsetq_lane_s16::<3>(s[3], v);
    let v = vsetq_lane_s16::<4>(s[4], v);
    let v = vsetq_lane_s16::<5>(s[5], v);
    let v = vsetq_lane_s16::<6>(s[6], v);
    vsetq_lane_s16::<7>(s[7], v)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_s16x8_u64(s: &[i16; 8]) -> int16x8_t {
    let lo = (s[0] as u16 as u64)
        | ((s[1] as u16 as u64) << 16)
        | ((s[2] as u16 as u64) << 32)
        | ((s[3] as u16 as u64) << 48);
    let hi = (s[4] as u16 as u64)
        | ((s[5] as u16 as u64) << 16)
        | ((s[6] as u16 as u64) << 32)
        | ((s[7] as u16 as u64) << 48);
    vreinterpretq_s16_u64(vcombine_u64(vcreate_u64(lo), vcreate_u64(hi)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_s32x2(s: &[i32; 2]) -> int32x2_t {
    let b = (s[0] as u32 as u64) | ((s[1] as u32 as u64) << 32);
    vreinterpret_s32_u64(vcreate_u64(b))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_s32x4(s: &[i32; 4]) -> int32x4_t {
    let v = vdupq_n_s32(s[0]);
    let v = vsetq_lane_s32::<1>(s[1], v);
    let v = vsetq_lane_s32::<2>(s[2], v);
    vsetq_lane_s32::<3>(s[3], v)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_tran_low_s16q(s: &[i32; 8]) -> int16x8_t {
    let (lo, hi) = s.split_first_chunk::<4>().unwrap();
    let hi: &[i32; 4] = hi.try_into().unwrap();
    vcombine_s16(vmovn_s32(load_s32x4(lo)), vmovn_s32(load_s32x4(hi)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_u8x8(s: &[u8; 8]) -> uint8x8_t {
    vreinterpret_u8_u64(vcreate_u64(u64::from_ne_bytes(*s)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_u8x16(s: &[u8; 16]) -> uint8x16_t {
    let v = vdupq_n_u8(s[0]);
    let v = vsetq_lane_u8::<1>(s[1], v);
    let v = vsetq_lane_u8::<2>(s[2], v);
    let v = vsetq_lane_u8::<3>(s[3], v);
    let v = vsetq_lane_u8::<4>(s[4], v);
    let v = vsetq_lane_u8::<5>(s[5], v);
    let v = vsetq_lane_u8::<6>(s[6], v);
    let v = vsetq_lane_u8::<7>(s[7], v);
    let v = vsetq_lane_u8::<8>(s[8], v);
    let v = vsetq_lane_u8::<9>(s[9], v);
    let v = vsetq_lane_u8::<10>(s[10], v);
    let v = vsetq_lane_u8::<11>(s[11], v);
    let v = vsetq_lane_u8::<12>(s[12], v);
    let v = vsetq_lane_u8::<13>(s[13], v);
    let v = vsetq_lane_u8::<14>(s[14], v);
    vsetq_lane_u8::<15>(s[15], v)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_f32x4(s: &[f32; 4]) -> float32x4_t {
    let v = vdupq_n_f32(s[0]);
    let v = vsetq_lane_f32::<1>(s[1], v);
    let v = vsetq_lane_f32::<2>(s[2], v);
    vsetq_lane_f32::<3>(s[3], v)
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn store_s16x8(dst: &mut [MaybeUninit<i16>; 8], v: int16x8_t) {
    dst[0].write(vgetq_lane_s16::<0>(v));
    dst[1].write(vgetq_lane_s16::<1>(v));
    dst[2].write(vgetq_lane_s16::<2>(v));
    dst[3].write(vgetq_lane_s16::<3>(v));
    dst[4].write(vgetq_lane_s16::<4>(v));
    dst[5].write(vgetq_lane_s16::<5>(v));
    dst[6].write(vgetq_lane_s16::<6>(v));
    dst[7].write(vgetq_lane_s16::<7>(v));
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn store_s32x4(dst: &mut [MaybeUninit<i32>; 4], v: int32x4_t) {
    dst[0].write(vgetq_lane_s32::<0>(v));
    dst[1].write(vgetq_lane_s32::<1>(v));
    dst[2].write(vgetq_lane_s32::<2>(v));
    dst[3].write(vgetq_lane_s32::<3>(v));
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn store_s16q_to_tran_low_uninit(dst: &mut [MaybeUninit<i32>; 8], a: int16x8_t) {
    let (lo, hi) = dst.split_first_chunk_mut::<4>().unwrap();
    let hi: &mut [MaybeUninit<i32>; 4] = hi.try_into().unwrap();
    store_s32x4(lo, vmovl_s16(vget_low_s16(a)));
    store_s32x4(hi, vmovl_s16(vget_high_s16(a)));
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn store_u8x16(dst: &mut [MaybeUninit<u8>; 16], v: uint8x16_t) {
    dst[0].write(vgetq_lane_u8::<0>(v));
    dst[1].write(vgetq_lane_u8::<1>(v));
    dst[2].write(vgetq_lane_u8::<2>(v));
    dst[3].write(vgetq_lane_u8::<3>(v));
    dst[4].write(vgetq_lane_u8::<4>(v));
    dst[5].write(vgetq_lane_u8::<5>(v));
    dst[6].write(vgetq_lane_u8::<6>(v));
    dst[7].write(vgetq_lane_u8::<7>(v));
    dst[8].write(vgetq_lane_u8::<8>(v));
    dst[9].write(vgetq_lane_u8::<9>(v));
    dst[10].write(vgetq_lane_u8::<10>(v));
    dst[11].write(vgetq_lane_u8::<11>(v));
    dst[12].write(vgetq_lane_u8::<12>(v));
    dst[13].write(vgetq_lane_u8::<13>(v));
    dst[14].write(vgetq_lane_u8::<14>(v));
    dst[15].write(vgetq_lane_u8::<15>(v));
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn store_f32x4(dst: &mut [MaybeUninit<f32>; 4], v: float32x4_t) {
    dst[0].write(vgetq_lane_f32::<0>(v));
    dst[1].write(vgetq_lane_f32::<1>(v));
    dst[2].write(vgetq_lane_f32::<2>(v));
    dst[3].write(vgetq_lane_f32::<3>(v));
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn transpose_s16_4x4(in_: &[int16x4_t; 4], out: &mut [int16x4_t; 4]) {
    let b0 = vtrn_s16(in_[0], in_[1]);
    let b1 = vtrn_s16(in_[2], in_[3]);
    let c0 = vtrn_s32(vreinterpret_s32_s16(b0.0), vreinterpret_s32_s16(b1.0));
    let c1 = vtrn_s32(vreinterpret_s32_s16(b0.1), vreinterpret_s32_s16(b1.1));
    out[0] = vreinterpret_s16_s32(c0.0);
    out[1] = vreinterpret_s16_s32(c1.0);
    out[2] = vreinterpret_s16_s32(c0.1);
    out[3] = vreinterpret_s16_s32(c1.1);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn transpose_s16_4x4_in_place(buf: &mut [int16x4_t; 4]) {
    let b0 = vtrn_s16(buf[0], buf[1]);
    let b1 = vtrn_s16(buf[2], buf[3]);
    let c0 = vtrn_s32(vreinterpret_s32_s16(b0.0), vreinterpret_s32_s16(b1.0));
    let c1 = vtrn_s32(vreinterpret_s32_s16(b0.1), vreinterpret_s32_s16(b1.1));
    buf[0] = vreinterpret_s16_s32(c0.0);
    buf[1] = vreinterpret_s16_s32(c1.0);
    buf[2] = vreinterpret_s16_s32(c0.1);
    buf[3] = vreinterpret_s16_s32(c1.1);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn transpose_s16_4x8(in_: &[int16x4_t; 8], out: &mut [int16x8_t; 4]) {
    let z = vdup_n_s16(0);
    let a0 = vzip1q_s16(vcombine_s16(in_[0], z), vcombine_s16(in_[1], z));
    let a1 = vzip1q_s16(vcombine_s16(in_[2], z), vcombine_s16(in_[3], z));
    let a2 = vzip1q_s16(vcombine_s16(in_[4], z), vcombine_s16(in_[5], z));
    let a3 = vzip1q_s16(vcombine_s16(in_[6], z), vcombine_s16(in_[7], z));
    let b02 = vzipq_s32(vreinterpretq_s32_s16(a0), vreinterpretq_s32_s16(a1));
    let b13 = vzipq_s32(vreinterpretq_s32_s16(a2), vreinterpretq_s32_s16(a3));
    out[0] = vreinterpretq_s16_s64(vzip1q_s64(
        vreinterpretq_s64_s32(b02.0),
        vreinterpretq_s64_s32(b13.0),
    ));
    out[1] = vreinterpretq_s16_s64(vzip2q_s64(
        vreinterpretq_s64_s32(b02.0),
        vreinterpretq_s64_s32(b13.0),
    ));
    out[2] = vreinterpretq_s16_s64(vzip1q_s64(
        vreinterpretq_s64_s32(b02.1),
        vreinterpretq_s64_s32(b13.1),
    ));
    out[3] = vreinterpretq_s16_s64(vzip2q_s64(
        vreinterpretq_s64_s32(b02.1),
        vreinterpretq_s64_s32(b13.1),
    ));
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn transpose_s16_8x4(in_: &[int16x8_t; 4], out: &mut [int16x4_t; 8]) {
    let b0 = vtrnq_s16(in_[0], in_[1]);
    let b1 = vtrnq_s16(in_[2], in_[3]);
    let c0 = vtrnq_u32(vreinterpretq_u32_s16(b0.0), vreinterpretq_u32_s16(b1.0));
    let c1 = vtrnq_u32(vreinterpretq_u32_s16(b0.1), vreinterpretq_u32_s16(b1.1));
    out[0] = vget_low_s16(vreinterpretq_s16_u32(c0.0));
    out[1] = vget_low_s16(vreinterpretq_s16_u32(c1.0));
    out[2] = vget_low_s16(vreinterpretq_s16_u32(c0.1));
    out[3] = vget_low_s16(vreinterpretq_s16_u32(c1.1));
    out[4] = vget_high_s16(vreinterpretq_s16_u32(c0.0));
    out[5] = vget_high_s16(vreinterpretq_s16_u32(c1.0));
    out[6] = vget_high_s16(vreinterpretq_s16_u32(c0.1));
    out[7] = vget_high_s16(vreinterpretq_s16_u32(c1.1));
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn transpose_s16_8x8(a: &[int16x8_t; 8], out: &mut [int16x8_t; 8]) {
    let b0 = vtrnq_s16(a[0], a[1]);
    let b1 = vtrnq_s16(a[2], a[3]);
    let b2 = vtrnq_s16(a[4], a[5]);
    let b3 = vtrnq_s16(a[6], a[7]);

    let c0 = vtrnq_s32(vreinterpretq_s32_s16(b0.0), vreinterpretq_s32_s16(b1.0));
    let c1 = vtrnq_s32(vreinterpretq_s32_s16(b0.1), vreinterpretq_s32_s16(b1.1));
    let c2 = vtrnq_s32(vreinterpretq_s32_s16(b2.0), vreinterpretq_s32_s16(b3.0));
    let c3 = vtrnq_s32(vreinterpretq_s32_s16(b2.1), vreinterpretq_s32_s16(b3.1));

    out[0] = vreinterpretq_s16_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(c0.0),
        vreinterpretq_s64_s32(c2.0),
    ));
    out[1] = vreinterpretq_s16_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(c1.0),
        vreinterpretq_s64_s32(c3.0),
    ));
    out[2] = vreinterpretq_s16_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(c0.1),
        vreinterpretq_s64_s32(c2.1),
    ));
    out[3] = vreinterpretq_s16_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(c1.1),
        vreinterpretq_s64_s32(c3.1),
    ));
    out[4] = vreinterpretq_s16_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(c0.0),
        vreinterpretq_s64_s32(c2.0),
    ));
    out[5] = vreinterpretq_s16_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(c1.0),
        vreinterpretq_s64_s32(c3.0),
    ));
    out[6] = vreinterpretq_s16_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(c0.1),
        vreinterpretq_s64_s32(c2.1),
    ));
    out[7] = vreinterpretq_s16_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(c1.1),
        vreinterpretq_s64_s32(c3.1),
    ));
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn transpose_s16_8x8_in_place(buf: &mut [int16x8_t; 8]) {
    let mut tmp = [buf[0]; 8];
    transpose_s16_8x8(buf, &mut tmp);
    *buf = tmp;
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn transpose_s32_4x4(in_: &[int32x4_t; 4], out: &mut [int32x4_t; 4]) {
    let b0 = vtrnq_s32(in_[0], in_[1]);
    let b1 = vtrnq_s32(in_[2], in_[3]);
    out[0] = vreinterpretq_s32_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(b0.0),
        vreinterpretq_s64_s32(b1.0),
    ));
    out[1] = vreinterpretq_s32_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(b0.1),
        vreinterpretq_s64_s32(b1.1),
    ));
    out[2] = vreinterpretq_s32_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(b0.0),
        vreinterpretq_s64_s32(b1.0),
    ));
    out[3] = vreinterpretq_s32_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(b0.1),
        vreinterpretq_s64_s32(b1.1),
    ));
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn transpose_s32_4x4_in_place(buf: &mut [int32x4_t; 4]) {
    let b0 = vtrnq_s32(buf[0], buf[1]);
    let b1 = vtrnq_s32(buf[2], buf[3]);
    buf[0] = vreinterpretq_s32_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(b0.0),
        vreinterpretq_s64_s32(b1.0),
    ));
    buf[1] = vreinterpretq_s32_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(b0.1),
        vreinterpretq_s64_s32(b1.1),
    ));
    buf[2] = vreinterpretq_s32_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(b0.0),
        vreinterpretq_s64_s32(b1.0),
    ));
    buf[3] = vreinterpretq_s32_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(b0.1),
        vreinterpretq_s64_s32(b1.1),
    ));
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn transpose_s32_4nx4n<const W: usize, const H: usize, const N: usize>(
    in_: &[int32x4_t; N],
    out: &mut [int32x4_t; N],
) {
    let h = H >> 2;
    let w = W >> 2;
    for j in 0..w {
        for i in 0..h {
            let src_off = j * H + i * 4;
            let dst_off = i * W + j * 4;
            transpose_s32_4x4(array_ref(in_, src_off), array_mut(out, dst_off));
        }
    }
}
