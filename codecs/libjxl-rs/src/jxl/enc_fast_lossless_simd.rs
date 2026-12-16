// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! NEON and AVX2 SIMD backends for `lib/jxl/enc_fast_lossless.cc`.
//!
//! Each target translates the source's `SIMDVec16`, `SIMDVec32`, `Mask16`,
//! `Mask32`, `Bits16`, `Bits32`, `Bits64`, `TokenizeSIMD`, `HuffmanSIMD*`,
//! `StoreSIMD*`, `StoreToWriter`, `PredictPixels`, `FillRow*`, and `StoreYCoCg`
//! using `core::arch` intrinsics only (ADR-0044, port ADR 0002, port ADR 0004).
//!
//! Both NEON and AVX2 use `CHUNK_SIZE = 16` (`kLogChunkSize = 4`), matching the
//! upstream `FJXL_NEON` and `FJXL_AVX2` targets. AVX-512 stays off (ADR-0041).

#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
use super::enc_fast_lossless::{
    DepthKind, FastBitWriter, FastLosslessBackend, FastLosslessKernel, PrefixCode,
    fill_row_g8_tail, fill_row_g16_tail, fill_row_ga8_tail, fill_row_ga16_tail, fill_row_rgb8_tail,
    fill_row_rgb16_tail, fill_row_rgba8_tail, fill_row_rgba16_tail,
};

#[cfg(target_arch = "aarch64")]
pub mod neon {
    use super::*;
    use core::arch::aarch64::*;

    /// NEON backend (`FJXL_NEON`, `kLogChunkSize = 4`, `kChunkSize = 16`).
    #[derive(Clone, Copy)]
    pub struct NeonBackend;

    #[derive(Clone, Copy)]
    struct Mask32(uint32x4_t);

    #[derive(Clone, Copy)]
    struct Vec32(uint32x4_t);

    #[derive(Clone, Copy)]
    struct Mask16(uint16x8_t);

    #[derive(Clone, Copy)]
    struct Vec16(uint16x8_t);

    #[derive(Clone, Copy)]
    struct Bits64 {
        nbits: uint64x2_t,
        bits: uint64x2_t,
    }

    #[derive(Clone, Copy)]
    struct Bits32 {
        nbits: uint32x4_t,
        bits: uint32x4_t,
    }

    #[derive(Clone, Copy)]
    struct Bits16 {
        nbits: uint16x8_t,
        bits: uint16x8_t,
    }

    impl Mask32 {
        #[inline(always)]
        fn if_then_else(self, if_true: Vec32, if_false: Vec32) -> Vec32 {
            // SAFETY: AArch64 baseline includes NEON.
            Vec32(unsafe { vbslq_u32(self.0, if_true.0, if_false.0) })
        }

        #[inline(always)]
        fn count_prefix(self) -> usize {
            const VAL_UNSET: [u32; 4] = [0, 1, 2, 3];
            const VAL_SET: [u32; 4] = [4, 4, 4, 4];
            // SAFETY: AArch64 baseline includes NEON; arrays have 4 elements and 4-byte alignment.
            unsafe {
                let val = vbslq_u32(
                    self.0,
                    vld1q_u32(VAL_SET.as_ptr()),
                    vld1q_u32(VAL_UNSET.as_ptr()),
                );
                vminvq_u32(val) as usize
            }
        }
    }

    impl Vec32 {
        const LANES: usize = 4;

        #[inline(always)]
        fn load(data: &[u32]) -> Self {
            let data = &data[..Self::LANES];
            // SAFETY: `data` has 4 `u32` elements aligned to 4 bytes.
            Self(unsafe { vld1q_u32(data.as_ptr()) })
        }

        #[inline(always)]
        fn load_i32(data: &[i32]) -> Self {
            let data = &data[..Self::LANES];
            // SAFETY: `data` has 4 `i32` elements aligned to 4 bytes.
            Self(unsafe { vld1q_u32(data.as_ptr().cast::<u32>()) })
        }

        #[inline(always)]
        fn store(self, data: &mut [u32]) {
            let data = &mut data[..Self::LANES];
            // SAFETY: `data` has 4 writable `u32` elements aligned to 4 bytes.
            unsafe { vst1q_u32(data.as_mut_ptr(), self.0) }
        }

        #[inline(always)]
        fn store_i32(self, data: &mut [i32]) {
            let data = &mut data[..Self::LANES];
            // SAFETY: `data` has 4 writable `i32` elements aligned to 4 bytes.
            unsafe { vst1q_u32(data.as_mut_ptr().cast::<u32>(), self.0) }
        }

