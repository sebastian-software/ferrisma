//! PNG scanline filtering and unfiltering (ISO/IEC 15948 §9), with
//! runtime-dispatched `core::arch` SIMD kernels (`NEON` on `AArch64`;
//! `SSE2`/`SSSE3`/`AVX2` on x86-64 via `ferrisma-simd`, zero inline assembly).
//!
//! Every SIMD kernel is verified bit-identical to the scalar reference in
//! module unit tests.

#![allow(
    unsafe_code,
    reason = "ADR-0050: runtime-dispatched core::arch SIMD scanline filter/unfilter kernels"
)]

use ferrisma_simd::cpu::CpuFeatures;

use crate::error::Error;

/// Exact ISO/IEC 15948 §9.4 Paeth predictor.
#[inline]
#[must_use]
pub const fn paeth_predictor(a: u8, b: u8, c: u8) -> u8 {
    let a_i = a as i32;
    let b_i = b as i32;
    let c_i = c as i32;
    let p = a_i + b_i - c_i;
    let pa = (p - a_i).abs();
    let pb = (p - b_i).abs();
    let pc = (p - c_i).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Unfilter `cur` in place using `prev` (all zeros for the first scanline of a
/// frame or Adam7 pass) and pixel stride `bpp` (`1..=8`).
///
/// # Errors
/// Returns [`Error::Malformed`] if `filter_type > 4`.
pub fn unfilter_row(filter_type: u8, bpp: usize, prev: &[u8], cur: &mut [u8]) -> Result<(), Error> {
    debug_assert_eq!(prev.len(), cur.len());
    debug_assert!((1..=8).contains(&bpp));
    match filter_type {
        0 => Ok(()),
        1 => {
            unfilter_sub(bpp, cur);
            Ok(())
        }
        2 => {
            unfilter_up(prev, cur);
            Ok(())
        }
        3 => {
            unfilter_avg(bpp, prev, cur);
            Ok(())
        }
        4 => {
            unfilter_paeth(bpp, prev, cur);
            Ok(())
        }
        _ => Err(Error::Malformed("invalid PNG scanline filter type")),
    }
}

// ---------------------------------------------------------------------------
// Scalar reference unfilter kernels
// ---------------------------------------------------------------------------

pub(crate) fn unfilter_sub_scalar(bpp: usize, cur: &mut [u8]) {
    for i in bpp..cur.len() {
        cur[i] = cur[i].wrapping_add(cur[i - bpp]);
    }
}

pub(crate) fn unfilter_up_scalar(prev: &[u8], cur: &mut [u8]) {
    for (c, &p) in cur.iter_mut().zip(prev.iter()) {
        *c = c.wrapping_add(p);
    }
}

pub(crate) fn unfilter_avg_scalar(bpp: usize, prev: &[u8], cur: &mut [u8]) {
    let prefix = bpp.min(cur.len());
    for i in 0..prefix {
        cur[i] = cur[i].wrapping_add(prev[i] >> 1);
    }
    for i in prefix..cur.len() {
        let avg = u8::midpoint(cur[i - bpp], prev[i]);
        cur[i] = cur[i].wrapping_add(avg);
    }
}

pub(crate) fn unfilter_paeth_scalar(bpp: usize, prev: &[u8], cur: &mut [u8]) {
    let prefix = bpp.min(cur.len());
    for i in 0..prefix {
        cur[i] = cur[i].wrapping_add(prev[i]);
    }
    for i in prefix..cur.len() {
        let paeth = paeth_predictor(cur[i - bpp], prev[i], prev[i - bpp]);
        cur[i] = cur[i].wrapping_add(paeth);
    }
}

// ---------------------------------------------------------------------------
// Runtime-dispatched unfilter entry points
// ---------------------------------------------------------------------------

fn unfilter_sub(bpp: usize, cur: &mut [u8]) {
    #[cfg(target_arch = "aarch64")]
    if CpuFeatures::detect().neon && matches!(bpp, 3 | 4 | 6 | 8) && cur.len() >= bpp * 2 {
        // SAFETY: `CpuFeatures::detect().neon` verified AArch64 NEON support.
        unsafe { neon::unfilter_sub(bpp, cur) };
        return;
    }
    #[cfg(target_arch = "x86_64")]
    if CpuFeatures::detect().sse2 && matches!(bpp, 3 | 4 | 6 | 8) && cur.len() >= bpp * 2 {
        // SAFETY: `CpuFeatures::detect().sse2` verified x86-64 SSE2 support.
        unsafe { x86::unfilter_sub(bpp, cur) };
        return;
    }
    unfilter_sub_scalar(bpp, cur);
}

fn unfilter_up(prev: &[u8], cur: &mut [u8]) {
    #[cfg(target_arch = "aarch64")]
    if CpuFeatures::detect().neon && cur.len() >= 16 {
        // SAFETY: `CpuFeatures::detect().neon` verified AArch64 NEON support.
        unsafe { neon::unfilter_up(prev, cur) };
        return;
    }
    #[cfg(target_arch = "x86_64")]
    {
        let features = CpuFeatures::detect();
        if features.avx2 && cur.len() >= 32 {
            // SAFETY: `CpuFeatures::detect().avx2` verified AVX2 support.
            unsafe { x86::unfilter_up_avx2(prev, cur) };
            return;
        }
        if features.sse2 && cur.len() >= 16 {
            // SAFETY: `CpuFeatures::detect().sse2` verified SSE2 support.
            unsafe { x86::unfilter_up_sse2(prev, cur) };
            return;
        }
    }
    unfilter_up_scalar(prev, cur);
}

fn unfilter_avg(bpp: usize, prev: &[u8], cur: &mut [u8]) {
    #[cfg(target_arch = "aarch64")]
    if CpuFeatures::detect().neon && matches!(bpp, 3 | 4 | 6 | 8) && cur.len() >= bpp * 2 {
        // SAFETY: `CpuFeatures::detect().neon` verified AArch64 NEON support.
        unsafe { neon::unfilter_avg(bpp, prev, cur) };
        return;
    }
    #[cfg(target_arch = "x86_64")]
    if CpuFeatures::detect().sse2 && matches!(bpp, 3 | 4 | 6 | 8) && cur.len() >= bpp * 2 {
        // SAFETY: `CpuFeatures::detect().sse2` verified SSE2 support.
        unsafe { x86::unfilter_avg(bpp, prev, cur) };
        return;
    }
    unfilter_avg_scalar(bpp, prev, cur);
}

fn unfilter_paeth(bpp: usize, prev: &[u8], cur: &mut [u8]) {
    #[cfg(target_arch = "aarch64")]
    if CpuFeatures::detect().neon && matches!(bpp, 3 | 4 | 6 | 8) && cur.len() >= bpp * 2 {
        // SAFETY: `CpuFeatures::detect().neon` verified AArch64 NEON support.
        unsafe { neon::unfilter_paeth(bpp, prev, cur) };
        return;
    }
    #[cfg(target_arch = "x86_64")]
    if CpuFeatures::detect().ssse3 && matches!(bpp, 3 | 4 | 6 | 8) && cur.len() >= bpp * 2 {
        // SAFETY: `CpuFeatures::detect().ssse3` verified SSSE3 support.
        unsafe { x86::unfilter_paeth(bpp, prev, cur) };
        return;
    }
    unfilter_paeth_scalar(bpp, prev, cur);
}

// ---------------------------------------------------------------------------
// AArch64 NEON kernels
// ---------------------------------------------------------------------------

#[cfg(target_arch = "aarch64")]
mod neon {
    use core::arch::aarch64::{
        int16x8_t, uint8x8_t, uint8x16_t, vabsq_s16, vadd_u8, vaddq_s16, vaddq_u8, vaddvq_u32,
        vandq_u16, vbslq_s16, vcgtq_s16, vcombine_u8, vdup_n_u8, vdup_n_u32, vdup_n_u64,
        vdupq_n_u8, vdupq_n_u32, vget_high_u8, vget_lane_u32, vget_lane_u64, vget_low_u8, vhadd_u8,
        vhaddq_u8, vminq_u8, vmovn_u16, vmvnq_u16, vpadalq_u16, vpaddlq_u8, vreinterpret_u8_u32,
        vreinterpret_u8_u64, vreinterpret_u32_u8, vreinterpret_u64_u8, vreinterpretq_s16_u16,
        vreinterpretq_u16_s16, vsubl_u8, vsubq_u8,
    };
    use ferrisma_simd::neon::{vld1q_u8, vst1q_u8};

    #[target_feature(enable = "neon")]
    #[inline]
    fn load4(slice: &[u8]) -> uint8x8_t {
        let word = u32::from_ne_bytes([slice[0], slice[1], slice[2], slice[3]]);
        vreinterpret_u8_u32(vdup_n_u32(word))
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn store4(dst: &mut [u8], v: uint8x8_t) {
        let word = vget_lane_u32::<0>(vreinterpret_u32_u8(v));
        dst[..4].copy_from_slice(&word.to_ne_bytes());
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn load8(slice: &[u8]) -> uint8x8_t {
        let word = u64::from_ne_bytes([
            slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
        ]);
        vreinterpret_u8_u64(vdup_n_u64(word))
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn store8(dst: &mut [u8], v: uint8x8_t) {
        let word = vget_lane_u64::<0>(vreinterpret_u64_u8(v));
        dst[..8].copy_from_slice(&word.to_ne_bytes());
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn load3(slice: &[u8]) -> uint8x8_t {
        let word = u32::from_ne_bytes([slice[0], slice[1], slice[2], 0]);
        vreinterpret_u8_u32(vdup_n_u32(word))
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn store3(dst: &mut [u8], v: uint8x8_t) {
        let bytes = vget_lane_u32::<0>(vreinterpret_u32_u8(v)).to_ne_bytes();
        dst[0] = bytes[0];
        dst[1] = bytes[1];
        dst[2] = bytes[2];
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn load6(slice: &[u8]) -> uint8x8_t {
        let word = u64::from_ne_bytes([
            slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], 0, 0,
        ]);
        vreinterpret_u8_u64(vdup_n_u64(word))
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn store6(dst: &mut [u8], v: uint8x8_t) {
        let bytes = vget_lane_u64::<0>(vreinterpret_u64_u8(v)).to_ne_bytes();
        dst[..6].copy_from_slice(&bytes[..6]);
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn paeth_vec(a: uint8x8_t, b: uint8x8_t, c: uint8x8_t) -> uint8x8_t {
        // Exact ISO/IEC 15948 §9.4 Paeth predictor in 8x i16 lanes:
        //   pa = |b - c|
        //   pb = |a - c|
        //   pc = |(a - c) + (b - c)|
        //   if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
        let a_s = vreinterpretq_s16_u16(vsubl_u8(a, vdup_n_u8(0)));
        let b_s = vreinterpretq_s16_u16(vsubl_u8(b, vdup_n_u8(0)));
        let c_s = vreinterpretq_s16_u16(vsubl_u8(c, vdup_n_u8(0)));
        let da: int16x8_t = vreinterpretq_s16_u16(vsubl_u8(b, c)); // b - c
        let db: int16x8_t = vreinterpretq_s16_u16(vsubl_u8(a, c)); // a - c
        let dc: int16x8_t = vaddq_s16(da, db); // (a - c) + (b - c)
        let pa = vabsq_s16(da);
        let pb = vabsq_s16(db);
        let pc = vabsq_s16(dc);
        let a_beats_b = vmvnq_u16(vcgtq_s16(pa, pb));
        let a_beats_c = vmvnq_u16(vcgtq_s16(pa, pc));
        let pick_a = vandq_u16(a_beats_b, a_beats_c);
        let pick_b = vmvnq_u16(vcgtq_s16(pb, pc));
        let bc = vbslq_s16(pick_b, b_s, c_s);
        let pred = vbslq_s16(pick_a, a_s, bc);
        vmovn_u16(vreinterpretq_u16_s16(pred))
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn abs_signed_vec_u8(v: uint8x16_t) -> uint8x16_t {
        // Exact match with `abs_signed_byte(b) = b.min(b.wrapping_neg())` (including 128 -> 128).
        vminq_u8(v, vsubq_u8(vdupq_n_u8(0), v))
    }

    /// 16-wide NEON forward adaptive scanline filter (bit-identical to scalar).
    #[target_feature(enable = "neon")]
    #[allow(
        clippy::too_many_lines,
        clippy::many_single_char_names,
        reason = "PNG spec filter variables (x, a, b, c) across all five adaptive candidates"
    )]
    pub(super) fn filter_row_adaptive(
        bpp: usize,
        prev: &[u8],
        cur: &[u8],
        best_out: &mut [u8],
        scratch: &mut [u8],
    ) {
        let len = cur.len();
        let prefix = bpp.min(len);

        // Candidate 0: None.
        best_out[0] = 0;
        best_out[1..].copy_from_slice(cur);
        let mut acc = vdupq_n_u32(0);
        let mut i = 0;
        while i + 16 <= len {
            let v = abs_signed_vec_u8(vld1q_u8(&cur[i..]));
            acc = vpadalq_u16(acc, vpaddlq_u8(v));
            i += 16;
        }
        let mut best_sad = u64::from(vaddvq_u32(acc));
        while i < len {
            best_sad += super::abs_signed_byte(cur[i]);
            i += 1;
        }
        if best_sad == 0 {
            return;
        }

        // Candidate 1: Sub.
        {
            let dst = &mut scratch[1..];
            let mut sad = 0_u64;
            for j in 0..prefix {
                let v = cur[j];
                dst[j] = v;
                sad += super::abs_signed_byte(v);
            }
            let mut acc = vdupq_n_u32(0);
            let mut j = prefix;
            while j + 16 <= len {
                let x = vld1q_u8(&cur[j..]);
                let a = vld1q_u8(&cur[j - bpp..]);
                let f = vsubq_u8(x, a);
                vst1q_u8(&mut dst[j..], f);
                acc = vpadalq_u16(acc, vpaddlq_u8(abs_signed_vec_u8(f)));
                j += 16;
            }
            sad += u64::from(vaddvq_u32(acc));
            if sad < best_sad {
                while j < len {
                    let v = cur[j].wrapping_sub(cur[j - bpp]);
                    dst[j] = v;
                    sad += super::abs_signed_byte(v);
                    j += 1;
                }
            }
            if sad < best_sad {
                best_sad = sad;
                best_out[0] = 1;
                best_out[1..].copy_from_slice(dst);
                if best_sad == 0 {
                    return;
                }
            }
        }

        // Candidate 2: Up.
        {
            let dst = &mut scratch[1..];
            let mut acc = vdupq_n_u32(0);
            let mut j = 0;
            while j + 16 <= len {
                let x = vld1q_u8(&cur[j..]);
                let b = vld1q_u8(&prev[j..]);
                let f = vsubq_u8(x, b);
                vst1q_u8(&mut dst[j..], f);
                acc = vpadalq_u16(acc, vpaddlq_u8(abs_signed_vec_u8(f)));
                j += 16;
            }
            let mut sad = u64::from(vaddvq_u32(acc));
            if sad < best_sad {
                while j < len {
                    let v = cur[j].wrapping_sub(prev[j]);
                    dst[j] = v;
                    sad += super::abs_signed_byte(v);
                    j += 1;
                }
            }
            if sad < best_sad {
                best_sad = sad;
                best_out[0] = 2;
                best_out[1..].copy_from_slice(dst);
                if best_sad == 0 {
                    return;
                }
            }
        }

        // Candidate 3: Average.
        {
            let dst = &mut scratch[1..];
            let mut sad = 0_u64;
            for j in 0..prefix {
                let v = cur[j].wrapping_sub(prev[j] >> 1);
                dst[j] = v;
                sad += super::abs_signed_byte(v);
            }
            let mut acc = vdupq_n_u32(0);
            let mut j = prefix;
            while j + 16 <= len {
                let x = vld1q_u8(&cur[j..]);
                let a = vld1q_u8(&cur[j - bpp..]);
                let b = vld1q_u8(&prev[j..]);
                let f = vsubq_u8(x, vhaddq_u8(a, b));
                vst1q_u8(&mut dst[j..], f);
                acc = vpadalq_u16(acc, vpaddlq_u8(abs_signed_vec_u8(f)));
                j += 16;
            }
            sad += u64::from(vaddvq_u32(acc));
            if sad < best_sad {
                while j < len {
                    let avg = u8::midpoint(cur[j - bpp], prev[j]);
                    let v = cur[j].wrapping_sub(avg);
                    dst[j] = v;
                    sad += super::abs_signed_byte(v);
                    j += 1;
                }
            }
            if sad < best_sad {
                best_sad = sad;
                best_out[0] = 3;
                best_out[1..].copy_from_slice(dst);
                if best_sad == 0 {
                    return;
                }
            }
        }

        // Candidate 4: Paeth.
        {
            let dst = &mut scratch[1..];
            let mut sad = 0_u64;
            for j in 0..prefix {
                let v = cur[j].wrapping_sub(prev[j]);
                dst[j] = v;
                sad += super::abs_signed_byte(v);
            }
            let mut acc = vdupq_n_u32(0);
            let mut j = prefix;
            while j + 16 <= len {
                let x = vld1q_u8(&cur[j..]);
                let a = vld1q_u8(&cur[j - bpp..]);
                let b = vld1q_u8(&prev[j..]);
                let c = vld1q_u8(&prev[j - bpp..]);
                let lo = paeth_vec(vget_low_u8(a), vget_low_u8(b), vget_low_u8(c));
                let hi = paeth_vec(vget_high_u8(a), vget_high_u8(b), vget_high_u8(c));
                let f = vsubq_u8(x, vcombine_u8(lo, hi));
                vst1q_u8(&mut dst[j..], f);
                acc = vpadalq_u16(acc, vpaddlq_u8(abs_signed_vec_u8(f)));
                j += 16;
            }
            sad += u64::from(vaddvq_u32(acc));
            if sad < best_sad {
                while j < len {
                    let paeth = super::paeth_predictor(cur[j - bpp], prev[j], prev[j - bpp]);
                    let v = cur[j].wrapping_sub(paeth);
                    dst[j] = v;
                    sad += super::abs_signed_byte(v);
                    j += 1;
                }
            }
            if sad < best_sad {
                best_out[0] = 4;
                best_out[1..].copy_from_slice(dst);
            }
        }
    }

    #[target_feature(enable = "neon")]
    pub(super) fn unfilter_up(prev: &[u8], cur: &mut [u8]) {
        let len = cur.len();
        let mut i = 0;
        while i + 16 <= len {
            let p = vld1q_u8(&prev[i..]);
            let c = vld1q_u8(&cur[i..]);
            vst1q_u8(&mut cur[i..], vaddq_u8(c, p));
            i += 16;
        }
        while i < len {
            cur[i] = cur[i].wrapping_add(prev[i]);
            i += 1;
        }
    }

    #[target_feature(enable = "neon")]
    pub(super) fn unfilter_sub(bpp: usize, cur: &mut [u8]) {
        let len = cur.len();
        match bpp {
            3 => {
                let mut a = load3(cur);
                let mut i = 3;
                while i + 3 <= len {
                    let x = load3(&cur[i..]);
                    a = vadd_u8(x, a);
                    store3(&mut cur[i..], a);
                    i += 3;
                }
            }
            4 => {
                let mut a = load4(cur);
                let mut i = 4;
                while i + 4 <= len {
                    let x = load4(&cur[i..]);
                    a = vadd_u8(x, a);
                    store4(&mut cur[i..], a);
                    i += 4;
                }
            }
            6 => {
                let mut a = load6(cur);
                let mut i = 6;
                while i + 6 <= len {
                    let x = load6(&cur[i..]);
                    a = vadd_u8(x, a);
                    store6(&mut cur[i..], a);
                    i += 6;
                }
            }
            8 => {
                let mut a = load8(cur);
                let mut i = 8;
                while i + 8 <= len {
                    let x = load8(&cur[i..]);
                    a = vadd_u8(x, a);
                    store8(&mut cur[i..], a);
                    i += 8;
                }
            }
            _ => super::unfilter_sub_scalar(bpp, cur),
        }
    }

    #[target_feature(enable = "neon")]
    pub(super) fn unfilter_avg(bpp: usize, prev: &[u8], cur: &mut [u8]) {
        let len = cur.len();
        let zero = vdup_n_u8(0);
        match bpp {
            3 => {
                let mut a = vadd_u8(load3(cur), vhadd_u8(zero, load3(prev)));
                store3(cur, a);
                let mut i = 3;
                while i + 3 <= len {
                    let b = load3(&prev[i..]);
                    let x = load3(&cur[i..]);
                    a = vadd_u8(x, vhadd_u8(a, b));
                    store3(&mut cur[i..], a);
                    i += 3;
                }
            }
            4 => {
                let mut a = vadd_u8(load4(cur), vhadd_u8(zero, load4(prev)));
                store4(cur, a);
                let mut i = 4;
                while i + 4 <= len {
                    let b = load4(&prev[i..]);
                    let x = load4(&cur[i..]);
                    a = vadd_u8(x, vhadd_u8(a, b));
                    store4(&mut cur[i..], a);
                    i += 4;
                }
            }
            6 => {
                let mut a = vadd_u8(load6(cur), vhadd_u8(zero, load6(prev)));
                store6(cur, a);
                let mut i = 6;
                while i + 6 <= len {
                    let b = load6(&prev[i..]);
                    let x = load6(&cur[i..]);
                    a = vadd_u8(x, vhadd_u8(a, b));
                    store6(&mut cur[i..], a);
                    i += 6;
                }
            }
            8 => {
                let mut a = vadd_u8(load8(cur), vhadd_u8(zero, load8(prev)));
                store8(cur, a);
                let mut i = 8;
                while i + 8 <= len {
                    let b = load8(&prev[i..]);
                    let x = load8(&cur[i..]);
                    a = vadd_u8(x, vhadd_u8(a, b));
                    store8(&mut cur[i..], a);
                    i += 8;
                }
            }
            _ => super::unfilter_avg_scalar(bpp, prev, cur),
        }
    }

    #[allow(clippy::many_single_char_names)]
    #[target_feature(enable = "neon")]
    pub(super) fn unfilter_paeth(bpp: usize, prev: &[u8], cur: &mut [u8]) {
        let len = cur.len();
        match bpp {
            3 => {
                let mut c = load3(prev);
                let mut a = vadd_u8(load3(cur), c);
                store3(cur, a);
                let mut i = 3;
                while i + 3 <= len {
                    let b = load3(&prev[i..]);
                    let x = load3(&cur[i..]);
                    a = vadd_u8(x, paeth_vec(a, b, c));
                    store3(&mut cur[i..], a);
                    c = b;
                    i += 3;
                }
            }
            4 => {
                let mut c = load4(prev);
                let mut a = vadd_u8(load4(cur), c);
                store4(cur, a);
                let mut i = 4;
                while i + 4 <= len {
                    let b = load4(&prev[i..]);
                    let x = load4(&cur[i..]);
                    a = vadd_u8(x, paeth_vec(a, b, c));
                    store4(&mut cur[i..], a);
                    c = b;
                    i += 4;
                }
            }
            6 => {
                let mut c = load6(prev);
                let mut a = vadd_u8(load6(cur), c);
                store6(cur, a);
                let mut i = 6;
                while i + 6 <= len {
                    let b = load6(&prev[i..]);
                    let x = load6(&cur[i..]);
                    a = vadd_u8(x, paeth_vec(a, b, c));
                    store6(&mut cur[i..], a);
                    c = b;
                    i += 6;
                }
            }
            8 => {
                let mut c = load8(prev);
                let mut a = vadd_u8(load8(cur), c);
                store8(cur, a);
                let mut i = 8;
                while i + 8 <= len {
                    let b = load8(&prev[i..]);
                    let x = load8(&cur[i..]);
                    a = vadd_u8(x, paeth_vec(a, b, c));
                    store8(&mut cur[i..], a);
                    c = b;
                    i += 8;
                }
            }
            _ => super::unfilter_paeth_scalar(bpp, prev, cur),
        }
    }
}

// ---------------------------------------------------------------------------
// x86-64 SSE2 / SSSE3 / AVX2 kernels
// ---------------------------------------------------------------------------

#[cfg(target_arch = "x86_64")]
mod x86 {
    use core::arch::x86_64::{
        __m128i, _mm_abs_epi16, _mm_add_epi8, _mm_add_epi16, _mm_add_epi64, _mm_and_si128,
        _mm_andnot_si128, _mm_cmpgt_epi16, _mm_cvtsi32_si128, _mm_cvtsi64_si128, _mm_cvtsi128_si32,
        _mm_cvtsi128_si64, _mm_min_epu8, _mm_or_si128, _mm_packus_epi16, _mm_sad_epu8,
        _mm_set1_epi8, _mm_setzero_si128, _mm_srli_epi16, _mm_srli_si128, _mm_sub_epi8,
        _mm_sub_epi16, _mm_unpackhi_epi8, _mm_unpacklo_epi8, _mm_xor_si128, _mm256_add_epi8,
    };
    use ferrisma_simd::x86::{loadu_si128, loadu_si256, storeu_si128, storeu_si256};

    #[target_feature(enable = "sse2")]
    #[inline]
    fn load3(s: &[u8]) -> __m128i {
        _mm_cvtsi32_si128(i32::from_ne_bytes([s[0], s[1], s[2], 0]))
    }

    #[target_feature(enable = "sse2")]
    #[inline]
    fn store3(dst: &mut [u8], v: __m128i) {
        let bytes = _mm_cvtsi128_si32(v).to_ne_bytes();
        dst[0] = bytes[0];
        dst[1] = bytes[1];
        dst[2] = bytes[2];
    }

    #[target_feature(enable = "sse2")]
    #[inline]
    fn load4(s: &[u8]) -> __m128i {
        _mm_cvtsi32_si128(i32::from_ne_bytes([s[0], s[1], s[2], s[3]]))
    }

    #[target_feature(enable = "sse2")]
    #[inline]
    fn store4(dst: &mut [u8], v: __m128i) {
        dst[..4].copy_from_slice(&_mm_cvtsi128_si32(v).to_ne_bytes());
    }

    #[target_feature(enable = "sse2")]
    #[inline]
    fn load6(s: &[u8]) -> __m128i {
        _mm_cvtsi64_si128(i64::from_ne_bytes([
            s[0], s[1], s[2], s[3], s[4], s[5], 0, 0,
        ]))
    }

    #[target_feature(enable = "sse2")]
    #[inline]
    fn store6(dst: &mut [u8], v: __m128i) {
        let bytes = _mm_cvtsi128_si64(v).to_ne_bytes();
        dst[..6].copy_from_slice(&bytes[..6]);
    }

    #[target_feature(enable = "sse2")]
    #[inline]
    fn load8(s: &[u8]) -> __m128i {
        _mm_cvtsi64_si128(i64::from_ne_bytes([
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
        ]))
    }

    #[target_feature(enable = "sse2")]
    #[inline]
    fn store8(dst: &mut [u8], v: __m128i) {
        dst[..8].copy_from_slice(&_mm_cvtsi128_si64(v).to_ne_bytes());
    }

    /// Exact floor((a + b) / 2) on unsigned bytes: `(a & b) + (((a ^ b) >> 1) & 0x7f)`.
    #[target_feature(enable = "sse2")]
    #[inline]
    fn avg_floor_u8(a: __m128i, b: __m128i) -> __m128i {
        let half_mask = _mm_set1_epi8(0x7f);
        let both = _mm_and_si128(a, b);
        let xor_half = _mm_and_si128(_mm_srli_epi16::<1>(_mm_xor_si128(a, b)), half_mask);
        _mm_add_epi8(both, xor_half)
    }

    #[target_feature(enable = "ssse3")]
    #[inline]
    fn paeth_vec_i16(a16: __m128i, b16: __m128i, c16: __m128i) -> __m128i {
        let da = _mm_sub_epi16(b16, c16);
        let db = _mm_sub_epi16(a16, c16);
        let dc = _mm_add_epi16(da, db);
        let pa = _mm_abs_epi16(da);
        let pb = _mm_abs_epi16(db);
        let pc = _mm_abs_epi16(dc);
        let a_loses_b = _mm_cmpgt_epi16(pa, pb);
        let a_loses_c = _mm_cmpgt_epi16(pa, pc);
        let not_a = _mm_or_si128(a_loses_b, a_loses_c);
        let b_loses_c = _mm_cmpgt_epi16(pb, pc);
        let bc = _mm_or_si128(
            _mm_andnot_si128(b_loses_c, b16),
            _mm_and_si128(b_loses_c, c16),
        );
        _mm_or_si128(_mm_andnot_si128(not_a, a16), _mm_and_si128(not_a, bc))
    }

    #[target_feature(enable = "ssse3")]
    #[inline]
    fn paeth_vec16(a: __m128i, b: __m128i, c: __m128i) -> __m128i {
        let zero = _mm_setzero_si128();
        let lo = paeth_vec_i16(
            _mm_unpacklo_epi8(a, zero),
            _mm_unpacklo_epi8(b, zero),
            _mm_unpacklo_epi8(c, zero),
        );
        let hi = paeth_vec_i16(
            _mm_unpackhi_epi8(a, zero),
            _mm_unpackhi_epi8(b, zero),
            _mm_unpackhi_epi8(c, zero),
        );
        _mm_packus_epi16(lo, hi)
    }

    #[target_feature(enable = "sse2")]
    #[inline]
    fn sad_signed_vec(v: __m128i, zero: __m128i) -> __m128i {
        let abs_v = _mm_min_epu8(v, _mm_sub_epi8(zero, v));
        _mm_sad_epu8(abs_v, zero)
    }

    #[target_feature(enable = "sse2")]
    #[inline]
    fn hsum_sad(acc: __m128i) -> u64 {
        let hi = _mm_srli_si128::<8>(acc);
        let sum = _mm_add_epi64(acc, hi);
        _mm_cvtsi128_si64(sum).cast_unsigned()
    }

    /// 16-wide SSSE3 forward adaptive scanline filter (bit-identical to scalar).
    #[target_feature(enable = "ssse3")]
    #[allow(
        clippy::too_many_lines,
        clippy::many_single_char_names,
        reason = "PNG spec filter variables (x, a, b, c) across all five adaptive candidates"
    )]
    pub(super) fn filter_row_adaptive(
        bpp: usize,
        prev: &[u8],
        cur: &[u8],
        best_out: &mut [u8],
        scratch: &mut [u8],
    ) {
        let len = cur.len();
        let prefix = bpp.min(len);
        let zero = _mm_setzero_si128();

        // Candidate 0: None.
        best_out[0] = 0;
        best_out[1..].copy_from_slice(cur);
        let mut acc = zero;
        let mut i = 0;
        while i + 16 <= len {
            acc = _mm_add_epi64(acc, sad_signed_vec(loadu_si128(&cur[i..]), zero));
            i += 16;
        }
        let mut best_sad = hsum_sad(acc);
        while i < len {
            best_sad += super::abs_signed_byte(cur[i]);
            i += 1;
        }
        if best_sad == 0 {
            return;
        }

        // Candidate 1: Sub.
        {
            let dst = &mut scratch[1..];
            let mut sad = 0_u64;
            for j in 0..prefix {
                let v = cur[j];
                dst[j] = v;
                sad += super::abs_signed_byte(v);
            }
            let mut acc = zero;
            let mut j = prefix;
            while j + 16 <= len {
                let x = loadu_si128(&cur[j..]);
                let a = loadu_si128(&cur[j - bpp..]);
                let f = _mm_sub_epi8(x, a);
                storeu_si128(&mut dst[j..], f);
                acc = _mm_add_epi64(acc, sad_signed_vec(f, zero));
                j += 16;
            }
            sad += hsum_sad(acc);
            if sad < best_sad {
                while j < len {
                    let v = cur[j].wrapping_sub(cur[j - bpp]);
                    dst[j] = v;
                    sad += super::abs_signed_byte(v);
                    j += 1;
                }
            }
            if sad < best_sad {
                best_sad = sad;
                best_out[0] = 1;
                best_out[1..].copy_from_slice(dst);
                if best_sad == 0 {
                    return;
                }
            }
        }

        // Candidate 2: Up.
        {
            let dst = &mut scratch[1..];
            let mut acc = zero;
            let mut j = 0;
            while j + 16 <= len {
                let x = loadu_si128(&cur[j..]);
                let b = loadu_si128(&prev[j..]);
                let f = _mm_sub_epi8(x, b);
                storeu_si128(&mut dst[j..], f);
                acc = _mm_add_epi64(acc, sad_signed_vec(f, zero));
                j += 16;
            }
            let mut sad = hsum_sad(acc);
            if sad < best_sad {
                while j < len {
                    let v = cur[j].wrapping_sub(prev[j]);
                    dst[j] = v;
                    sad += super::abs_signed_byte(v);
                    j += 1;
                }
            }
            if sad < best_sad {
                best_sad = sad;
                best_out[0] = 2;
                best_out[1..].copy_from_slice(dst);
                if best_sad == 0 {
                    return;
                }
            }
        }

        // Candidate 3: Average.
        {
            let dst = &mut scratch[1..];
            let mut sad = 0_u64;
            for j in 0..prefix {
                let v = cur[j].wrapping_sub(prev[j] >> 1);
                dst[j] = v;
                sad += super::abs_signed_byte(v);
            }
            let mut acc = zero;
            let mut j = prefix;
            while j + 16 <= len {
                let x = loadu_si128(&cur[j..]);
                let a = loadu_si128(&cur[j - bpp..]);
                let b = loadu_si128(&prev[j..]);
                let f = _mm_sub_epi8(x, avg_floor_u8(a, b));
                storeu_si128(&mut dst[j..], f);
                acc = _mm_add_epi64(acc, sad_signed_vec(f, zero));
                j += 16;
            }
            sad += hsum_sad(acc);
            if sad < best_sad {
                while j < len {
                    let avg = u8::midpoint(cur[j - bpp], prev[j]);
                    let v = cur[j].wrapping_sub(avg);
                    dst[j] = v;
                    sad += super::abs_signed_byte(v);
                    j += 1;
                }
            }
            if sad < best_sad {
                best_sad = sad;
                best_out[0] = 3;
                best_out[1..].copy_from_slice(dst);
                if best_sad == 0 {
                    return;
                }
            }
        }

        // Candidate 4: Paeth.
        {
            let dst = &mut scratch[1..];
            let mut sad = 0_u64;
            for j in 0..prefix {
                let v = cur[j].wrapping_sub(prev[j]);
                dst[j] = v;
                sad += super::abs_signed_byte(v);
            }
            let mut acc = zero;
            let mut j = prefix;
            while j + 16 <= len {
                let x = loadu_si128(&cur[j..]);
                let a = loadu_si128(&cur[j - bpp..]);
                let b = loadu_si128(&prev[j..]);
                let c = loadu_si128(&prev[j - bpp..]);
                let f = _mm_sub_epi8(x, paeth_vec16(a, b, c));
                storeu_si128(&mut dst[j..], f);
                acc = _mm_add_epi64(acc, sad_signed_vec(f, zero));
                j += 16;
            }
            sad += hsum_sad(acc);
            if sad < best_sad {
                while j < len {
                    let paeth = super::paeth_predictor(cur[j - bpp], prev[j], prev[j - bpp]);
                    let v = cur[j].wrapping_sub(paeth);
                    dst[j] = v;
                    sad += super::abs_signed_byte(v);
                    j += 1;
                }
            }
            if sad < best_sad {
                best_out[0] = 4;
                best_out[1..].copy_from_slice(dst);
            }
        }
    }

    #[target_feature(enable = "ssse3")]
    #[inline]
    fn paeth_vec(a: __m128i, b: __m128i, c: __m128i) -> __m128i {
        let zero = _mm_setzero_si128();
        let a16 = _mm_unpacklo_epi8(a, zero);
        let b16 = _mm_unpacklo_epi8(b, zero);
        let c16 = _mm_unpacklo_epi8(c, zero);
        let da = _mm_sub_epi16(b16, c16);
        let db = _mm_sub_epi16(a16, c16);
        let dc = _mm_add_epi16(da, db);
        let pa = _mm_abs_epi16(da);
        let pb = _mm_abs_epi16(db);
        let pc = _mm_abs_epi16(dc);
        let a_loses_b = _mm_cmpgt_epi16(pa, pb);
        let a_loses_c = _mm_cmpgt_epi16(pa, pc);
        let not_a = _mm_or_si128(a_loses_b, a_loses_c);
        let pb_gt_pc = _mm_cmpgt_epi16(pb, pc);
        let bc = _mm_or_si128(
            _mm_andnot_si128(pb_gt_pc, b16),
            _mm_and_si128(pb_gt_pc, c16),
        );
        let pred = _mm_or_si128(_mm_andnot_si128(not_a, a16), _mm_and_si128(not_a, bc));
        _mm_packus_epi16(pred, zero)
    }

    #[target_feature(enable = "sse2")]
    pub(super) fn unfilter_up_sse2(prev: &[u8], cur: &mut [u8]) {
        let len = cur.len();
        let mut i = 0;
        while i + 16 <= len {
            let p = loadu_si128(&prev[i..]);
            let c = loadu_si128(&cur[i..]);
            storeu_si128(&mut cur[i..], _mm_add_epi8(c, p));
            i += 16;
        }
        while i < len {
            cur[i] = cur[i].wrapping_add(prev[i]);
            i += 1;
        }
    }

    #[target_feature(enable = "avx2")]
    pub(super) fn unfilter_up_avx2(prev: &[u8], cur: &mut [u8]) {
        let len = cur.len();
        let mut i = 0;
        while i + 32 <= len {
            let p = loadu_si256(&prev[i..]);
            let c = loadu_si256(&cur[i..]);
            storeu_si256(&mut cur[i..], _mm256_add_epi8(c, p));
            i += 32;
        }
        while i + 16 <= len {
            let p = loadu_si128(&prev[i..]);
            let c = loadu_si128(&cur[i..]);
            storeu_si128(&mut cur[i..], _mm_add_epi8(c, p));
            i += 16;
        }
        while i < len {
            cur[i] = cur[i].wrapping_add(prev[i]);
            i += 1;
        }
    }

    #[target_feature(enable = "sse2")]
    pub(super) fn unfilter_sub(bpp: usize, cur: &mut [u8]) {
        let len = cur.len();
        match bpp {
            3 => {
                let mut a = load3(cur);
                let mut i = 3;
                while i + 3 <= len {
                    a = _mm_add_epi8(load3(&cur[i..]), a);
                    store3(&mut cur[i..], a);
                    i += 3;
                }
            }
            4 => {
                let mut a = load4(cur);
                let mut i = 4;
                while i + 4 <= len {
                    a = _mm_add_epi8(load4(&cur[i..]), a);
                    store4(&mut cur[i..], a);
                    i += 4;
                }
            }
            6 => {
                let mut a = load6(cur);
                let mut i = 6;
                while i + 6 <= len {
                    a = _mm_add_epi8(load6(&cur[i..]), a);
                    store6(&mut cur[i..], a);
                    i += 6;
                }
            }
            8 => {
                let mut a = load8(cur);
                let mut i = 8;
                while i + 8 <= len {
                    a = _mm_add_epi8(load8(&cur[i..]), a);
                    store8(&mut cur[i..], a);
                    i += 8;
                }
            }
            _ => super::unfilter_sub_scalar(bpp, cur),
        }
    }

    #[target_feature(enable = "sse2")]
    pub(super) fn unfilter_avg(bpp: usize, prev: &[u8], cur: &mut [u8]) {
        let len = cur.len();
        let zero = _mm_setzero_si128();
        match bpp {
            3 => {
                let mut a = _mm_add_epi8(load3(cur), avg_floor_u8(zero, load3(prev)));
                store3(cur, a);
                let mut i = 3;
                while i + 3 <= len {
                    let b = load3(&prev[i..]);
                    a = _mm_add_epi8(load3(&cur[i..]), avg_floor_u8(a, b));
                    store3(&mut cur[i..], a);
                    i += 3;
                }
            }
            4 => {
                let mut a = _mm_add_epi8(load4(cur), avg_floor_u8(zero, load4(prev)));
                store4(cur, a);
                let mut i = 4;
                while i + 4 <= len {
                    let b = load4(&prev[i..]);
                    a = _mm_add_epi8(load4(&cur[i..]), avg_floor_u8(a, b));
                    store4(&mut cur[i..], a);
                    i += 4;
                }
            }
            6 => {
                let mut a = _mm_add_epi8(load6(cur), avg_floor_u8(zero, load6(prev)));
                store6(cur, a);
                let mut i = 6;
                while i + 6 <= len {
                    let b = load6(&prev[i..]);
                    a = _mm_add_epi8(load6(&cur[i..]), avg_floor_u8(a, b));
                    store6(&mut cur[i..], a);
                    i += 6;
                }
            }
            8 => {
                let mut a = _mm_add_epi8(load8(cur), avg_floor_u8(zero, load8(prev)));
                store8(cur, a);
                let mut i = 8;
                while i + 8 <= len {
                    let b = load8(&prev[i..]);
                    a = _mm_add_epi8(load8(&cur[i..]), avg_floor_u8(a, b));
                    store8(&mut cur[i..], a);
                    i += 8;
                }
            }
            _ => super::unfilter_avg_scalar(bpp, prev, cur),
        }
    }

    #[allow(clippy::many_single_char_names)]
    #[target_feature(enable = "ssse3")]
    pub(super) fn unfilter_paeth(bpp: usize, prev: &[u8], cur: &mut [u8]) {
        let len = cur.len();
        match bpp {
            3 => {
                let mut c = load3(prev);
                let mut a = _mm_add_epi8(load3(cur), c);
                store3(cur, a);
                let mut i = 3;
                while i + 3 <= len {
                    let b = load3(&prev[i..]);
                    a = _mm_add_epi8(load3(&cur[i..]), paeth_vec(a, b, c));
                    store3(&mut cur[i..], a);
                    c = b;
                    i += 3;
                }
            }
            4 => {
                let mut c = load4(prev);
                let mut a = _mm_add_epi8(load4(cur), c);
                store4(cur, a);
                let mut i = 4;
                while i + 4 <= len {
                    let b = load4(&prev[i..]);
                    a = _mm_add_epi8(load4(&cur[i..]), paeth_vec(a, b, c));
                    store4(&mut cur[i..], a);
                    c = b;
                    i += 4;
                }
            }
            6 => {
                let mut c = load6(prev);
                let mut a = _mm_add_epi8(load6(cur), c);
                store6(cur, a);
                let mut i = 6;
                while i + 6 <= len {
                    let b = load6(&prev[i..]);
                    a = _mm_add_epi8(load6(&cur[i..]), paeth_vec(a, b, c));
                    store6(&mut cur[i..], a);
                    c = b;
                    i += 6;
                }
            }
            8 => {
                let mut c = load8(prev);
                let mut a = _mm_add_epi8(load8(cur), c);
                store8(cur, a);
                let mut i = 8;
                while i + 8 <= len {
                    let b = load8(&prev[i..]);
                    a = _mm_add_epi8(load8(&cur[i..]), paeth_vec(a, b, c));
                    store8(&mut cur[i..], a);
                    c = b;
                    i += 8;
                }
            }
            _ => super::unfilter_paeth_scalar(bpp, prev, cur),
        }
    }
}

// ---------------------------------------------------------------------------
// Encoder filtering (fixed and adaptive min-SAD heuristic)
// ---------------------------------------------------------------------------

/// Sum of absolute signed byte values (`sum(|(x as i8) as i32|)`), used by
/// the standard adaptive PNG filter heuristic.
#[inline]
#[must_use]
fn abs_signed_byte(byte: u8) -> u64 {
    u64::from(byte.min(byte.wrapping_neg()))
}

/// Apply one fixed filter `filter_type` (`0..=4`) from `cur` and `prev` into
/// `out` (`out.len() == cur.len() + 1`, with `out[0] = filter_type`).
pub fn filter_row_fixed(filter_type: u8, bpp: usize, prev: &[u8], cur: &[u8], out: &mut [u8]) {
    debug_assert_eq!(prev.len(), cur.len());
    debug_assert_eq!(out.len(), cur.len() + 1);
    out[0] = filter_type;
    let dst = &mut out[1..];
    match filter_type {
        0 => dst.copy_from_slice(cur),
        1 => {
            let prefix = bpp.min(cur.len());
            dst[..prefix].copy_from_slice(&cur[..prefix]);
            for i in prefix..cur.len() {
                dst[i] = cur[i].wrapping_sub(cur[i - bpp]);
            }
        }
        2 => {
            for ((d, &c), &p) in dst.iter_mut().zip(cur.iter()).zip(prev.iter()) {
                *d = c.wrapping_sub(p);
            }
        }
        3 => {
            let prefix = bpp.min(cur.len());
            for i in 0..prefix {
                dst[i] = cur[i].wrapping_sub(prev[i] >> 1);
            }
            for i in prefix..cur.len() {
                let avg = u8::midpoint(cur[i - bpp], prev[i]);
                dst[i] = cur[i].wrapping_sub(avg);
            }
        }
        4 => {
            let prefix = bpp.min(cur.len());
            for i in 0..prefix {
                dst[i] = cur[i].wrapping_sub(prev[i]);
            }
            for i in prefix..cur.len() {
                let paeth = paeth_predictor(cur[i - bpp], prev[i], prev[i - bpp]);
                dst[i] = cur[i].wrapping_sub(paeth);
            }
        }
        _ => unreachable!("valid PNG filter types are 0..=4"),
    }
}

/// Choose the minimum-SAD PNG scanline filter among `0..=4` and write
/// `[best_filter, filtered_bytes...]` into `best_out` (using `scratch` of the
/// same length `cur.len() + 1`).
pub fn filter_row_adaptive(
    bpp: usize,
    prev: &[u8],
    cur: &[u8],
    best_out: &mut [u8],
    scratch: &mut [u8],
) {
    debug_assert_eq!(prev.len(), cur.len());
    debug_assert_eq!(best_out.len(), cur.len() + 1);
    debug_assert_eq!(scratch.len(), cur.len() + 1);

    #[cfg(target_arch = "aarch64")]
    if CpuFeatures::detect().neon && cur.len() >= bpp + 16 {
        // SAFETY: `CpuFeatures::detect().neon` verified AArch64 NEON support.
        unsafe { neon::filter_row_adaptive(bpp, prev, cur, best_out, scratch) };
        return;
    }
    #[cfg(target_arch = "x86_64")]
    if CpuFeatures::detect().ssse3 && cur.len() >= bpp + 16 {
        // SAFETY: `CpuFeatures::detect().ssse3` verified x86-64 SSSE3 support.
        unsafe { x86::filter_row_adaptive(bpp, prev, cur, best_out, scratch) };
        return;
    }

    filter_row_adaptive_scalar(bpp, prev, cur, best_out, scratch);
}

#[allow(clippy::too_many_lines)]
fn filter_row_adaptive_scalar(
    bpp: usize,
    prev: &[u8],
    cur: &[u8],
    best_out: &mut [u8],
    scratch: &mut [u8],
) {
    debug_assert_eq!(prev.len(), cur.len());
    debug_assert_eq!(best_out.len(), cur.len() + 1);
    debug_assert_eq!(scratch.len(), cur.len() + 1);

    let len = cur.len();
    let prefix = bpp.min(len);

    // Candidate 0: None.
    best_out[0] = 0;
    best_out[1..].copy_from_slice(cur);
    let mut best_sad: u64 = cur.iter().map(|&b| abs_signed_byte(b)).sum();
    if best_sad == 0 {
        return;
    }

    // Candidate 1: Sub.
    {
        let mut sad = 0_u64;
        let dst = &mut scratch[1..];
        for i in 0..prefix {
            let v = cur[i];
            dst[i] = v;
            sad += abs_signed_byte(v);
        }
        for i in prefix..len {
            let v = cur[i].wrapping_sub(cur[i - bpp]);
            dst[i] = v;
            sad += abs_signed_byte(v);
            if sad >= best_sad {
                break;
            }
        }
        if sad < best_sad {
            best_sad = sad;
            best_out[0] = 1;
            best_out[1..].copy_from_slice(&scratch[1..]);
            if best_sad == 0 {
                return;
            }
        }
    }

    // Candidate 2: Up.
    {
        let mut sad = 0_u64;
        let dst = &mut scratch[1..];
        for i in 0..len {
            let v = cur[i].wrapping_sub(prev[i]);
            dst[i] = v;
            sad += abs_signed_byte(v);
            if sad >= best_sad {
                break;
            }
        }
        if sad < best_sad {
            best_sad = sad;
            best_out[0] = 2;
            best_out[1..].copy_from_slice(&scratch[1..]);
            if best_sad == 0 {
                return;
            }
        }
    }

    // Candidate 3: Average.
    {
        let mut sad = 0_u64;
        let dst = &mut scratch[1..];
        for i in 0..prefix {
            let v = cur[i].wrapping_sub(prev[i] >> 1);
            dst[i] = v;
            sad += abs_signed_byte(v);
        }
        for i in prefix..len {
            let avg = u8::midpoint(cur[i - bpp], prev[i]);
            let v = cur[i].wrapping_sub(avg);
            dst[i] = v;
            sad += abs_signed_byte(v);
            if sad >= best_sad {
                break;
            }
        }
        if sad < best_sad {
            best_sad = sad;
            best_out[0] = 3;
            best_out[1..].copy_from_slice(&scratch[1..]);
            if best_sad == 0 {
                return;
            }
        }
    }

    // Candidate 4: Paeth.
    {
        let mut sad = 0_u64;
        let dst = &mut scratch[1..];
        for i in 0..prefix {
            let v = cur[i].wrapping_sub(prev[i]);
            dst[i] = v;
            sad += abs_signed_byte(v);
        }
        for i in prefix..len {
            let paeth = paeth_predictor(cur[i - bpp], prev[i], prev[i - bpp]);
            let v = cur[i].wrapping_sub(paeth);
            dst[i] = v;
            sad += abs_signed_byte(v);
            if sad >= best_sad {
                break;
            }
        }
        if sad < best_sad {
            best_out[0] = 4;
            best_out[1..].copy_from_slice(&scratch[1..]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simd_unfilter_matches_scalar_bit_for_bit() {
        for bpp in [1_usize, 2, 3, 4, 6, 8] {
            for pixels in [1_usize, 2, 3, 5, 7, 15, 16, 17, 31, 32, 33, 129] {
                let len = pixels * bpp;
                let mut prev = vec![0_u8; len];
                let mut raw = vec![0_u8; len];
                let mut state = 0x1234_5678_9abc_def0_u64 ^ (bpp as u64) ^ ((pixels as u64) << 8);
                for b in prev.iter_mut().chain(raw.iter_mut()) {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    *b = (state & 0xff) as u8;
                }
                // Also test edge bytes (0, 1, 127, 128, 254, 255) on the first 6 bytes.
                for (i, &edge) in [0_u8, 1, 127, 128, 254, 255].iter().enumerate() {
                    if i < len {
                        raw[i] = edge;
                        prev[len - 1 - i] = edge;
                    }
                }

                for filter in 0..=4_u8 {
                    let mut filtered = vec![0_u8; len + 1];
                    filter_row_fixed(filter, bpp, &prev, &raw, &mut filtered);

                    let mut scalar_buf = filtered[1..].to_vec();
                    match filter {
                        0 => {}
                        1 => unfilter_sub_scalar(bpp, &mut scalar_buf),
                        2 => unfilter_up_scalar(&prev, &mut scalar_buf),
                        3 => unfilter_avg_scalar(bpp, &prev, &mut scalar_buf),
                        4 => unfilter_paeth_scalar(bpp, &prev, &mut scalar_buf),
                        _ => unreachable!(),
                    }
                    assert_eq!(
                        scalar_buf, raw,
                        "scalar roundtrip failed: bpp={bpp} pixels={pixels} filter={filter}"
                    );

                    let mut simd_buf = filtered[1..].to_vec();
                    unfilter_row(filter, bpp, &prev, &mut simd_buf).unwrap();
                    assert_eq!(
                        simd_buf, scalar_buf,
                        "SIMD != scalar: bpp={bpp} pixels={pixels} filter={filter}"
                    );
                }
            }
        }
    }

    #[test]
    fn adaptive_filter_round_trips_identically() {
        for bpp in [1_usize, 3, 4, 6, 8] {
            let len = 67 * bpp;
            #[allow(clippy::cast_possible_truncation)]
            let prev: Vec<u8> = (0..len).map(|i| ((i * 37) & 0xff) as u8).collect();
            #[allow(clippy::cast_possible_truncation)]
            let raw: Vec<u8> = (0..len).map(|i| ((i * 19 + 11) & 0xff) as u8).collect();
            let mut best = vec![0_u8; len + 1];
            let mut scratch = vec![0_u8; len + 1];
            filter_row_adaptive(bpp, &prev, &raw, &mut best, &mut scratch);

            let mut scalar_best = vec![0_u8; len + 1];
            let mut scalar_scratch = vec![0_u8; len + 1];
            filter_row_adaptive_scalar(bpp, &prev, &raw, &mut scalar_best, &mut scalar_scratch);
            assert_eq!(best, scalar_best, "SIMD adaptive != scalar for bpp={bpp}");

            let filter_type = best[0];
            assert!(filter_type <= 4);
            let mut decoded = best[1..].to_vec();
            unfilter_row(filter_type, bpp, &prev, &mut decoded).unwrap();
            assert_eq!(decoded, raw);
        }
    }
}
