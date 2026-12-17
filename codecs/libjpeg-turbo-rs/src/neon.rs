//! The Neon loads and stores of the kernels, over arrays instead of
//! pointers (ADR 0007, decision 3). Not a translation of an upstream file.
//!
//! Whole-vector loads and stores are re-exported from the shared first-party
//! `ferrisma-simd` crate (ADR 0003 amendment, #552). The lane stores remain
//! safe Rust here, writing the lanes' native-endian bytes without requiring
//! `u16` or `u64` pointer alignment.
//!
//! The module exists only with `WITH_SIMD`, on AArch64, where every target
//! enables Neon.

use core::arch::aarch64::{
    uint8x8_t, uint8x8x3_t, uint8x8x4_t, uint16x4x2_t, uint16x4x4_t, uint64x2_t, vget_lane_u8,
    vget_lane_u16, vgetq_lane_u64,
};

pub use ferrisma_simd::neon::array::{
    vld1_s16, vld1_s16_x3, vld1_u8, vld1q_s16, vld1q_u8, vld2_u8, vst1q_u8, vst2q_u8, vst3_u8,
    vst3q_u8, vst4_s16, vst4_u8, vst4q_u8,
};

/// `vst1_lane_u8`: stores lane `LANE` of `b`.
///
/// # Safety
///
/// Neon must be available, as it is on every AArch64 target.
#[target_feature(enable = "neon")]
#[inline]
pub fn vst1_lane_u8<const LANE: i32>(a: &mut u8, b: uint8x8_t) {
    *a = vget_lane_u8::<LANE>(b);
}

/// `vst1q_lane_u64` through a byte pointer: stores the 8 bytes of lane
/// `LANE` of `b`.
///
/// # Safety
///
/// Neon must be available, as it is on every AArch64 target.
#[target_feature(enable = "neon")]
#[inline]
pub fn vst1q_lane_u64<const LANE: i32>(a: &mut [u8; 8], b: uint64x2_t) {
    *a = vgetq_lane_u64::<LANE>(b).to_ne_bytes();
}

/// `vst2_lane_u16` through a byte pointer: stores lane `LANE` of each of
/// the 2 vectors of `b`, interleaved, as 4 bytes.
///
/// # Safety
///
/// Neon must be available, as it is on every AArch64 target.
#[target_feature(enable = "neon")]
#[inline]
pub fn vst2_lane_u16<const LANE: i32>(a: &mut [u8; 4], b: uint16x4x2_t) {
    let (first, second) = a.split_at_mut(2);
    first.copy_from_slice(&vget_lane_u16::<LANE>(b.0).to_ne_bytes());
    second.copy_from_slice(&vget_lane_u16::<LANE>(b.1).to_ne_bytes());
}

/// `vst3_lane_u8`: stores lane `LANE` of each of the 3 vectors of `b`,
/// interleaved.
///
/// # Safety
///
/// Neon must be available, as it is on every AArch64 target.
#[target_feature(enable = "neon")]
#[inline]
pub fn vst3_lane_u8<const LANE: i32>(a: &mut [u8; 3], b: uint8x8x3_t) {
    *a = [
        vget_lane_u8::<LANE>(b.0),
        vget_lane_u8::<LANE>(b.1),
        vget_lane_u8::<LANE>(b.2),
    ];
}

/// `vst4_lane_u16` through a byte pointer: stores lane `LANE` of each of
/// the 4 vectors of `b`, interleaved, as 8 bytes.
///
/// # Safety
///
/// Neon must be available, as it is on every AArch64 target.
#[target_feature(enable = "neon")]
#[inline]
pub fn vst4_lane_u16<const LANE: i32>(a: &mut [u8; 8], b: uint16x4x4_t) {
    let lanes = [
        vget_lane_u16::<LANE>(b.0),
        vget_lane_u16::<LANE>(b.1),
        vget_lane_u16::<LANE>(b.2),
        vget_lane_u16::<LANE>(b.3),
    ];
    for (bytes, lane) in a.as_chunks_mut::<2>().0.iter_mut().zip(lanes) {
        *bytes = lane.to_ne_bytes();
    }
}

/// `vst4_lane_u8`: stores lane `LANE` of each of the 4 vectors of `b`,
/// interleaved.
///
/// # Safety
///
/// Neon must be available, as it is on every AArch64 target.
#[target_feature(enable = "neon")]
#[inline]
pub fn vst4_lane_u8<const LANE: i32>(a: &mut [u8; 4], b: uint8x8x4_t) {
    *a = [
        vget_lane_u8::<LANE>(b.0),
        vget_lane_u8::<LANE>(b.1),
        vget_lane_u8::<LANE>(b.2),
        vget_lane_u8::<LANE>(b.3),
    ];
}