        #[inline(always)]
        fn val(v: u32) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vdupq_n_u32(v) })
        }

        #[inline(always)]
        fn val_to_token(self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vsubq_u32(vdupq_n_u32(32), vclzq_u32(self.0)) })
        }

        #[inline(always)]
        fn sat_sub_u(self, to_subtract: Self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vqsubq_u32(self.0, to_subtract.0) })
        }

        #[inline(always)]
        fn sub(self, to_subtract: Self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vsubq_u32(self.0, to_subtract.0) })
        }

        #[inline(always)]
        fn add(self, oth: Self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vaddq_u32(self.0, oth.0) })
        }

        #[inline(always)]
        fn xor(self, oth: Self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { veorq_u32(self.0, oth.0) })
        }

        #[inline(always)]
        fn pow2(self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vshlq_u32(vdupq_n_u32(1), vreinterpretq_s32_u32(self.0)) })
        }

        #[inline(always)]
        fn eq(self, oth: Self) -> Mask32 {
            // SAFETY: AArch64 baseline includes NEON.
            Mask32(unsafe { vceqq_u32(self.0, oth.0) })
        }

        #[inline(always)]
        fn gt(self, oth: Self) -> Mask32 {
            // SAFETY: AArch64 baseline includes NEON.
            Mask32(unsafe {
                vcgtq_s32(vreinterpretq_s32_u32(self.0), vreinterpretq_s32_u32(oth.0))
            })
        }

        #[inline(always)]
        fn signed_shift_right_1(self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vreinterpretq_u32_s32(vshrq_n_s32::<1>(vreinterpretq_s32_u32(self.0))) })
        }
    }

    impl Mask16 {
        #[inline(always)]
        fn if_then_else(self, if_true: Vec16, if_false: Vec16) -> Vec16 {
            // SAFETY: AArch64 baseline includes NEON.
            Vec16(unsafe { vbslq_u16(self.0, if_true.0, if_false.0) })
        }

        #[inline(always)]
        fn and(self, oth: Self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vandq_u16(self.0, oth.0) })
        }

        #[inline(always)]
        fn count_prefix(self) -> usize {
            const VAL_UNSET: [u16; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
            const VAL_SET: [u16; 8] = [8, 8, 8, 8, 8, 8, 8, 8];
            // SAFETY: AArch64 baseline includes NEON; arrays have 8 elements and 2-byte alignment.
            unsafe {
                let val = vbslq_u16(
                    self.0,
                    vld1q_u16(VAL_SET.as_ptr()),
                    vld1q_u16(VAL_UNSET.as_ptr()),
                );
                vminvq_u16(val) as usize
            }
        }
    }

    impl Vec16 {
        const LANES: usize = 8;

        #[inline(always)]
        fn load(data: &[u16]) -> Self {
            let data = &data[..Self::LANES];
            // SAFETY: `data` has 8 `u16` elements aligned to 2 bytes.
            Self(unsafe { vld1q_u16(data.as_ptr()) })
        }

        #[inline(always)]
        fn load_i16(data: &[i16]) -> Self {
            let data = &data[..Self::LANES];
            // SAFETY: `data` has 8 `i16` elements aligned to 2 bytes.
            Self(unsafe { vld1q_u16(data.as_ptr().cast::<u16>()) })
        }

        #[inline(always)]
        fn store(self, data: &mut [u16]) {
            let data = &mut data[..Self::LANES];
            // SAFETY: `data` has 8 writable `u16` elements aligned to 2 bytes.
            unsafe { vst1q_u16(data.as_mut_ptr(), self.0) }
        }

        #[inline(always)]
        fn store_i16(self, data: &mut [i16]) {
            let data = &mut data[..Self::LANES];
            // SAFETY: `data` has 8 writable `i16` elements aligned to 2 bytes.
            unsafe { vst1q_u16(data.as_mut_ptr().cast::<u16>(), self.0) }
        }

        #[inline(always)]
        fn val(v: u16) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vdupq_n_u16(v) })
        }

        #[inline(always)]
        fn from_two_32(lo: Vec32, hi: Vec32) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vmovn_high_u32(vmovn_u32(lo.0), hi.0) })
        }

        #[inline(always)]
        fn val_to_token(self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vsubq_u16(vdupq_n_u16(16), vclzq_u16(self.0)) })
        }

        #[inline(always)]
        fn sat_sub_u(self, to_subtract: Self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vqsubq_u16(self.0, to_subtract.0) })
        }

        #[inline(always)]
        fn sub(self, to_subtract: Self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vsubq_u16(self.0, to_subtract.0) })
        }

        #[inline(always)]
        fn add(self, oth: Self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vaddq_u16(self.0, oth.0) })
        }

        #[inline(always)]
        fn min(self, oth: Self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vminq_u16(self.0, oth.0) })
        }

        #[inline(always)]
        fn eq(self, oth: Self) -> Mask16 {
            // SAFETY: AArch64 baseline includes NEON.
            Mask16(unsafe { vceqq_u16(self.0, oth.0) })
        }

        #[inline(always)]
        fn gt(self, oth: Self) -> Mask16 {
            // SAFETY: AArch64 baseline includes NEON.
            Mask16(unsafe {
                vcgtq_s16(vreinterpretq_s16_u16(self.0), vreinterpretq_s16_u16(oth.0))
            })
        }

        #[inline(always)]
        fn pow2(self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vshlq_u16(vdupq_n_u16(1), vreinterpretq_s16_u16(self.0)) })
        }

        #[inline(always)]
        fn or(self, oth: Self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vorrq_u16(self.0, oth.0) })
        }

        #[inline(always)]
        fn xor(self, oth: Self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { veorq_u16(self.0, oth.0) })
        }

        #[inline(always)]
        fn and(self, oth: Self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vandq_u16(self.0, oth.0) })
        }

        #[inline(always)]
        fn hadd(self, oth: Self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vhaddq_u16(self.0, oth.0) })
        }

        #[inline(always)]
        fn prepare_for_u8_lookup(self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vorrq_u16(self.0, vdupq_n_u16(0xFF00)) })
        }

        #[inline(always)]
        fn u8_lookup(self, table: &[u8; 16]) -> Self {
            // SAFETY: AArch64 baseline includes NEON; `table` has 16 bytes.
            unsafe {
                let tbl = vld1q_u8(table.as_ptr());
                let indices = vreinterpretq_u8_u16(self.0);
                Self(vreinterpretq_u16_u8(vqtbl1q_u8(tbl, indices)))
            }
        }

        #[inline(always)]
        fn interleave(self, low: Self) -> (Self, Self) {
            // SAFETY: AArch64 baseline includes NEON.
            unsafe {
                (
                    Self(vzip1q_u16(low.0, self.0)),
                    Self(vzip2q_u16(low.0, self.0)),
                )
            }
        }

        #[inline(always)]
        fn upcast(self) -> (Vec32, Vec32) {
            // SAFETY: AArch64 baseline includes NEON.
            unsafe {
                let lo = vmovl_u16(vget_low_u16(self.0));
                let hi = vmovl_high_u16(self.0);
                (Vec32(lo), Vec32(hi))
            }
        }

        #[inline(always)]
        fn signed_shift_right_1(self) -> Self {
            // SAFETY: AArch64 baseline includes NEON.
            Self(unsafe { vreinterpretq_u16_s16(vshrq_n_s16::<1>(vreinterpretq_s16_u16(self.0))) })
        }

        #[inline(always)]
        fn load_g8(data: &[u8]) -> [Self; 1] {
            let data = &data[..8];
            // SAFETY: `data` has 8 bytes.
            unsafe {
                let v = vld1_u8(data.as_ptr());
                [Self(vmovl_u8(v))]
            }
        }

        #[inline(always)]
        fn load_g16(data: &[u8]) -> [Self; 1] {
            let data = &data[..16];
            // SAFETY: `vld1q_u8` requires only 1-byte alignment; `data` has 16 bytes.
            unsafe { [Self(vreinterpretq_u16_u8(vld1q_u8(data.as_ptr())))] }
        }

        #[inline(always)]
        fn load_ga8(data: &[u8]) -> [Self; 2] {
            let data = &data[..16];
            // SAFETY: `data` has 16 bytes.
            unsafe {
                let v = vld2_u8(data.as_ptr());
                [Self(vmovl_u8(v.0)), Self(vmovl_u8(v.1))]
            }
        }

        #[inline(always)]
        fn load_ga16(data: &[u8]) -> [Self; 2] {
            let data = &data[..32];
            let mut aligned = [0u16; 16];
            // SAFETY: `data` has 32 bytes; copying into aligned `[u16; 16]` avoids
            // unaligned pointer UB on `vld2q_u16`.
            unsafe {
                std::ptr::copy_nonoverlapping(data.as_ptr(), aligned.as_mut_ptr().cast::<u8>(), 32);
                let v = vld2q_u16(aligned.as_ptr());
                [Self(v.0), Self(v.1)]
            }
        }

        #[inline(always)]
        fn load_rgb8(data: &[u8]) -> [Self; 3] {
            let data = &data[..24];
            // SAFETY: `data` has 24 bytes.
            unsafe {
                let v = vld3_u8(data.as_ptr());
                [
                    Self(vmovl_u8(v.0)),
                    Self(vmovl_u8(v.1)),
                    Self(vmovl_u8(v.2)),
                ]
            }
        }

        #[inline(always)]
        fn load_rgb16(data: &[u8]) -> [Self; 3] {
            let data = &data[..48];
            let mut aligned = [0u16; 24];
            // SAFETY: `data` has 48 bytes; copying into aligned `[u16; 24]` avoids
            // unaligned pointer UB on `vld3q_u16`.
            unsafe {
                std::ptr::copy_nonoverlapping(data.as_ptr(), aligned.as_mut_ptr().cast::<u8>(), 48);
                let v = vld3q_u16(aligned.as_ptr());
                [Self(v.0), Self(v.1), Self(v.2)]
            }
        }

        #[inline(always)]
        fn load_rgba8(data: &[u8]) -> [Self; 4] {
            let data = &data[..32];
            // SAFETY: `data` has 32 bytes.
            unsafe {
                let v = vld4_u8(data.as_ptr());
                [
                    Self(vmovl_u8(v.0)),
                    Self(vmovl_u8(v.1)),
                    Self(vmovl_u8(v.2)),
                    Self(vmovl_u8(v.3)),
                ]
            }
        }

        #[inline(always)]
        fn load_rgba16(data: &[u8]) -> [Self; 4] {
            let data = &data[..64];
            let mut aligned = [0u16; 32];
            // SAFETY: `data` has 64 bytes; copying into aligned `[u16; 32]` avoids
            // unaligned pointer UB on `vld4q_u16`.
            unsafe {
                std::ptr::copy_nonoverlapping(data.as_ptr(), aligned.as_mut_ptr().cast::<u8>(), 64);
                let v = vld4q_u16(aligned.as_ptr());
                [Self(v.0), Self(v.1), Self(v.2), Self(v.3)]
            }
        }

        #[inline(always)]
        fn swap_endian(&mut self) {
            // SAFETY: AArch64 baseline includes NEON.
            self.0 = unsafe { vreinterpretq_u16_u8(vrev16q_u8(vreinterpretq_u8_u16(self.0))) };
        }
    }

    impl Bits64 {
        const LANES: usize = 2;

        #[inline(always)]
        fn store(self, nbits_out: &mut [u64], bits_out: &mut [u64]) {
            let nbits_out = &mut nbits_out[..Self::LANES];
            let bits_out = &mut bits_out[..Self::LANES];
            // SAFETY: Slices hold 2 `u64` elements aligned to 8 bytes.
            unsafe {
                vst1q_u64(nbits_out.as_mut_ptr(), self.nbits);
                vst1q_u64(bits_out.as_mut_ptr(), self.bits);
            }
        }
    }

    impl Bits32 {
        #[inline(always)]
        fn from_raw(nbits: Vec32, bits: Vec32) -> Self {
            Self {
                nbits: nbits.0,
                bits: bits.0,
            }
        }

        #[inline(always)]
        fn merge(self) -> Bits64 {
            // SAFETY: AArch64 baseline includes NEON.
            unsafe {
                let nbits_lo32 =
                    vandq_u64(vreinterpretq_u64_u32(self.nbits), vdupq_n_u64(0xFFFF_FFFF));
                let bits_hi32 = vshlq_u64(
                    vshrq_n_u64::<32>(vreinterpretq_u64_u32(self.bits)),
                    vreinterpretq_s64_u64(nbits_lo32),
                );
                let bits_lo32 =
                    vandq_u64(vreinterpretq_u64_u32(self.bits), vdupq_n_u64(0xFFFF_FFFF));
                let nbits64 = vsraq_n_u64::<32>(nbits_lo32, vreinterpretq_u64_u32(self.nbits));
                let bits64 = vorrq_u64(bits_hi32, bits_lo32);
                Bits64 {
                    nbits: nbits64,
                    bits: bits64,
                }
            }
        }

        #[inline(always)]
        fn interleave(&mut self, low: Self) {
            // SAFETY: AArch64 baseline includes NEON.
            unsafe {
                self.bits = vorrq_u32(
                    vshlq_u32(self.bits, vreinterpretq_s32_u32(low.nbits)),
                    low.bits,
                );
                self.nbits = vaddq_u32(self.nbits, low.nbits);
            }
        }

        #[inline(always)]
        fn clip_to(&mut self, n: usize) {
            let n = n.min(4);
            const MASK: [u32; 8] = [!0u32, !0u32, !0u32, !0u32, 0, 0, 0, 0];
            // SAFETY: `4 - n <= 4`, so `MASK[4 - n..8 - n]` holds 4 valid `u32` elements.
            unsafe {
                let mask = vld1q_u32(MASK.as_ptr().add(4 - n));
                self.nbits = vandq_u32(mask, self.nbits);
                self.bits = vandq_u32(mask, self.bits);
            }
        }

        #[inline(always)]
        fn skip(&mut self, n: usize) {
            let n = n.min(4);
            const MASK: [u32; 8] = [0, 0, 0, 0, !0u32, !0u32, !0u32, !0u32];
            // SAFETY: `4 - n <= 4`, so `MASK[4 - n..8 - n]` holds 4 valid `u32` elements.
            unsafe {
                let mask = vld1q_u32(MASK.as_ptr().add(4 - n));
                self.nbits = vandq_u32(mask, self.nbits);
                self.bits = vandq_u32(mask, self.bits);
            }
        }
    }

    impl Bits16 {
        #[inline(always)]
        fn from_raw(nbits: Vec16, bits: Vec16) -> Self {
            Self {
                nbits: nbits.0,
                bits: bits.0,
            }
        }

        #[inline(always)]
        fn merge(self) -> Bits32 {
            // SAFETY: AArch64 baseline includes NEON.
            unsafe {
                let nbits_lo16 = vandq_u32(vreinterpretq_u32_u16(self.nbits), vdupq_n_u32(0xFFFF));
                let bits_hi16 = vshlq_u32(
                    vshrq_n_u32::<16>(vreinterpretq_u32_u16(self.bits)),
                    vreinterpretq_s32_u32(nbits_lo16),
                );
                let bits_lo16 = vandq_u32(vreinterpretq_u32_u16(self.bits), vdupq_n_u32(0xFFFF));
                let nbits32 = vsraq_n_u32::<16>(nbits_lo16, vreinterpretq_u32_u16(self.nbits));
                let bits32 = vorrq_u32(bits_hi16, bits_lo16);
                Bits32 {
                    nbits: nbits32,
                    bits: bits32,
                }
            }
        }

        #[inline(always)]
        fn interleave(&mut self, low: Self) {
            // SAFETY: AArch64 baseline includes NEON.
            unsafe {
                self.bits = vorrq_u16(
                    vshlq_u16(self.bits, vreinterpretq_s16_u16(low.nbits)),
                    low.bits,
                );
                self.nbits = vaddq_u16(self.nbits, low.nbits);
            }
        }

        #[inline(always)]
        fn clip_to(&mut self, n: usize) {
            let n = n.min(8);
            const MASK: [u16; 16] = [
                0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0, 0, 0, 0, 0, 0,
                0, 0,
            ];
            // SAFETY: `8 - n <= 8`, so `MASK[8 - n..16 - n]` holds 8 valid `u16` elements.
            unsafe {
                let mask = vld1q_u16(MASK.as_ptr().add(8 - n));
                self.nbits = vandq_u16(mask, self.nbits);
                self.bits = vandq_u16(mask, self.bits);
            }
        }

        #[inline(always)]
        fn skip(&mut self, n: usize) {
            let n = n.min(8);
            const MASK: [u16; 16] = [
                0, 0, 0, 0, 0, 0, 0, 0, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF,
                0xFFFF,
            ];
            // SAFETY: `8 - n <= 8`, so `MASK[8 - n..16 - n]` holds 8 valid `u16` elements.
            unsafe {
                let mask = vld1q_u16(MASK.as_ptr().add(8 - n));
                self.nbits = vandq_u16(mask, self.nbits);
                self.bits = vandq_u16(mask, self.bits);
            }
        }
    }

    #[inline(always)]
    fn store_pixels_i16(p: Vec16, dest: &mut [i16]) {
        p.store_i16(dest);
    }

    #[inline(always)]
    fn store_pixels_i32(p: Vec16, dest: &mut [i32]) {
        let (lo, hi) = p.upcast();
        lo.store_i32(dest);
        hi.store_i32(&mut dest[Vec32::LANES..]);
    }

    #[inline(always)]
    fn store_ycocg_i16(
        r: Vec16,
        g: Vec16,
        b: Vec16,
        y: &mut [i16],
        co: &mut [i16],
        cg: &mut [i16],
    ) {
        let co_v = r.sub(b);
        let tmp = b.add(co_v.signed_shift_right_1());
        let cg_v = g.sub(tmp);
        let y_v = tmp.add(cg_v.signed_shift_right_1());
        y_v.store_i16(y);
        co_v.store_i16(co);
        cg_v.store_i16(cg);
    }

    #[inline(always)]
    fn store_ycocg_i32(
        r: Vec16,
        g: Vec16,
        b: Vec16,
        y: &mut [i32],
        co: &mut [i32],
        cg: &mut [i32],
    ) {
        let (r_lo, r_hi) = r.upcast();
        let (g_lo, g_hi) = g.upcast();
        let (b_lo, b_hi) = b.upcast();
        let co_lo = r_lo.sub(b_lo);
        let tmp_lo = b_lo.add(co_lo.signed_shift_right_1());
        let cg_lo = g_lo.sub(tmp_lo);
        let y_lo = tmp_lo.add(cg_lo.signed_shift_right_1());
        let co_hi = r_hi.sub(b_hi);
        let tmp_hi = b_hi.add(co_hi.signed_shift_right_1());
        let cg_hi = g_hi.sub(tmp_hi);
        let y_hi = tmp_hi.add(cg_hi.signed_shift_right_1());
        y_lo.store_i32(y);
        co_lo.store_i32(co);
        cg_lo.store_i32(cg);
        y_hi.store_i32(&mut y[Vec32::LANES..]);
        co_hi.store_i32(&mut co[Vec32::LANES..]);
        cg_hi.store_i32(&mut cg[Vec32::LANES..]);
    }

    #[inline(always)]
    fn predict_pixels_16(
        pixels: &[i16],
        pixels_left: &[i16],
        pixels_top: &[i16],
        pixels_topleft: &[i16],
        residuals: &mut [u16],
    ) -> usize {
        let px = Vec16::load_i16(pixels);
        let left = Vec16::load_i16(pixels_left);
        let top = Vec16::load_i16(pixels_top);
        let topleft = Vec16::load_i16(pixels_topleft);
        let ac = left.sub(topleft);
        let ab = left.sub(top);
        let bc = top.sub(topleft);
        let grad = ac.add(top);
        let d = ab.xor(bc);
        let zero = Vec16::val(0);
        let clamp = zero.gt(d).if_then_else(top, left);
        let s = ac.xor(bc);
        let pred = zero.gt(s).if_then_else(grad, clamp);
        let res = px.sub(pred);
        let res_times_2 = res.add(res);
        let packed = zero
            .gt(res)
            .if_then_else(Vec16::val(u16::MAX).sub(res_times_2), res_times_2);
        packed.store(residuals);
        packed.eq(zero).count_prefix()
    }

    #[inline(always)]
    fn predict_pixels_32(
        pixels: &[i32],
        pixels_left: &[i32],
        pixels_top: &[i32],
        pixels_topleft: &[i32],
        residuals: &mut [u32],
    ) -> usize {
        let px = Vec32::load_i32(pixels);
        let left = Vec32::load_i32(pixels_left);
        let top = Vec32::load_i32(pixels_top);
        let topleft = Vec32::load_i32(pixels_topleft);
        let ac = left.sub(topleft);
        let ab = left.sub(top);
        let bc = top.sub(topleft);
        let grad = ac.add(top);
        let d = ab.xor(bc);
        let zero = Vec32::val(0);
        let clamp = zero.gt(d).if_then_else(top, left);
        let s = ac.xor(bc);
        let pred = zero.gt(s).if_then_else(grad, clamp);
        let res = px.sub(pred);
        let res_times_2 = res.add(res);
        let packed = zero
            .gt(res)
            .if_then_else(Vec32::val(u32::MAX).sub(res_times_2), res_times_2);
        packed.store(residuals);
        packed.eq(zero).count_prefix()
    }

    #[inline(always)]
    fn tokenize_u16(
        residuals: &[u16],
        token_out: &mut [u16; Vec16::LANES],
        nbits_out: &mut [u16; Vec16::LANES],
        bits_out: &mut [u16; Vec16::LANES],
    ) {
        let res = Vec16::load(residuals);
        let token = res.val_to_token();
        let nbits = token.sat_sub_u(Vec16::val(1));
        let bits = res.sat_sub_u(nbits.pow2());
        token.store(token_out);
        nbits.store(nbits_out);
        bits.store(bits_out);
    }

    #[inline(always)]
    fn tokenize_u32(
        residuals: &[u32],
        token_out: &mut [u16; Vec16::LANES],
        nbits_out: &mut [u32; Vec16::LANES],
        bits_out: &mut [u32; Vec16::LANES],
    ) {
        let res_lo = Vec32::load(residuals);
        let res_hi = Vec32::load(&residuals[Vec32::LANES..]);
        let token_lo = res_lo.val_to_token();
        let token_hi = res_hi.val_to_token();
        let nbits_lo = token_lo.sat_sub_u(Vec32::val(1));
        let nbits_hi = token_hi.sat_sub_u(Vec32::val(1));
        let bits_lo = res_lo.sat_sub_u(nbits_lo.pow2());
        let bits_hi = res_hi.sat_sub_u(nbits_hi.pow2());
        Vec16::from_two_32(token_lo, token_hi).store(token_out);
        nbits_lo.store(nbits_out);
        nbits_hi.store(&mut nbits_out[Vec32::LANES..]);
        bits_lo.store(bits_out);
        bits_hi.store(&mut bits_out[Vec32::LANES..]);
    }

    #[inline(always)]
    fn huffman_up_to_13(
        tokens: &[u16; Vec16::LANES],
        raw_nbits_simd: &[u8; 16],
        raw_bits_simd: &[u8; 16],
        nbits_out: &mut [u16; Vec16::LANES],
        bits_out: &mut [u16; Vec16::LANES],
    ) {
        let tok = Vec16::load(tokens).prepare_for_u8_lookup();
        tok.u8_lookup(raw_nbits_simd).store(nbits_out);
        tok.u8_lookup(raw_bits_simd).store(bits_out);
    }

    #[inline(always)]
    fn huffman_14(
        tokens: &[u16; Vec16::LANES],
        raw_nbits_simd: &[u8; 16],
        raw_bits_simd: &[u8; 16],
        nbits_out: &mut [u16; Vec16::LANES],
        bits_out: &mut [u16; Vec16::LANES],
    ) {
        let tok = Vec16::load(tokens);
        let tok_index = tok.min(Vec16::val(15)).prepare_for_u8_lookup();
        let huff_bits_pre = tok_index.u8_lookup(raw_bits_simd);
        let needs_high_bit = tok.eq(Vec16::val(16));
        let huff_bits =
            needs_high_bit.if_then_else(huff_bits_pre.or(Vec16::val(128)), huff_bits_pre);
        huff_bits.store(bits_out);
        tok_index.u8_lookup(raw_nbits_simd).store(nbits_out);
    }

    #[inline(always)]
    fn huffman_above_14(
        tokens: &[u16; Vec16::LANES],
        raw_nbits_simd: &[u8; 16],
        raw_bits_simd: &[u8; 16],
        nbits_out: &mut [u16; Vec16::LANES],
        bits_out: &mut [u16; Vec16::LANES],
    ) {
        let tok = Vec16::load(tokens);
        let above = tok.gt(Vec16::val(12));
        let remap_tok = above.if_then_else(tok.hadd(Vec16::val(13)), tok);
        let tok_index = remap_tok.prepare_for_u8_lookup();
        let huff_bits_pre = tok_index.u8_lookup(raw_bits_simd);
        let needs_high_bit = above.and(tok.eq(tok.and(Vec16::val(0xFFFE))));
        let huff_bits =
            needs_high_bit.if_then_else(huff_bits_pre.or(Vec16::val(128)), huff_bits_pre);
        huff_bits.store(bits_out);
        tok_index.u8_lookup(raw_nbits_simd).store(nbits_out);
    }

    #[inline(always)]
    fn store_up_to_8(
        nbits_tok: &[u16; Vec16::LANES],
        bits_tok: &[u16; Vec16::LANES],
        nbits_huff: &[u16; Vec16::LANES],
        bits_huff: &[u16; Vec16::LANES],
        n: usize,
        skip: usize,
    ) -> Bits32 {
        let mut bits = Bits16::from_raw(Vec16::load(nbits_tok), Vec16::load(bits_tok));
        let huff_bits = Bits16::from_raw(Vec16::load(nbits_huff), Vec16::load(bits_huff));
        bits.interleave(huff_bits);
        bits.clip_to(n);
        bits.skip(skip);
        bits.merge()
    }

    #[inline(always)]
    fn store_up_to_14(
        nbits_tok: &[u16; Vec16::LANES],
        bits_tok: &[u16; Vec16::LANES],
        nbits_huff: &[u16; Vec16::LANES],
        bits_huff: &[u16; Vec16::LANES],
        n: usize,
        skip: usize,
    ) -> [Bits32; 2] {
        let (bits_low, bits_hi) = Vec16::load(bits_tok).interleave(Vec16::load(bits_huff));
        let (nbits_low, nbits_hi) = Vec16::load(nbits_tok).interleave(Vec16::load(nbits_huff));
        let mut low = Bits16::from_raw(nbits_low, bits_low);
        let mut hi = Bits16::from_raw(nbits_hi, bits_hi);
        low.clip_to(2 * n);
        low.skip(2 * skip);
        hi.clip_to((2 * n).saturating_sub(Vec16::LANES));
        hi.skip((2 * skip).saturating_sub(Vec16::LANES));
        [low.merge(), hi.merge()]
    }

    #[inline(always)]
    fn store_above_14(
        nbits_tok: &[u32; Vec16::LANES],
        bits_tok: &[u32; Vec16::LANES],
        nbits_huff: &[u16; Vec16::LANES],
        bits_huff: &[u16; Vec16::LANES],
        n: usize,
        skip: usize,
    ) -> [Bits32; 2] {
        let mut bits_low = Bits32::from_raw(Vec32::load(nbits_tok), Vec32::load(bits_tok));
        let mut bits_hi = Bits32::from_raw(
            Vec32::load(&nbits_tok[Vec32::LANES..]),
            Vec32::load(&bits_tok[Vec32::LANES..]),
        );
        let (huff_bits_low, huff_bits_hi) = Vec16::load(bits_huff).upcast();
        let (huff_nbits_low, huff_nbits_hi) = Vec16::load(nbits_huff).upcast();
        bits_low.interleave(Bits32::from_raw(huff_nbits_low, huff_bits_low));
        bits_low.clip_to(n);
        bits_low.skip(skip);
        bits_hi.interleave(Bits32::from_raw(huff_nbits_hi, huff_bits_hi));
        bits_hi.clip_to(n.saturating_sub(Vec32::LANES));
        bits_hi.skip(skip.saturating_sub(Vec32::LANES));
        [bits_low, bits_hi]
    }

    #[inline(always)]
    fn store_to_writer<const N: usize>(bits: &[Bits32; N], output: &mut FastBitWriter) {
        let mut nbits64 = [0u64; 8];
        let mut bits64 = [0u64; 8];
        for (idx, b) in bits.iter().enumerate() {
            b.merge().store(
                &mut nbits64[idx * Bits64::LANES..],
                &mut bits64[idx * Bits64::LANES..],
            );
        }
        output.write_multiple(&nbits64[..N * Bits64::LANES], &bits64[..N * Bits64::LANES]);
    }

    impl FastLosslessBackend for NeonBackend {
        const CHUNK_SIZE: usize = 16;

        #[inline(always)]
        fn run_in_target<K: FastLosslessKernel<Self>>(self, kernel: K) -> K::Output {
            kernel.run(self)
        }

        #[inline(always)]
        fn fill_row_i16(
            self,
            nb_chans: usize,
            input_bytes: usize,
            big_endian: bool,
            rgba_row: &[u8],
            xs: usize,
            crow: &mut [&mut [i16]],
        ) {
            let mut x = 0usize;
            match (nb_chans, input_bytes) {
                (1, 1) => {
                    while x + Vec16::LANES <= xs {
                        let [l] = Vec16::load_g8(&rgba_row[x..]);
                        store_pixels_i16(l, &mut crow[0][x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_g8_tail(rgba_row, xs, x, crow[0]);
                }
                (1, _) => {
                    while x + Vec16::LANES <= xs {
                        let [mut l] = Vec16::load_g16(&rgba_row[2 * x..]);
                        if big_endian {
                            l.swap_endian();
                        }
                        store_pixels_i16(l, &mut crow[0][x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_g16_tail(rgba_row, xs, x, big_endian, crow[0]);
                }
                (2, 1) => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (luma, alpha) = (&mut *c0[0], &mut *rest[0]);
                    while x + Vec16::LANES <= xs {
                        let [l, a] = Vec16::load_ga8(&rgba_row[2 * x..]);
                        store_pixels_i16(l, &mut luma[x..]);
                        store_pixels_i16(a, &mut alpha[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_ga8_tail(rgba_row, xs, x, luma, alpha);
                }
                (2, _) => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (luma, alpha) = (&mut *c0[0], &mut *rest[0]);
                    while x + Vec16::LANES <= xs {
                        let [mut l, mut a] = Vec16::load_ga16(&rgba_row[4 * x..]);
                        if big_endian {
                            l.swap_endian();
                            a.swap_endian();
                        }
                        store_pixels_i16(l, &mut luma[x..]);
                        store_pixels_i16(a, &mut alpha[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_ga16_tail(rgba_row, xs, x, big_endian, luma, alpha);
                }
                (3, 1) => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (c1, c2) = rest.split_at_mut(1);
                    let (y, co, cg) = (&mut *c0[0], &mut *c1[0], &mut *c2[0]);
                    while x + Vec16::LANES <= xs {
                        let [r, g, b] = Vec16::load_rgb8(&rgba_row[3 * x..]);
                        store_ycocg_i16(r, g, b, &mut y[x..], &mut co[x..], &mut cg[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_rgb8_tail(rgba_row, xs, x, y, co, cg);
                }
                (3, _) => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (c1, c2) = rest.split_at_mut(1);
                    let (y, co, cg) = (&mut *c0[0], &mut *c1[0], &mut *c2[0]);
                    while x + Vec16::LANES <= xs {
                        let [mut r, mut g, mut b] = Vec16::load_rgb16(&rgba_row[6 * x..]);
                        if big_endian {
                            r.swap_endian();
                            g.swap_endian();
                            b.swap_endian();
                        }
                        store_ycocg_i16(r, g, b, &mut y[x..], &mut co[x..], &mut cg[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_rgb16_tail(rgba_row, xs, x, big_endian, y, co, cg);
                }
                (_, 1) => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (c1, rest) = rest.split_at_mut(1);
                    let (c2, c3) = rest.split_at_mut(1);
                    let (y, co, cg, alpha) = (&mut *c0[0], &mut *c1[0], &mut *c2[0], &mut *c3[0]);
                    while x + Vec16::LANES <= xs {
                        let [r, g, b, a] = Vec16::load_rgba8(&rgba_row[4 * x..]);
                        store_ycocg_i16(r, g, b, &mut y[x..], &mut co[x..], &mut cg[x..]);
                        store_pixels_i16(a, &mut alpha[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_rgba8_tail(rgba_row, xs, x, y, co, cg, alpha);
                }
                (_, _) => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (c1, rest) = rest.split_at_mut(1);
                    let (c2, c3) = rest.split_at_mut(1);
                    let (y, co, cg, alpha) = (&mut *c0[0], &mut *c1[0], &mut *c2[0], &mut *c3[0]);
                    while x + Vec16::LANES <= xs {
                        let [mut r, mut g, mut b, mut a] = Vec16::load_rgba16(&rgba_row[8 * x..]);
                        if big_endian {
                            r.swap_endian();
                            g.swap_endian();
                            b.swap_endian();
                            a.swap_endian();
                        }
                        store_ycocg_i16(r, g, b, &mut y[x..], &mut co[x..], &mut cg[x..]);
                        store_pixels_i16(a, &mut alpha[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_rgba16_tail(rgba_row, xs, x, big_endian, y, co, cg, alpha);
                }
            }
        }

        #[inline(always)]
        fn fill_row_i32(
            self,
            nb_chans: usize,
            big_endian: bool,
            rgba_row: &[u8],
            xs: usize,
            crow: &mut [&mut [i32]],
        ) {
            let mut x = 0usize;
            match nb_chans {
                1 => {
                    while x + Vec16::LANES <= xs {
                        let [mut l] = Vec16::load_g16(&rgba_row[2 * x..]);
                        if big_endian {
                            l.swap_endian();
                        }
                        store_pixels_i32(l, &mut crow[0][x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_g16_tail(rgba_row, xs, x, big_endian, crow[0]);
                }
                2 => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (luma, alpha) = (&mut *c0[0], &mut *rest[0]);
                    while x + Vec16::LANES <= xs {
                        let [mut l, mut a] = Vec16::load_ga16(&rgba_row[4 * x..]);
                        if big_endian {
                            l.swap_endian();
                            a.swap_endian();
                        }
                        store_pixels_i32(l, &mut luma[x..]);
                        store_pixels_i32(a, &mut alpha[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_ga16_tail(rgba_row, xs, x, big_endian, luma, alpha);
                }
                3 => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (c1, c2) = rest.split_at_mut(1);
                    let (y, co, cg) = (&mut *c0[0], &mut *c1[0], &mut *c2[0]);
                    while x + Vec16::LANES <= xs {
                        let [mut r, mut g, mut b] = Vec16::load_rgb16(&rgba_row[6 * x..]);
                        if big_endian {
                            r.swap_endian();
                            g.swap_endian();
                            b.swap_endian();
                        }
                        store_ycocg_i32(r, g, b, &mut y[x..], &mut co[x..], &mut cg[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_rgb16_tail(rgba_row, xs, x, big_endian, y, co, cg);
                }
                _ => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (c1, rest) = rest.split_at_mut(1);
                    let (c2, c3) = rest.split_at_mut(1);
                    let (y, co, cg, alpha) = (&mut *c0[0], &mut *c1[0], &mut *c2[0], &mut *c3[0]);
                    while x + Vec16::LANES <= xs {
                        let [mut r, mut g, mut b, mut a] = Vec16::load_rgba16(&rgba_row[8 * x..]);
                        if big_endian {
                            r.swap_endian();
                            g.swap_endian();
                            b.swap_endian();
                            a.swap_endian();
                        }
                        store_ycocg_i32(r, g, b, &mut y[x..], &mut co[x..], &mut cg[x..]);
                        store_pixels_i32(a, &mut alpha[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_rgba16_tail(rgba_row, xs, x, big_endian, y, co, cg, alpha);
                }
            }
        }

        #[inline(always)]
        fn predict_chunk_i16(
            self,
            row: &[i16],
            row_left: &[i16],
            row_top: &[i16],
            row_topleft: &[i16],
            residuals: &mut [u16],
        ) -> usize {
            let mut prefix_size = 0usize;
            let mut required = 0usize;
            let mut ix = 0usize;
            while ix < Self::CHUNK_SIZE {
                let c = predict_pixels_16(
                    &row[ix..],
                    &row_left[ix..],
                    &row_top[ix..],
                    &row_topleft[ix..],
                    &mut residuals[ix..],
                );
                if prefix_size == required {
                    prefix_size += c;
                }
                required += Vec16::LANES;
                ix += Vec16::LANES;
            }
            prefix_size
        }

        #[inline(always)]
        fn predict_chunk_i32(
            self,
            row: &[i32],
            row_left: &[i32],
            row_top: &[i32],
            row_topleft: &[i32],
            residuals: &mut [u32],
        ) -> usize {
            let mut prefix_size = 0usize;
            let mut required = 0usize;
            let mut ix = 0usize;
            while ix < Self::CHUNK_SIZE {
                let c = predict_pixels_32(
                    &row[ix..],
                    &row_left[ix..],
                    &row_top[ix..],
                    &row_topleft[ix..],
                    &mut residuals[ix..],
                );
                if prefix_size == required {
                    prefix_size += c;
                }
                required += Vec32::LANES;
                ix += Vec32::LANES;
            }
            prefix_size
        }

        #[inline(always)]
        fn encode_chunk_u16(
            self,
            depth_kind: DepthKind,
            residuals: &[u16],
            n: usize,
            skip: usize,
            _code: &PrefixCode,
            raw_nbits_simd: &[u8; 16],
            raw_bits_simd: &[u8; 16],
            output: &mut FastBitWriter,
        ) {
            let mut bits = [0u16; Vec16::LANES];
            let mut nbits = [0u16; Vec16::LANES];
            let mut bits_huff = [0u16; Vec16::LANES];
            let mut nbits_huff = [0u16; Vec16::LANES];
            let mut token = [0u16; Vec16::LANES];
            match depth_kind {
                DepthKind::UpTo8 => {
                    let mut out = [Bits32::from_raw(Vec32::val(0), Vec32::val(0)); 2];
                    for (slot, i) in (0..Self::CHUNK_SIZE).step_by(Vec16::LANES).enumerate() {
                        tokenize_u16(&residuals[i..], &mut token, &mut nbits, &mut bits);
                        huffman_up_to_13(
                            &token,
                            raw_nbits_simd,
                            raw_bits_simd,
                            &mut nbits_huff,
                            &mut bits_huff,
                        );
                        out[slot] = store_up_to_8(
                            &nbits,
                            &bits,
                            &nbits_huff,
                            &bits_huff,
                            n.saturating_sub(i),
                            skip.saturating_sub(i),
                        );
                    }
                    store_to_writer(&out, output);
                }
                DepthKind::From9To13 => {
                    let mut out = [Bits32::from_raw(Vec32::val(0), Vec32::val(0)); 4];
                    for (slot, i) in (0..Self::CHUNK_SIZE).step_by(Vec16::LANES).enumerate() {
                        tokenize_u16(&residuals[i..], &mut token, &mut nbits, &mut bits);
                        huffman_up_to_13(
                            &token,
                            raw_nbits_simd,
                            raw_bits_simd,
                            &mut nbits_huff,
                            &mut bits_huff,
                        );
                        let pair = store_up_to_14(
                            &nbits,
                            &bits,
                            &nbits_huff,
                            &bits_huff,
                            n.saturating_sub(i),
                            skip.saturating_sub(i),
                        );
                        out[2 * slot] = pair[0];
                        out[2 * slot + 1] = pair[1];
                    }
                    store_to_writer(&out, output);
                }
                DepthKind::Exactly14 => {
                    let mut out = [Bits32::from_raw(Vec32::val(0), Vec32::val(0)); 4];
                    for (slot, i) in (0..Self::CHUNK_SIZE).step_by(Vec16::LANES).enumerate() {
                        tokenize_u16(&residuals[i..], &mut token, &mut nbits, &mut bits);
                        huffman_14(
                            &token,
                            raw_nbits_simd,
                            raw_bits_simd,
                            &mut nbits_huff,
                            &mut bits_huff,
                        );
                        let pair = store_up_to_14(
                            &nbits,
                            &bits,
                            &nbits_huff,
                            &bits_huff,
                            n.saturating_sub(i),
                            skip.saturating_sub(i),
                        );
                        out[2 * slot] = pair[0];
                        out[2 * slot + 1] = pair[1];
                    }
                    store_to_writer(&out, output);
                }
            }
        }

        #[inline(always)]
        fn encode_chunk_u32(
            self,
            residuals: &[u32],
            n: usize,
            skip: usize,
            _code: &PrefixCode,
            raw_nbits_simd: &[u8; 16],
            raw_bits_simd: &[u8; 16],
            output: &mut FastBitWriter,
        ) {
            let mut bits = [0u32; Vec16::LANES];
            let mut nbits = [0u32; Vec16::LANES];
            let mut bits_huff = [0u16; Vec16::LANES];
            let mut nbits_huff = [0u16; Vec16::LANES];
            let mut token = [0u16; Vec16::LANES];
            let mut out = [Bits32::from_raw(Vec32::val(0), Vec32::val(0)); 4];
            for (slot, i) in (0..Self::CHUNK_SIZE).step_by(Vec16::LANES).enumerate() {
                tokenize_u32(&residuals[i..], &mut token, &mut nbits, &mut bits);
                huffman_above_14(
                    &token,
                    raw_nbits_simd,
                    raw_bits_simd,
                    &mut nbits_huff,
                    &mut bits_huff,
                );
                let pair = store_above_14(
                    &nbits,
                    &bits,
                    &nbits_huff,
                    &bits_huff,
                    n.saturating_sub(i),
                    skip.saturating_sub(i),
                );
                out[2 * slot] = pair[0];
                out[2 * slot + 1] = pair[1];
            }
            store_to_writer(&out, output);
        }
    }

    // Miri does not emulate target-specific SIMD intrinsics.
    #[cfg(all(test, not(miri)))]
    mod tests {
        use super::*;
        use std::panic::{AssertUnwindSafe, catch_unwind};

        fn assert_panics<F: FnOnce()>(label: &str, f: F) {
            assert!(
                catch_unwind(AssertUnwindSafe(f)).is_err(),
                "{label} must panic on short slice"
            );
        }

        #[test]
        fn neon_simd_loads_and_stores_reject_short_slices() {
            assert_panics("Vec32::load", || {
                let _ = Vec32::load(&[0u32; Vec32::LANES - 1]);
            });
            assert_panics("Vec32::load_i32", || {
                let _ = Vec32::load_i32(&[0i32; Vec32::LANES - 1]);
            });
            assert_panics("Vec32::store", || {
                let mut out = [0u32; Vec32::LANES - 1];
                Vec32::val(1).store(&mut out);
            });
            assert_panics("Vec32::store_i32", || {
                let mut out = [0i32; Vec32::LANES - 1];
                Vec32::val(1).store_i32(&mut out);
            });

            assert_panics("Vec16::load", || {
                let _ = Vec16::load(&[0u16; Vec16::LANES - 1]);
            });
            assert_panics("Vec16::load_i16", || {
                let _ = Vec16::load_i16(&[0i16; Vec16::LANES - 1]);
            });
            assert_panics("Vec16::store", || {
                let mut out = [0u16; Vec16::LANES - 1];
                Vec16::val(1).store(&mut out);
            });
            assert_panics("Vec16::store_i16", || {
                let mut out = [0i16; Vec16::LANES - 1];
                Vec16::val(1).store_i16(&mut out);
            });

            assert_panics("Vec16::load_g8", || {
                let _ = Vec16::load_g8(&[0u8; 7]);
            });
            assert_panics("Vec16::load_g16", || {
                let _ = Vec16::load_g16(&[0u8; 15]);
            });
            assert_panics("Vec16::load_ga8", || {
                let _ = Vec16::load_ga8(&[0u8; 15]);
            });
            assert_panics("Vec16::load_ga16", || {
                let _ = Vec16::load_ga16(&[0u8; 31]);
            });
            assert_panics("Vec16::load_rgb8", || {
                let _ = Vec16::load_rgb8(&[0u8; 23]);
            });
            assert_panics("Vec16::load_rgb16", || {
                let _ = Vec16::load_rgb16(&[0u8; 47]);
            });
            assert_panics("Vec16::load_rgba8", || {
                let _ = Vec16::load_rgba8(&[0u8; 31]);
            });
            assert_panics("Vec16::load_rgba16", || {
                let _ = Vec16::load_rgba16(&[0u8; 63]);
            });

            let b64 = Bits32::from_raw(Vec32::val(0), Vec32::val(0)).merge();
            assert_panics("Bits64::store (short nbits_out)", || {
                let mut nbits = [0u64; Bits64::LANES - 1];
                let mut bits = [0u64; Bits64::LANES];
                b64.store(&mut nbits, &mut bits);
            });
            assert_panics("Bits64::store (short bits_out)", || {
                let mut nbits = [0u64; Bits64::LANES];
                let mut bits = [0u64; Bits64::LANES - 1];
                b64.store(&mut nbits, &mut bits);
            });
        }
    }
}

#[cfg(target_arch = "x86_64")]
pub mod avx2 {
    use super::*;
    use core::arch::x86_64::*;

    /// AVX2 backend (`FJXL_AVX2`, `kLogChunkSize = 4`, `kChunkSize = 16`).
    /// Constructed only after run-time AVX2 detection through `hwy::encoder_target()`.
    #[derive(Clone, Copy)]
    pub struct Avx2Backend(());

    impl Avx2Backend {
        /// Creates the capability token after run-time AVX/AVX2 detection.
        pub fn new() -> Option<Self> {
            (std::is_x86_feature_detected!("avx") && std::is_x86_feature_detected!("avx2"))
                .then_some(Self(()))
        }
    }

    #[target_feature(enable = "avx,avx2")]
    fn run_with_avx2<K: FastLosslessKernel<Avx2Backend>>(
        backend: Avx2Backend,
        kernel: K,
    ) -> K::Output {
        kernel.run(backend)
    }

    #[derive(Clone, Copy)]
    struct Mask32(__m256i);

    #[derive(Clone, Copy)]
    struct Vec32(__m256i);

    #[derive(Clone, Copy)]
    struct Mask16(__m256i);

    #[derive(Clone, Copy)]
    struct Vec16(__m256i);

    #[derive(Clone, Copy)]
    struct Bits64 {
        nbits: __m256i,
        bits: __m256i,
    }

    #[derive(Clone, Copy)]
    struct Bits32 {
        nbits: __m256i,
        bits: __m256i,
    }

    #[derive(Clone, Copy)]
    struct Bits16 {
        nbits: __m256i,
        bits: __m256i,
    }

    // SAFETY (all `unsafe` blocks below): `Avx2Backend` is only constructed after
    // run-time `avx` + `avx2` detection and every kernel executes inside
    // `#[target_feature(enable = "avx,avx2")]` via `run_in_target`.
    impl Mask32 {
        #[inline(always)]
        fn if_then_else(self, if_true: Vec32, if_false: Vec32) -> Vec32 {
            Vec32(unsafe { _mm256_blendv_epi8(if_false.0, if_true.0, self.0) })
        }

        #[inline(always)]
        fn count_prefix(self) -> usize {
            let m = unsafe { _mm256_movemask_ps(_mm256_castsi256_ps(self.0)) } as u8;
            (!(m as u64)).trailing_zeros() as usize
        }
    }

    impl Vec32 {
        const LANES: usize = 8;

        #[inline(always)]
        fn load(data: &[u32]) -> Self {
            let data = &data[..Self::LANES];
            Self(unsafe { _mm256_loadu_si256(data.as_ptr().cast::<__m256i>()) })
        }

        #[inline(always)]
        fn load_i32(data: &[i32]) -> Self {
            let data = &data[..Self::LANES];
            Self(unsafe { _mm256_loadu_si256(data.as_ptr().cast::<__m256i>()) })
        }

        #[inline(always)]
        fn store(self, data: &mut [u32]) {
            let data = &mut data[..Self::LANES];
            unsafe { _mm256_storeu_si256(data.as_mut_ptr().cast::<__m256i>(), self.0) }
        }

        #[inline(always)]
        fn store_i32(self, data: &mut [i32]) {
            let data = &mut data[..Self::LANES];
            unsafe { _mm256_storeu_si256(data.as_mut_ptr().cast::<__m256i>(), self.0) }
        }

        #[inline(always)]
        fn val(v: u32) -> Self {
            Self(unsafe { _mm256_set1_epi32(v as i32) })
        }

        #[inline(always)]
        fn val_to_token(self) -> Self {
            unsafe {
                let f32v = _mm256_castps_si256(_mm256_cvtepi32_ps(self.0));
                Self(_mm256_max_epi32(
                    _mm256_setzero_si256(),
                    _mm256_sub_epi32(_mm256_srli_epi32::<23>(f32v), _mm256_set1_epi32(126)),
                ))
            }
        }

        #[inline(always)]
        fn sat_sub_u(self, to_subtract: Self) -> Self {
            Self(unsafe {
                _mm256_sub_epi32(_mm256_max_epu32(self.0, to_subtract.0), to_subtract.0)
            })
        }

        #[inline(always)]
        fn sub(self, to_subtract: Self) -> Self {
            Self(unsafe { _mm256_sub_epi32(self.0, to_subtract.0) })
        }

        #[inline(always)]
        fn add(self, oth: Self) -> Self {
            Self(unsafe { _mm256_add_epi32(self.0, oth.0) })
        }

        #[inline(always)]
        fn xor(self, oth: Self) -> Self {
            Self(unsafe { _mm256_xor_si256(self.0, oth.0) })
        }

        #[inline(always)]
        fn pow2(self) -> Self {
            Self(unsafe { _mm256_sllv_epi32(_mm256_set1_epi32(1), self.0) })
        }

        #[inline(always)]
        fn eq(self, oth: Self) -> Mask32 {
            Mask32(unsafe { _mm256_cmpeq_epi32(self.0, oth.0) })
        }

        #[inline(always)]
        fn gt(self, oth: Self) -> Mask32 {
            Mask32(unsafe { _mm256_cmpgt_epi32(self.0, oth.0) })
        }

        #[inline(always)]
        fn signed_shift_right_1(self) -> Self {
            Self(unsafe { _mm256_srai_epi32::<1>(self.0) })
        }
    }

    impl Mask16 {
        #[inline(always)]
        fn if_then_else(self, if_true: Vec16, if_false: Vec16) -> Vec16 {
            Vec16(unsafe { _mm256_blendv_epi8(if_false.0, if_true.0, self.0) })
        }

        #[inline(always)]
        fn and(self, oth: Self) -> Self {
            Self(unsafe { _mm256_and_si256(self.0, oth.0) })
        }

        #[inline(always)]
        fn count_prefix(self) -> usize {
            let m = unsafe { _mm256_movemask_epi8(self.0) } as u32;
            (!(m as u64)).trailing_zeros() as usize / 2
        }
    }

    impl Vec16 {
        const LANES: usize = 16;

        #[inline(always)]
        fn load(data: &[u16]) -> Self {
            let data = &data[..Self::LANES];
            Self(unsafe { _mm256_loadu_si256(data.as_ptr().cast::<__m256i>()) })
        }

        #[inline(always)]
        fn load_i16(data: &[i16]) -> Self {
            let data = &data[..Self::LANES];
            Self(unsafe { _mm256_loadu_si256(data.as_ptr().cast::<__m256i>()) })
        }

        #[inline(always)]
        fn store(self, data: &mut [u16]) {
            let data = &mut data[..Self::LANES];
            unsafe { _mm256_storeu_si256(data.as_mut_ptr().cast::<__m256i>(), self.0) }
        }

        #[inline(always)]
        fn store_i16(self, data: &mut [i16]) {
            let data = &mut data[..Self::LANES];
            unsafe { _mm256_storeu_si256(data.as_mut_ptr().cast::<__m256i>(), self.0) }
        }

        #[inline(always)]
        fn val(v: u16) -> Self {
            Self(unsafe { _mm256_set1_epi16(v as i16) })
        }

        #[inline(always)]
        fn from_two_32(lo: Vec32, hi: Vec32) -> Self {
            unsafe {
                let tmp = _mm256_packus_epi32(lo.0, hi.0);
                Self(_mm256_permute4x64_epi64::<0b11011000>(tmp))
            }
        }

        #[inline(always)]
        fn val_to_token(self) -> Self {
            unsafe {
                let ff00 = _mm256_set1_epi16(0xFF00u16 as i16);
                let low_nib = _mm256_set1_epi16(0xF);
                let nibble0 = _mm256_or_si256(_mm256_and_si256(self.0, low_nib), ff00);
                let nibble1 = _mm256_or_si256(
                    _mm256_and_si256(_mm256_srli_epi16::<4>(self.0), low_nib),
                    ff00,
                );
                let nibble2 = _mm256_or_si256(
                    _mm256_and_si256(_mm256_srli_epi16::<8>(self.0), low_nib),
                    ff00,
                );
                let nibble3 = _mm256_or_si256(_mm256_srli_epi16::<12>(self.0), ff00);

                let lut0 = _mm256_broadcastsi128_si256(_mm_setr_epi8(
                    0, 1, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4,
                ));
                let lut1 = _mm256_broadcastsi128_si256(_mm_setr_epi8(
                    0, 5, 6, 6, 7, 7, 7, 7, 8, 8, 8, 8, 8, 8, 8, 8,
                ));
                let lut2 = _mm256_broadcastsi128_si256(_mm_setr_epi8(
                    0, 9, 10, 10, 11, 11, 11, 11, 12, 12, 12, 12, 12, 12, 12, 12,
                ));
                let lut3 = _mm256_broadcastsi128_si256(_mm_setr_epi8(
                    0, 13, 14, 14, 15, 15, 15, 15, 16, 16, 16, 16, 16, 16, 16, 16,
                ));

                let token0 = _mm256_shuffle_epi8(lut0, nibble0);
                let token1 = _mm256_shuffle_epi8(lut1, nibble1);
                let token2 = _mm256_shuffle_epi8(lut2, nibble2);
                let token3 = _mm256_shuffle_epi8(lut3, nibble3);

                let token = _mm256_max_epi16(
                    _mm256_max_epi16(token0, token1),
                    _mm256_max_epi16(token2, token3),
                );
                Self(token)
            }
        }

        #[inline(always)]
        fn sat_sub_u(self, to_subtract: Self) -> Self {
            Self(unsafe { _mm256_subs_epu16(self.0, to_subtract.0) })
        }

        #[inline(always)]
        fn sub(self, to_subtract: Self) -> Self {
            Self(unsafe { _mm256_sub_epi16(self.0, to_subtract.0) })
        }

        #[inline(always)]
        fn add(self, oth: Self) -> Self {
            Self(unsafe { _mm256_add_epi16(self.0, oth.0) })
        }

        #[inline(always)]
        fn min(self, oth: Self) -> Self {
            Self(unsafe { _mm256_min_epu16(self.0, oth.0) })
        }

        #[inline(always)]
        fn eq(self, oth: Self) -> Mask16 {
            Mask16(unsafe { _mm256_cmpeq_epi16(self.0, oth.0) })
        }

        #[inline(always)]
        fn gt(self, oth: Self) -> Mask16 {
            Mask16(unsafe { _mm256_cmpgt_epi16(self.0, oth.0) })
        }

        #[inline(always)]
        fn pow2(self) -> Self {
            unsafe {
                let pow2_lo_lut = _mm256_broadcastsi128_si256(_mm_setr_epi8(
                    1,
                    2,
                    4,
                    8,
                    16,
                    32,
                    64,
                    0x80u8 as i8,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                ));
                let pow2_hi_lut = _mm256_broadcastsi128_si256(_mm_setr_epi8(
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    1,
                    2,
                    4,
                    8,
                    16,
                    32,
                    64,
                    0x80u8 as i8,
                ));
                let masked = _mm256_or_si256(self.0, _mm256_set1_epi16(0xFF00u16 as i16));
                let pow2_lo = _mm256_shuffle_epi8(pow2_lo_lut, masked);
                let pow2_hi = _mm256_shuffle_epi8(pow2_hi_lut, masked);
                Self(_mm256_or_si256(_mm256_slli_epi16::<8>(pow2_hi), pow2_lo))
            }
        }

        #[inline(always)]
        fn or(self, oth: Self) -> Self {
            Self(unsafe { _mm256_or_si256(self.0, oth.0) })
        }

        #[inline(always)]
        fn xor(self, oth: Self) -> Self {
            Self(unsafe { _mm256_xor_si256(self.0, oth.0) })
        }

        #[inline(always)]
        fn and(self, oth: Self) -> Self {
            Self(unsafe { _mm256_and_si256(self.0, oth.0) })
        }

        #[inline(always)]
        fn hadd(self, oth: Self) -> Self {
            Self(unsafe { _mm256_srai_epi16::<1>(_mm256_add_epi16(self.0, oth.0)) })
        }

        #[inline(always)]
        fn prepare_for_u8_lookup(self) -> Self {
            Self(unsafe { _mm256_or_si256(self.0, _mm256_set1_epi16(0xFF00u16 as i16)) })
        }

        #[inline(always)]
        fn u8_lookup(self, table: &[u8; 16]) -> Self {
            unsafe {
                let lut =
                    _mm256_broadcastsi128_si256(_mm_loadu_si128(table.as_ptr().cast::<__m128i>()));
                Self(_mm256_shuffle_epi8(lut, self.0))
            }
        }

        #[inline(always)]
        fn interleave(self, low: Self) -> (Self, Self) {
            unsafe {
                let v02 = _mm256_unpacklo_epi16(low.0, self.0);
                let v13 = _mm256_unpackhi_epi16(low.0, self.0);
                (
                    Self(_mm256_permute2x128_si256::<0x20>(v02, v13)),
                    Self(_mm256_permute2x128_si256::<0x31>(v02, v13)),
                )
            }
        }

        #[inline(always)]
        fn upcast(self) -> (Vec32, Vec32) {
            unsafe {
                let v02 = _mm256_unpacklo_epi16(self.0, _mm256_setzero_si256());
                let v13 = _mm256_unpackhi_epi16(self.0, _mm256_setzero_si256());
                (
                    Vec32(_mm256_permute2x128_si256::<0x20>(v02, v13)),
                    Vec32(_mm256_permute2x128_si256::<0x31>(v02, v13)),
                )
            }
        }

        #[inline(always)]
        fn signed_shift_right_1(self) -> Self {
            Self(unsafe { _mm256_srai_epi16::<1>(self.0) })
        }

        #[inline(always)]
        fn load_g8(data: &[u8]) -> [Self; 1] {
            let data = &data[..16];
            unsafe {
                let bytes = _mm_loadu_si128(data.as_ptr().cast::<__m128i>());
                [Self(_mm256_cvtepu8_epi16(bytes))]
            }
        }

        #[inline(always)]
        fn load_g16(data: &[u8]) -> [Self; 1] {
            let data = &data[..32];
            [Self(unsafe {
                _mm256_loadu_si256(data.as_ptr().cast::<__m256i>())
            })]
        }

        #[inline(always)]
        fn load_ga8(data: &[u8]) -> [Self; 2] {
            let data = &data[..32];
            unsafe {
                let bytes = _mm256_loadu_si256(data.as_ptr().cast::<__m256i>());
                let gray = _mm256_and_si256(bytes, _mm256_set1_epi16(0xFF));
                let alpha = _mm256_srli_epi16::<8>(bytes);
                [Self(gray), Self(alpha)]
            }
        }

        #[inline(always)]
        fn load_ga16(data: &[u8]) -> [Self; 2] {
            let data = &data[..64];
            unsafe {
                let bytes1 = _mm256_loadu_si256(data.as_ptr().cast::<__m256i>());
                let bytes2 = _mm256_loadu_si256(data.as_ptr().add(32).cast::<__m256i>());
                let g_mask = _mm256_set1_epi32(0xFFFF);
                let g = _mm256_permute4x64_epi64::<0b11011000>(_mm256_packus_epi32(
                    _mm256_and_si256(bytes1, g_mask),
                    _mm256_and_si256(bytes2, g_mask),
                ));
                let a = _mm256_permute4x64_epi64::<0b11011000>(_mm256_packus_epi32(
                    _mm256_srli_epi32::<16>(bytes1),
                    _mm256_srli_epi32::<16>(bytes2),
                ));
                [Self(g), Self(a)]
            }
        }

        #[inline(always)]
        fn load_rgb8(data: &[u8]) -> [Self; 3] {
            let data = &data[..48];
            unsafe {
                let bytes0 = _mm_loadu_si128(data.as_ptr().cast::<__m128i>());
                let bytes1 = _mm_loadu_si128(data.as_ptr().add(16).cast::<__m128i>());
                let bytes2 = _mm_loadu_si128(data.as_ptr().add(32).cast::<__m128i>());

                let idx = _mm_setr_epi8(0, 3, 6, 9, 12, 15, 2, 5, 8, 11, 14, 1, 4, 7, 10, 13);
                let r6b5g5_0 = _mm_shuffle_epi8(bytes0, idx);
                let g6r5b5_1 = _mm_shuffle_epi8(bytes1, idx);
                let b6g5r5_2 = _mm_shuffle_epi8(bytes2, idx);

                let mask010 = _mm_setr_epi8(0, 0, 0, 0, 0, 0, -1, -1, -1, -1, -1, 0, 0, 0, 0, 0);
                let mask001 = _mm_setr_epi8(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -1, -1, -1, -1, -1);

                let b2g2b1 = _mm_blendv_epi8(b6g5r5_2, g6r5b5_1, mask001);
                let b2b0b1 = _mm_blendv_epi8(b2g2b1, r6b5g5_0, mask010);

                let r0r1b1 = _mm_blendv_epi8(r6b5g5_0, g6r5b5_1, mask010);
                let r0r1r2 = _mm_blendv_epi8(r0r1b1, b6g5r5_2, mask001);

                let g1r1g0 = _mm_blendv_epi8(g6r5b5_1, r6b5g5_0, mask001);
                let g1g2g0 = _mm_blendv_epi8(g1r1g0, b6g5r5_2, mask010);

                let g0g1g2 = _mm_alignr_epi8::<11>(g1g2g0, g1g2g0);
                let b0b1b2 = _mm_alignr_epi8::<6>(b2b0b1, b2b0b1);

                [
                    Self(_mm256_cvtepu8_epi16(r0r1r2)),
                    Self(_mm256_cvtepu8_epi16(g0g1g2)),
                    Self(_mm256_cvtepu8_epi16(b0b1b2)),
                ]
            }
        }

        #[inline(always)]
        fn load_rgb16(data: &[u8]) -> [Self; 3] {
            let data = &data[..96];
            unsafe {
                let load_and_split_lohi = |ptr: *const u8| {
                    let bytes = _mm256_loadu_si256(ptr.cast::<__m256i>());
                    let lo = _mm256_and_si256(bytes, _mm256_set1_epi16(0xFF));
                    let hi = _mm256_srli_epi16::<8>(bytes);
                    let packed = _mm256_packus_epi16(lo, hi);
                    _mm256_permute4x64_epi64::<0b11011000>(packed)
                };
                let bytes0 = load_and_split_lohi(data.as_ptr());
                let bytes1 = load_and_split_lohi(data.as_ptr().add(32));
                let bytes2 = load_and_split_lohi(data.as_ptr().add(64));

                let idx = _mm256_broadcastsi128_si256(_mm_setr_epi8(
                    0, 3, 6, 9, 12, 15, 2, 5, 8, 11, 14, 1, 4, 7, 10, 13,
                ));
                let r6b5g5_0 = _mm256_shuffle_epi8(bytes0, idx);
                let g6r5b5_1 = _mm256_shuffle_epi8(bytes1, idx);
                let b6g5r5_2 = _mm256_shuffle_epi8(bytes2, idx);

                let mask010 = _mm256_broadcastsi128_si256(_mm_setr_epi8(
                    0, 0, 0, 0, 0, 0, -1, -1, -1, -1, -1, 0, 0, 0, 0, 0,
                ));
                let mask001 = _mm256_broadcastsi128_si256(_mm_setr_epi8(
                    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -1, -1, -1, -1, -1,
                ));

                let b2g2b1 = _mm256_blendv_epi8(b6g5r5_2, g6r5b5_1, mask001);
                let b2b0b1 = _mm256_blendv_epi8(b2g2b1, r6b5g5_0, mask010);

                let r0r1b1 = _mm256_blendv_epi8(r6b5g5_0, g6r5b5_1, mask010);
                let r0r1r2 = _mm256_blendv_epi8(r0r1b1, b6g5r5_2, mask001);

                let g1r1g0 = _mm256_blendv_epi8(g6r5b5_1, r6b5g5_0, mask001);
                let g1g2g0 = _mm256_blendv_epi8(g1r1g0, b6g5r5_2, mask010);

                let g0g1g2 = _mm256_alignr_epi8::<11>(g1g2g0, g1g2g0);
                let b0b1b2 = _mm256_alignr_epi8::<6>(b2b0b1, b2b0b1);

                let combine_low_hi = |v: __m256i| {
                    let low = _mm256_extracti128_si256::<0>(v);
                    let hi = _mm256_extracti128_si256::<1>(v);
                    let low16 = _mm256_cvtepu8_epi16(low);
                    let hi16 = _mm256_cvtepu8_epi16(hi);
                    _mm256_or_si256(_mm256_slli_epi16::<8>(hi16), low16)
                };
                [
                    Self(combine_low_hi(r0r1r2)),
                    Self(combine_low_hi(g0g1g2)),
                    Self(combine_low_hi(b0b1b2)),
                ]
            }
        }

        #[inline(always)]
        fn load_rgba8(data: &[u8]) -> [Self; 4] {
            let data = &data[..64];
            unsafe {
                let bytes1 = _mm256_loadu_si256(data.as_ptr().cast::<__m256i>());
                let bytes2 = _mm256_loadu_si256(data.as_ptr().add(32).cast::<__m256i>());
                let rg_mask = _mm256_set1_epi32(0xFFFF);
                let rg = _mm256_permute4x64_epi64::<0b11011000>(_mm256_packus_epi32(
                    _mm256_and_si256(bytes1, rg_mask),
                    _mm256_and_si256(bytes2, rg_mask),
                ));
                let b_a = _mm256_permute4x64_epi64::<0b11011000>(_mm256_packus_epi32(
                    _mm256_srli_epi32::<16>(bytes1),
                    _mm256_srli_epi32::<16>(bytes2),
                ));
                let ff = _mm256_set1_epi16(0xFF);
                let r = _mm256_and_si256(rg, ff);
                let g = _mm256_srli_epi16::<8>(rg);
                let b = _mm256_and_si256(b_a, ff);
                let a = _mm256_srli_epi16::<8>(b_a);
                [Self(r), Self(g), Self(b), Self(a)]
            }
        }

        #[inline(always)]
        fn load_rgba16(data: &[u8]) -> [Self; 4] {
            let data = &data[..128];
            unsafe {
                let bytes0 = _mm256_loadu_si256(data.as_ptr().cast::<__m256i>());
                let bytes1 = _mm256_loadu_si256(data.as_ptr().add(32).cast::<__m256i>());
                let bytes2 = _mm256_loadu_si256(data.as_ptr().add(64).cast::<__m256i>());
                let bytes3 = _mm256_loadu_si256(data.as_ptr().add(96).cast::<__m256i>());

                let pack32 = |a: __m256i, b: __m256i| {
                    _mm256_permute4x64_epi64::<0b11011000>(_mm256_packus_epi32(a, b))
                };
                let mask = _mm256_set1_epi32(0xFFFF);
                let packlow32 = |a: __m256i, b: __m256i| {
                    pack32(_mm256_and_si256(a, mask), _mm256_and_si256(b, mask))
                };
                let packhi32 = |a: __m256i, b: __m256i| {
                    pack32(_mm256_srli_epi32::<16>(a), _mm256_srli_epi32::<16>(b))
                };

                let rb0 = packlow32(bytes0, bytes1);
                let rb1 = packlow32(bytes2, bytes3);
                let ga0 = packhi32(bytes0, bytes1);
                let ga1 = packhi32(bytes2, bytes3);

                let r = packlow32(rb0, rb1);
                let g = packlow32(ga0, ga1);
                let b = packhi32(rb0, rb1);
                let a = packhi32(ga0, ga1);
                [Self(r), Self(g), Self(b), Self(a)]
            }
        }

        #[inline(always)]
        fn swap_endian(&mut self) {
            unsafe {
                let indices = _mm256_broadcastsi128_si256(_mm_setr_epi8(
                    1, 0, 3, 2, 5, 4, 7, 6, 9, 8, 11, 10, 13, 12, 15, 14,
                ));
                self.0 = _mm256_shuffle_epi8(self.0, indices);
            }
        }
    }

    impl Bits64 {
        const LANES: usize = 4;

        #[inline(always)]
        fn store(self, nbits_out: &mut [u64], bits_out: &mut [u64]) {
            let nbits_out = &mut nbits_out[..Self::LANES];
            let bits_out = &mut bits_out[..Self::LANES];
            unsafe {
                _mm256_storeu_si256(nbits_out.as_mut_ptr().cast::<__m256i>(), self.nbits);
                _mm256_storeu_si256(bits_out.as_mut_ptr().cast::<__m256i>(), self.bits);
            }
        }
    }

    impl Bits32 {
        #[inline(always)]
        fn from_raw(nbits: Vec32, bits: Vec32) -> Self {
            Self {
                nbits: nbits.0,
                bits: bits.0,
            }
        }

        #[inline(always)]
        fn merge(self) -> Bits64 {
            unsafe {
                let mask32 = _mm256_set1_epi64x(0xFFFF_FFFF);
                let nbits_hi32 = _mm256_srli_epi64::<32>(self.nbits);
                let nbits_lo32 = _mm256_and_si256(self.nbits, mask32);
                let bits_hi32 = _mm256_srli_epi64::<32>(self.bits);
                let bits_lo32 = _mm256_and_si256(self.bits, mask32);
                let nbits64 = _mm256_add_epi64(nbits_hi32, nbits_lo32);
                let bits64 = _mm256_or_si256(_mm256_sllv_epi64(bits_hi32, nbits_lo32), bits_lo32);
                Bits64 {
                    nbits: nbits64,
                    bits: bits64,
                }
            }
        }

        #[inline(always)]
        fn interleave(&mut self, low: Self) {
            unsafe {
                self.bits = _mm256_or_si256(_mm256_sllv_epi32(self.bits, low.nbits), low.bits);
                self.nbits = _mm256_add_epi32(self.nbits, low.nbits);
            }
        }

        #[inline(always)]
        fn clip_to(&mut self, n: usize) {
            let n = n.min(8);
            const MASK: [u32; 16] = [
                !0u32, !0u32, !0u32, !0u32, !0u32, !0u32, !0u32, !0u32, 0, 0, 0, 0, 0, 0, 0, 0,
            ];
            unsafe {
                let mask = _mm256_loadu_si256(MASK.as_ptr().add(8 - n).cast::<__m256i>());
                self.nbits = _mm256_and_si256(mask, self.nbits);
                self.bits = _mm256_and_si256(mask, self.bits);
            }
        }

        #[inline(always)]
        fn skip(&mut self, n: usize) {
            let n = n.min(8);
            const MASK: [u32; 16] = [
                0, 0, 0, 0, 0, 0, 0, 0, !0u32, !0u32, !0u32, !0u32, !0u32, !0u32, !0u32, !0u32,
            ];
            unsafe {
                let mask = _mm256_loadu_si256(MASK.as_ptr().add(8 - n).cast::<__m256i>());
                self.nbits = _mm256_and_si256(mask, self.nbits);
                self.bits = _mm256_and_si256(mask, self.bits);
            }
        }
    }

    impl Bits16 {
        #[inline(always)]
        fn from_raw(nbits: Vec16, bits: Vec16) -> Self {
            Self {
                nbits: nbits.0,
                bits: bits.0,
            }
        }

        #[inline(always)]
        fn merge(self) -> Bits32 {
            unsafe {
                let mask16 = _mm256_set1_epi32(0xFFFF);
                let nbits_hi16 = _mm256_srli_epi32::<16>(self.nbits);
                let nbits_lo16 = _mm256_and_si256(self.nbits, mask16);
                let bits_hi16 = _mm256_srli_epi32::<16>(self.bits);
                let bits_lo16 = _mm256_and_si256(self.bits, mask16);
                let nbits32 = _mm256_add_epi32(nbits_hi16, nbits_lo16);
                let bits32 = _mm256_or_si256(_mm256_sllv_epi32(bits_hi16, nbits_lo16), bits_lo16);
                Bits32 {
                    nbits: nbits32,
                    bits: bits32,
                }
            }
        }

        #[inline(always)]
        fn interleave(&mut self, low: Self) {
            unsafe {
                let pow2_lo_lut = _mm256_broadcastsi128_si256(_mm_setr_epi8(
                    1,
                    2,
                    4,
                    8,
                    16,
                    32,
                    64,
                    0x80u8 as i8,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                ));
                let low_nbits_masked =
                    _mm256_or_si256(low.nbits, _mm256_set1_epi16(0xFF00u16 as i16));
                let bits_shifted = _mm256_mullo_epi16(
                    self.bits,
                    _mm256_shuffle_epi8(pow2_lo_lut, low_nbits_masked),
                );
                self.nbits = _mm256_add_epi16(self.nbits, low.nbits);
                self.bits = _mm256_or_si256(bits_shifted, low.bits);
            }
        }

        #[inline(always)]
        fn clip_to(&mut self, n: usize) {
            let n = n.min(16);
            const MASK: [u16; 32] = [
                0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF,
                0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0,
            ];
            unsafe {
                let mask = _mm256_loadu_si256(MASK.as_ptr().add(16 - n).cast::<__m256i>());
                self.nbits = _mm256_and_si256(mask, self.nbits);
                self.bits = _mm256_and_si256(mask, self.bits);
            }
        }

        #[inline(always)]
        fn skip(&mut self, n: usize) {
            let n = n.min(16);
            const MASK: [u16; 32] = [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF,
                0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF,
                0xFFFF, 0xFFFF,
            ];
            unsafe {
                let mask = _mm256_loadu_si256(MASK.as_ptr().add(16 - n).cast::<__m256i>());
                self.nbits = _mm256_and_si256(mask, self.nbits);
                self.bits = _mm256_and_si256(mask, self.bits);
            }
        }
    }

    #[inline(always)]
    fn store_pixels_i16(p: Vec16, dest: &mut [i16]) {
        p.store_i16(dest);
    }

    #[inline(always)]
    fn store_pixels_i32(p: Vec16, dest: &mut [i32]) {
        let (lo, hi) = p.upcast();
        lo.store_i32(dest);
        hi.store_i32(&mut dest[Vec32::LANES..]);
    }

    #[inline(always)]
    fn store_ycocg_i16(
        r: Vec16,
        g: Vec16,
        b: Vec16,
        y: &mut [i16],
        co: &mut [i16],
        cg: &mut [i16],
    ) {
        let co_v = r.sub(b);
        let tmp = b.add(co_v.signed_shift_right_1());
        let cg_v = g.sub(tmp);
        let y_v = tmp.add(cg_v.signed_shift_right_1());
        y_v.store_i16(y);
        co_v.store_i16(co);
        cg_v.store_i16(cg);
    }

    #[inline(always)]
    fn store_ycocg_i32(
        r: Vec16,
        g: Vec16,
        b: Vec16,
        y: &mut [i32],
        co: &mut [i32],
        cg: &mut [i32],
    ) {
        let (r_lo, r_hi) = r.upcast();
        let (g_lo, g_hi) = g.upcast();
        let (b_lo, b_hi) = b.upcast();
        let co_lo = r_lo.sub(b_lo);
        let tmp_lo = b_lo.add(co_lo.signed_shift_right_1());
        let cg_lo = g_lo.sub(tmp_lo);
        let y_lo = tmp_lo.add(cg_lo.signed_shift_right_1());
        let co_hi = r_hi.sub(b_hi);
        let tmp_hi = b_hi.add(co_hi.signed_shift_right_1());
        let cg_hi = g_hi.sub(tmp_hi);
        let y_hi = tmp_hi.add(cg_hi.signed_shift_right_1());
        y_lo.store_i32(y);
        co_lo.store_i32(co);
        cg_lo.store_i32(cg);
        y_hi.store_i32(&mut y[Vec32::LANES..]);
        co_hi.store_i32(&mut co[Vec32::LANES..]);
        cg_hi.store_i32(&mut cg[Vec32::LANES..]);
    }

    #[inline(always)]
    fn predict_pixels_16(
        pixels: &[i16],
        pixels_left: &[i16],
        pixels_top: &[i16],
        pixels_topleft: &[i16],
        residuals: &mut [u16],
    ) -> usize {
        let px = Vec16::load_i16(pixels);
        let left = Vec16::load_i16(pixels_left);
        let top = Vec16::load_i16(pixels_top);
        let topleft = Vec16::load_i16(pixels_topleft);
        let ac = left.sub(topleft);
        let ab = left.sub(top);
        let bc = top.sub(topleft);
        let grad = ac.add(top);
        let d = ab.xor(bc);
        let zero = Vec16::val(0);
        let clamp = zero.gt(d).if_then_else(top, left);
        let s = ac.xor(bc);
        let pred = zero.gt(s).if_then_else(grad, clamp);
        let res = px.sub(pred);
        let res_times_2 = res.add(res);
        let packed = zero
            .gt(res)
            .if_then_else(Vec16::val(u16::MAX).sub(res_times_2), res_times_2);
        packed.store(residuals);
        packed.eq(zero).count_prefix()
    }

    #[inline(always)]
    fn predict_pixels_32(
        pixels: &[i32],
        pixels_left: &[i32],
        pixels_top: &[i32],
        pixels_topleft: &[i32],
        residuals: &mut [u32],
    ) -> usize {
        let px = Vec32::load_i32(pixels);
        let left = Vec32::load_i32(pixels_left);
        let top = Vec32::load_i32(pixels_top);
        let topleft = Vec32::load_i32(pixels_topleft);
        let ac = left.sub(topleft);
        let ab = left.sub(top);
        let bc = top.sub(topleft);
        let grad = ac.add(top);
        let d = ab.xor(bc);
        let zero = Vec32::val(0);
        let clamp = zero.gt(d).if_then_else(top, left);
        let s = ac.xor(bc);
        let pred = zero.gt(s).if_then_else(grad, clamp);
        let res = px.sub(pred);
        let res_times_2 = res.add(res);
        let packed = zero
            .gt(res)
            .if_then_else(Vec32::val(u32::MAX).sub(res_times_2), res_times_2);
        packed.store(residuals);
        packed.eq(zero).count_prefix()
    }

    #[inline(always)]
    fn tokenize_u16(
        residuals: &[u16],
        token_out: &mut [u16; Vec16::LANES],
        nbits_out: &mut [u16; Vec16::LANES],
        bits_out: &mut [u16; Vec16::LANES],
    ) {
        let res = Vec16::load(residuals);
        let token = res.val_to_token();
        let nbits = token.sat_sub_u(Vec16::val(1));
        let bits = res.sat_sub_u(nbits.pow2());
        token.store(token_out);
        nbits.store(nbits_out);
        bits.store(bits_out);
    }

    #[inline(always)]
    fn tokenize_u32(
        residuals: &[u32],
        token_out: &mut [u16; Vec16::LANES],
        nbits_out: &mut [u32; Vec16::LANES],
        bits_out: &mut [u32; Vec16::LANES],
    ) {
        let res_lo = Vec32::load(residuals);
        let res_hi = Vec32::load(&residuals[Vec32::LANES..]);
        let token_lo = res_lo.val_to_token();
        let token_hi = res_hi.val_to_token();
        let nbits_lo = token_lo.sat_sub_u(Vec32::val(1));
        let nbits_hi = token_hi.sat_sub_u(Vec32::val(1));
        let bits_lo = res_lo.sat_sub_u(nbits_lo.pow2());
        let bits_hi = res_hi.sat_sub_u(nbits_hi.pow2());
        Vec16::from_two_32(token_lo, token_hi).store(token_out);
        nbits_lo.store(nbits_out);
        nbits_hi.store(&mut nbits_out[Vec32::LANES..]);
        bits_lo.store(bits_out);
        bits_hi.store(&mut bits_out[Vec32::LANES..]);
    }

    #[inline(always)]
    fn huffman_up_to_13(
        tokens: &[u16; Vec16::LANES],
        raw_nbits_simd: &[u8; 16],
        raw_bits_simd: &[u8; 16],
        nbits_out: &mut [u16; Vec16::LANES],
        bits_out: &mut [u16; Vec16::LANES],
    ) {
        let tok = Vec16::load(tokens).prepare_for_u8_lookup();
        tok.u8_lookup(raw_nbits_simd).store(nbits_out);
        tok.u8_lookup(raw_bits_simd).store(bits_out);
    }

    #[inline(always)]
    fn huffman_14(
        tokens: &[u16; Vec16::LANES],
        raw_nbits_simd: &[u8; 16],
        raw_bits_simd: &[u8; 16],
        nbits_out: &mut [u16; Vec16::LANES],
        bits_out: &mut [u16; Vec16::LANES],
    ) {
        let tok = Vec16::load(tokens);
        let tok_index = tok.min(Vec16::val(15)).prepare_for_u8_lookup();
        let huff_bits_pre = tok_index.u8_lookup(raw_bits_simd);
        let needs_high_bit = tok.eq(Vec16::val(16));
        let huff_bits =
            needs_high_bit.if_then_else(huff_bits_pre.or(Vec16::val(128)), huff_bits_pre);
        huff_bits.store(bits_out);
        tok_index.u8_lookup(raw_nbits_simd).store(nbits_out);
    }

    #[inline(always)]
    fn huffman_above_14(
        tokens: &[u16; Vec16::LANES],
        raw_nbits_simd: &[u8; 16],
        raw_bits_simd: &[u8; 16],
        nbits_out: &mut [u16; Vec16::LANES],
        bits_out: &mut [u16; Vec16::LANES],
    ) {
        let tok = Vec16::load(tokens);
        let above = tok.gt(Vec16::val(12));
        let remap_tok = above.if_then_else(tok.hadd(Vec16::val(13)), tok);
        let tok_index = remap_tok.prepare_for_u8_lookup();
        let huff_bits_pre = tok_index.u8_lookup(raw_bits_simd);
        let needs_high_bit = above.and(tok.eq(tok.and(Vec16::val(0xFFFE))));
        let huff_bits =
            needs_high_bit.if_then_else(huff_bits_pre.or(Vec16::val(128)), huff_bits_pre);
        huff_bits.store(bits_out);
        tok_index.u8_lookup(raw_nbits_simd).store(nbits_out);
    }

    #[inline(always)]
    fn store_up_to_8(
        nbits_tok: &[u16; Vec16::LANES],
        bits_tok: &[u16; Vec16::LANES],
        nbits_huff: &[u16; Vec16::LANES],
        bits_huff: &[u16; Vec16::LANES],
        n: usize,
        skip: usize,
    ) -> Bits32 {
        let mut bits = Bits16::from_raw(Vec16::load(nbits_tok), Vec16::load(bits_tok));
        let huff_bits = Bits16::from_raw(Vec16::load(nbits_huff), Vec16::load(bits_huff));
        bits.interleave(huff_bits);
        bits.clip_to(n);
        bits.skip(skip);
        bits.merge()
    }

    #[inline(always)]
    fn store_up_to_14(
        nbits_tok: &[u16; Vec16::LANES],
        bits_tok: &[u16; Vec16::LANES],
        nbits_huff: &[u16; Vec16::LANES],
        bits_huff: &[u16; Vec16::LANES],
        n: usize,
        skip: usize,
    ) -> [Bits32; 2] {
        let (bits_low, bits_hi) = Vec16::load(bits_tok).interleave(Vec16::load(bits_huff));
        let (nbits_low, nbits_hi) = Vec16::load(nbits_tok).interleave(Vec16::load(nbits_huff));
        let mut low = Bits16::from_raw(nbits_low, bits_low);
        let mut hi = Bits16::from_raw(nbits_hi, bits_hi);
        low.clip_to(2 * n);
        low.skip(2 * skip);
        hi.clip_to((2 * n).saturating_sub(Vec16::LANES));
        hi.skip((2 * skip).saturating_sub(Vec16::LANES));
        [low.merge(), hi.merge()]
    }

    #[inline(always)]
    fn store_above_14(
        nbits_tok: &[u32; Vec16::LANES],
        bits_tok: &[u32; Vec16::LANES],
        nbits_huff: &[u16; Vec16::LANES],
        bits_huff: &[u16; Vec16::LANES],
        n: usize,
        skip: usize,
    ) -> [Bits32; 2] {
        let mut bits_low = Bits32::from_raw(Vec32::load(nbits_tok), Vec32::load(bits_tok));
        let mut bits_hi = Bits32::from_raw(
            Vec32::load(&nbits_tok[Vec32::LANES..]),
            Vec32::load(&bits_tok[Vec32::LANES..]),
        );
        let (huff_bits_low, huff_bits_hi) = Vec16::load(bits_huff).upcast();
        let (huff_nbits_low, huff_nbits_hi) = Vec16::load(nbits_huff).upcast();
        bits_low.interleave(Bits32::from_raw(huff_nbits_low, huff_bits_low));
        bits_low.clip_to(n);
        bits_low.skip(skip);
        bits_hi.interleave(Bits32::from_raw(huff_nbits_hi, huff_bits_hi));
        bits_hi.clip_to(n.saturating_sub(Vec32::LANES));
        bits_hi.skip(skip.saturating_sub(Vec32::LANES));
        [bits_low, bits_hi]
    }

    #[inline(always)]
    fn store_to_writer<const N: usize>(bits: &[Bits32; N], output: &mut FastBitWriter) {
        let mut nbits64 = [0u64; 8];
        let mut bits64 = [0u64; 8];
        for (idx, b) in bits.iter().enumerate() {
            b.merge().store(
                &mut nbits64[idx * Bits64::LANES..],
                &mut bits64[idx * Bits64::LANES..],
            );
        }
        output.write_multiple(&nbits64[..N * Bits64::LANES], &bits64[..N * Bits64::LANES]);
    }

    impl FastLosslessBackend for Avx2Backend {
        const CHUNK_SIZE: usize = 16;

        #[inline]
        fn run_in_target<K: FastLosslessKernel<Self>>(self, kernel: K) -> K::Output {
            // SAFETY: `Avx2Backend` is constructed only after run-time AVX/AVX2 detection.
            unsafe { run_with_avx2(self, kernel) }
        }

        #[inline(always)]
        fn fill_row_i16(
            self,
            nb_chans: usize,
            input_bytes: usize,
            big_endian: bool,
            rgba_row: &[u8],
            xs: usize,
            crow: &mut [&mut [i16]],
        ) {
            let mut x = 0usize;
            match (nb_chans, input_bytes) {
                (1, 1) => {
                    while x + Vec16::LANES <= xs {
                        let [l] = Vec16::load_g8(&rgba_row[x..]);
                        store_pixels_i16(l, &mut crow[0][x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_g8_tail(rgba_row, xs, x, crow[0]);
                }
                (1, _) => {
                    while x + Vec16::LANES <= xs {
                        let [mut l] = Vec16::load_g16(&rgba_row[2 * x..]);
                        if big_endian {
                            l.swap_endian();
                        }
                        store_pixels_i16(l, &mut crow[0][x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_g16_tail(rgba_row, xs, x, big_endian, crow[0]);
                }
                (2, 1) => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (luma, alpha) = (&mut *c0[0], &mut *rest[0]);
                    while x + Vec16::LANES <= xs {
                        let [l, a] = Vec16::load_ga8(&rgba_row[2 * x..]);
                        store_pixels_i16(l, &mut luma[x..]);
                        store_pixels_i16(a, &mut alpha[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_ga8_tail(rgba_row, xs, x, luma, alpha);
                }
                (2, _) => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (luma, alpha) = (&mut *c0[0], &mut *rest[0]);
                    while x + Vec16::LANES <= xs {
                        let [mut l, mut a] = Vec16::load_ga16(&rgba_row[4 * x..]);
                        if big_endian {
                            l.swap_endian();
                            a.swap_endian();
                        }
                        store_pixels_i16(l, &mut luma[x..]);
                        store_pixels_i16(a, &mut alpha[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_ga16_tail(rgba_row, xs, x, big_endian, luma, alpha);
                }
                (3, 1) => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (c1, c2) = rest.split_at_mut(1);
                    let (y, co, cg) = (&mut *c0[0], &mut *c1[0], &mut *c2[0]);
                    while x + Vec16::LANES <= xs {
                        let [r, g, b] = Vec16::load_rgb8(&rgba_row[3 * x..]);
                        store_ycocg_i16(r, g, b, &mut y[x..], &mut co[x..], &mut cg[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_rgb8_tail(rgba_row, xs, x, y, co, cg);
                }
                (3, _) => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (c1, c2) = rest.split_at_mut(1);
                    let (y, co, cg) = (&mut *c0[0], &mut *c1[0], &mut *c2[0]);
                    while x + Vec16::LANES <= xs {
                        let [mut r, mut g, mut b] = Vec16::load_rgb16(&rgba_row[6 * x..]);
                        if big_endian {
                            r.swap_endian();
                            g.swap_endian();
                            b.swap_endian();
                        }
                        store_ycocg_i16(r, g, b, &mut y[x..], &mut co[x..], &mut cg[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_rgb16_tail(rgba_row, xs, x, big_endian, y, co, cg);
                }
                (_, 1) => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (c1, rest) = rest.split_at_mut(1);
                    let (c2, c3) = rest.split_at_mut(1);
                    let (y, co, cg, alpha) = (&mut *c0[0], &mut *c1[0], &mut *c2[0], &mut *c3[0]);
                    while x + Vec16::LANES <= xs {
                        let [r, g, b, a] = Vec16::load_rgba8(&rgba_row[4 * x..]);
                        store_ycocg_i16(r, g, b, &mut y[x..], &mut co[x..], &mut cg[x..]);
                        store_pixels_i16(a, &mut alpha[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_rgba8_tail(rgba_row, xs, x, y, co, cg, alpha);
                }
                (_, _) => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (c1, rest) = rest.split_at_mut(1);
                    let (c2, c3) = rest.split_at_mut(1);
                    let (y, co, cg, alpha) = (&mut *c0[0], &mut *c1[0], &mut *c2[0], &mut *c3[0]);
                    while x + Vec16::LANES <= xs {
                        let [mut r, mut g, mut b, mut a] = Vec16::load_rgba16(&rgba_row[8 * x..]);
                        if big_endian {
                            r.swap_endian();
                            g.swap_endian();
                            b.swap_endian();
                            a.swap_endian();
                        }
                        store_ycocg_i16(r, g, b, &mut y[x..], &mut co[x..], &mut cg[x..]);
                        store_pixels_i16(a, &mut alpha[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_rgba16_tail(rgba_row, xs, x, big_endian, y, co, cg, alpha);
                }
            }
        }

        #[inline(always)]
        fn fill_row_i32(
            self,
            nb_chans: usize,
            big_endian: bool,
            rgba_row: &[u8],
            xs: usize,
            crow: &mut [&mut [i32]],
        ) {
            let mut x = 0usize;
            match nb_chans {
                1 => {
                    while x + Vec16::LANES <= xs {
                        let [mut l] = Vec16::load_g16(&rgba_row[2 * x..]);
                        if big_endian {
                            l.swap_endian();
                        }
                        store_pixels_i32(l, &mut crow[0][x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_g16_tail(rgba_row, xs, x, big_endian, crow[0]);
                }
                2 => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (luma, alpha) = (&mut *c0[0], &mut *rest[0]);
                    while x + Vec16::LANES <= xs {
                        let [mut l, mut a] = Vec16::load_ga16(&rgba_row[4 * x..]);
                        if big_endian {
                            l.swap_endian();
                            a.swap_endian();
                        }
                        store_pixels_i32(l, &mut luma[x..]);
                        store_pixels_i32(a, &mut alpha[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_ga16_tail(rgba_row, xs, x, big_endian, luma, alpha);
                }
                3 => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (c1, c2) = rest.split_at_mut(1);
                    let (y, co, cg) = (&mut *c0[0], &mut *c1[0], &mut *c2[0]);
                    while x + Vec16::LANES <= xs {
                        let [mut r, mut g, mut b] = Vec16::load_rgb16(&rgba_row[6 * x..]);
                        if big_endian {
                            r.swap_endian();
                            g.swap_endian();
                            b.swap_endian();
                        }
                        store_ycocg_i32(r, g, b, &mut y[x..], &mut co[x..], &mut cg[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_rgb16_tail(rgba_row, xs, x, big_endian, y, co, cg);
                }
                _ => {
                    let (c0, rest) = crow.split_at_mut(1);
                    let (c1, rest) = rest.split_at_mut(1);
                    let (c2, c3) = rest.split_at_mut(1);
                    let (y, co, cg, alpha) = (&mut *c0[0], &mut *c1[0], &mut *c2[0], &mut *c3[0]);
                    while x + Vec16::LANES <= xs {
                        let [mut r, mut g, mut b, mut a] = Vec16::load_rgba16(&rgba_row[8 * x..]);
                        if big_endian {
                            r.swap_endian();
                            g.swap_endian();
                            b.swap_endian();
                            a.swap_endian();
                        }
                        store_ycocg_i32(r, g, b, &mut y[x..], &mut co[x..], &mut cg[x..]);
                        store_pixels_i32(a, &mut alpha[x..]);
                        x += Vec16::LANES;
                    }
                    fill_row_rgba16_tail(rgba_row, xs, x, big_endian, y, co, cg, alpha);
                }
            }
        }

        #[inline(always)]
        fn predict_chunk_i16(
            self,
            row: &[i16],
            row_left: &[i16],
            row_top: &[i16],
            row_topleft: &[i16],
            residuals: &mut [u16],
        ) -> usize {
            predict_pixels_16(row, row_left, row_top, row_topleft, residuals)
        }

        #[inline(always)]
        fn predict_chunk_i32(
            self,
            row: &[i32],
            row_left: &[i32],
            row_top: &[i32],
            row_topleft: &[i32],
            residuals: &mut [u32],
        ) -> usize {
            let mut prefix_size = 0usize;
            let mut required = 0usize;
            let mut ix = 0usize;
            while ix < Self::CHUNK_SIZE {
                let c = predict_pixels_32(
                    &row[ix..],
                    &row_left[ix..],
                    &row_top[ix..],
                    &row_topleft[ix..],
                    &mut residuals[ix..],
                );
                if prefix_size == required {
                    prefix_size += c;
                }
                required += Vec32::LANES;
                ix += Vec32::LANES;
            }
            prefix_size
        }

        #[inline(always)]
        fn encode_chunk_u16(
            self,
            depth_kind: DepthKind,
            residuals: &[u16],
            n: usize,
            skip: usize,
            _code: &PrefixCode,
            raw_nbits_simd: &[u8; 16],
            raw_bits_simd: &[u8; 16],
            output: &mut FastBitWriter,
        ) {
            let mut bits = [0u16; Vec16::LANES];
            let mut nbits = [0u16; Vec16::LANES];
            let mut bits_huff = [0u16; Vec16::LANES];
            let mut nbits_huff = [0u16; Vec16::LANES];
            let mut token = [0u16; Vec16::LANES];
            tokenize_u16(residuals, &mut token, &mut nbits, &mut bits);
            match depth_kind {
                DepthKind::UpTo8 => {
                    huffman_up_to_13(
                        &token,
                        raw_nbits_simd,
                        raw_bits_simd,
                        &mut nbits_huff,
                        &mut bits_huff,
                    );
                    let out = [store_up_to_8(
                        &nbits,
                        &bits,
                        &nbits_huff,
                        &bits_huff,
                        n,
                        skip,
                    )];
                    store_to_writer(&out, output);
                }
                DepthKind::From9To13 => {
                    huffman_up_to_13(
                        &token,
                        raw_nbits_simd,
                        raw_bits_simd,
                        &mut nbits_huff,
                        &mut bits_huff,
                    );
                    let out = store_up_to_14(&nbits, &bits, &nbits_huff, &bits_huff, n, skip);
                    store_to_writer(&out, output);
                }
                DepthKind::Exactly14 => {
                    huffman_14(
                        &token,
                        raw_nbits_simd,
                        raw_bits_simd,
                        &mut nbits_huff,
                        &mut bits_huff,
                    );
                    let out = store_up_to_14(&nbits, &bits, &nbits_huff, &bits_huff, n, skip);
                    store_to_writer(&out, output);
                }
            }
        }

        #[inline(always)]
        fn encode_chunk_u32(
            self,
            residuals: &[u32],
            n: usize,
            skip: usize,
            _code: &PrefixCode,
            raw_nbits_simd: &[u8; 16],
            raw_bits_simd: &[u8; 16],
            output: &mut FastBitWriter,
        ) {
            let mut bits = [0u32; Vec16::LANES];
            let mut nbits = [0u32; Vec16::LANES];
            let mut bits_huff = [0u16; Vec16::LANES];
            let mut nbits_huff = [0u16; Vec16::LANES];
            let mut token = [0u16; Vec16::LANES];
            tokenize_u32(residuals, &mut token, &mut nbits, &mut bits);
            huffman_above_14(
                &token,
                raw_nbits_simd,
                raw_bits_simd,
                &mut nbits_huff,
                &mut bits_huff,
            );
            let out = store_above_14(&nbits, &bits, &nbits_huff, &bits_huff, n, skip);
            store_to_writer(&out, output);
        }
    }

    // Miri does not emulate target-specific SIMD intrinsics.
    #[cfg(all(test, not(miri)))]
    mod tests {
        use super::*;
        use std::panic::{AssertUnwindSafe, catch_unwind};

        fn assert_avx2_panics(label: &str, f: unsafe fn()) {
            assert!(
                catch_unwind(AssertUnwindSafe(|| {
                    // SAFETY: Caller verified AVX and AVX2 support via `Avx2Backend::new()`.
                    unsafe { f() };
                }))
                .is_err(),
                "{label} must panic on short slice"
            );
        }

        macro_rules! check_avx2_panics {
            ($label:expr, $body:block) => {{
                #[target_feature(enable = "avx,avx2")]
                unsafe fn case() $body
                assert_avx2_panics($label, case);
            }};
        }

        #[test]
        fn avx2_simd_loads_and_stores_reject_short_slices() {
            if Avx2Backend::new().is_none() {
                return;
            }
            check_avx2_panics!("Vec32::load", {
                let _ = Vec32::load(&[0u32; Vec32::LANES - 1]);
            });
            check_avx2_panics!("Vec32::load_i32", {
                let _ = Vec32::load_i32(&[0i32; Vec32::LANES - 1]);
            });
            check_avx2_panics!("Vec32::store", {
                let mut out = [0u32; Vec32::LANES - 1];
                Vec32::val(1).store(&mut out);
            });
            check_avx2_panics!("Vec32::store_i32", {
                let mut out = [0i32; Vec32::LANES - 1];
                Vec32::val(1).store_i32(&mut out);
            });

            check_avx2_panics!("Vec16::load", {
                let _ = Vec16::load(&[0u16; Vec16::LANES - 1]);
            });
            check_avx2_panics!("Vec16::load_i16", {
                let _ = Vec16::load_i16(&[0i16; Vec16::LANES - 1]);
            });
            check_avx2_panics!("Vec16::store", {
                let mut out = [0u16; Vec16::LANES - 1];
                Vec16::val(1).store(&mut out);
            });
            check_avx2_panics!("Vec16::store_i16", {
                let mut out = [0i16; Vec16::LANES - 1];
                Vec16::val(1).store_i16(&mut out);
            });

            check_avx2_panics!("Vec16::load_g8", {
                let _ = Vec16::load_g8(&[0u8; 15]);
            });
            check_avx2_panics!("Vec16::load_g16", {
                let _ = Vec16::load_g16(&[0u8; 31]);
            });
            check_avx2_panics!("Vec16::load_ga8", {
                let _ = Vec16::load_ga8(&[0u8; 31]);
            });
            check_avx2_panics!("Vec16::load_ga16", {
                let _ = Vec16::load_ga16(&[0u8; 63]);
            });
            check_avx2_panics!("Vec16::load_rgb8", {
                let _ = Vec16::load_rgb8(&[0u8; 47]);
            });
            check_avx2_panics!("Vec16::load_rgb16", {
                let _ = Vec16::load_rgb16(&[0u8; 95]);
            });
            check_avx2_panics!("Vec16::load_rgba8", {
                let _ = Vec16::load_rgba8(&[0u8; 63]);
            });
            check_avx2_panics!("Vec16::load_rgba16", {
                let _ = Vec16::load_rgba16(&[0u8; 127]);
            });

            check_avx2_panics!("Bits64::store (short nbits_out)", {
                let b64 = Bits32::from_raw(Vec32::val(0), Vec32::val(0)).merge();
                let mut nbits = [0u64; Bits64::LANES - 1];
                let mut bits = [0u64; Bits64::LANES];
                b64.store(&mut nbits, &mut bits);
            });
            check_avx2_panics!("Bits64::store (short bits_out)", {
                let b64 = Bits32::from_raw(Vec32::val(0), Vec32::val(0)).merge();
                let mut nbits = [0u64; Bits64::LANES];
                let mut bits = [0u64; Bits64::LANES - 1];
                b64.store(&mut nbits, &mut bits);
            });
        }
    }
}
