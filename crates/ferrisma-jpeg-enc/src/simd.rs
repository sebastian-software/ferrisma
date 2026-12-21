//! Runtime-dispatched `core::arch` SIMD kernels for RGB/RGBA→YCbCr and 8×8
//! integer forward DCT (zero inline assembly, bit-identical to scalar).
//!
//! Uses `ferrisma-simd` checked loads/stores so `unsafe` is confined strictly
//! to runtime CPU-feature-gated dispatch calls.

#![allow(
    unsafe_code,
    reason = "ADR-0020 / ADR-0044 / ADR-0053: runtime-dispatched core::arch SIMD kernels"
)]
#![allow(
    clippy::many_single_char_names,
    clippy::similar_names,
    reason = "SIMD RGB/YCbCr channels (r/g/b/y/cb/cr) and quadrant transpose registers (tl/tr/bl/br) use standard short names"
)]

use ferrisma_simd::cpu::CpuFeatures;

use crate::color::{
    CB_B, CB_G, CB_R, CBCR_BIAS, CR_B, CR_G, CR_R, Y_B, Y_BIAS, Y_G, Y_R, rgb_row_to_ycbcr_scalar,
    rgba_row_to_ycbcr_opaque_scalar,
};
use crate::dct::{
    CONST_BITS, FIX_0_298_631_336, FIX_0_390_180_644, FIX_0_541_196_100, FIX_0_765_366_865,
    FIX_0_899_976_223, FIX_1_175_875_602, FIX_1_501_321_110, FIX_1_847_759_065, FIX_1_961_570_560,
    FIX_2_053_119_869, FIX_2_562_915_447, FIX_3_072_711_026, PASS1_BITS, fdct_8x8_scalar,
};

/// Active SIMD backend chosen at runtime for `ferrisma-jpeg-enc`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimdLevel {
    Scalar,
    #[cfg(target_arch = "aarch64")]
    Neon,
    #[cfg(target_arch = "x86_64")]
    Sse2,
    #[cfg(target_arch = "x86_64")]
    Avx2,
}

/// Detect the active SIMD backend on the current CPU (AVX-512 stays off per
/// ADR-0041 / ADR-0044).
#[must_use]
pub fn active_simd_level() -> SimdLevel {
    let features = CpuFeatures::detect();
    #[cfg(target_arch = "aarch64")]
    {
        if features.neon {
            return SimdLevel::Neon;
        }
    }
    #[cfg(target_arch = "x86_64")]
    {
        if features.avx2 {
            return SimdLevel::Avx2;
        }
        if features.sse2 {
            return SimdLevel::Sse2;
        }
    }
    let _ = features;
    SimdLevel::Scalar
}

/// Runtime-dispatched RGB24 → planar `Y`, `Cb`, `Cr`.
pub fn rgb_row_to_ycbcr(rgb: &[u8], y: &mut [u8], cb: &mut [u8], cr: &mut [u8]) {
    #[cfg(target_arch = "aarch64")]
    {
        if CpuFeatures::detect().neon {
            // SAFETY: `CpuFeatures::detect().neon` verified AArch64 NEON support.
            unsafe { neon_impl::rgb_row_to_ycbcr_neon(rgb, y, cb, cr) };
            return;
        }
    }
    #[cfg(target_arch = "x86_64")]
    {
        let f = CpuFeatures::detect();
        if f.avx2 {
            // SAFETY: `CpuFeatures::detect().avx2` verified x86-64 AVX2 support.
            unsafe { x86_impl::rgb_row_to_ycbcr_avx2(rgb, y, cb, cr) };
            return;
        }
        if f.sse2 {
            // SAFETY: `CpuFeatures::detect().sse2` verified x86-64 SSE2 support.
            unsafe { x86_impl::rgb_row_to_ycbcr_sse2(rgb, y, cb, cr) };
            return;
        }
    }
    rgb_row_to_ycbcr_scalar(rgb, y, cb, cr);
}

/// Runtime-dispatched RGBA32 → planar `Y`, `Cb`, `Cr` with exact opacity check.
pub fn rgba_row_to_ycbcr_opaque(rgba: &[u8], y: &mut [u8], cb: &mut [u8], cr: &mut [u8]) -> bool {
    #[cfg(target_arch = "aarch64")]
    {
        if CpuFeatures::detect().neon {
            // SAFETY: `CpuFeatures::detect().neon` verified AArch64 NEON support.
            return unsafe { neon_impl::rgba_row_to_ycbcr_opaque_neon(rgba, y, cb, cr) };
        }
    }
    #[cfg(target_arch = "x86_64")]
    {
        let f = CpuFeatures::detect();
        if f.avx2 {
            // SAFETY: `CpuFeatures::detect().avx2` verified x86-64 AVX2 support.
            return unsafe { x86_impl::rgba_row_to_ycbcr_opaque_avx2(rgba, y, cb, cr) };
        }
        if f.sse2 {
            // SAFETY: `CpuFeatures::detect().sse2` verified x86-64 SSE2 support.
            return unsafe { x86_impl::rgba_row_to_ycbcr_opaque_sse2(rgba, y, cb, cr) };
        }
    }
    rgba_row_to_ycbcr_opaque_scalar(rgba, y, cb, cr)
}

/// Runtime-dispatched 8×8 integer forward DCT.
#[must_use]
pub fn fdct_8x8(input: &[i16; 64]) -> [i16; 64] {
    #[cfg(target_arch = "aarch64")]
    {
        if CpuFeatures::detect().neon {
            // SAFETY: `CpuFeatures::detect().neon` verified AArch64 NEON support.
            return unsafe { neon_impl::fdct_8x8_neon(input) };
        }
    }
    #[cfg(target_arch = "x86_64")]
    {
        let f = CpuFeatures::detect();
        if f.avx2 {
            // SAFETY: `CpuFeatures::detect().avx2` verified x86-64 AVX2 support.
            return unsafe { x86_impl::fdct_8x8_avx2(input) };
        }
        if f.sse2 {
            // SAFETY: `CpuFeatures::detect().sse2` verified x86-64 SSE2 support.
            return unsafe { x86_impl::fdct_8x8_sse2(input) };
        }
    }
    fdct_8x8_scalar(input)
}

#[cfg(target_arch = "aarch64")]
pub mod neon_impl {
    use core::arch::aarch64::{
        int16x4_t, int16x8_t, int32x4_t, uint8x8_t, vadd_s16, vaddq_s32, vcombine_s16,
        vcombine_u16, vdup_n_s16, vdupq_n_s32, vget_high_s16, vget_low_s16, vminv_u8, vmlal_s16,
        vmovn_s32, vmovn_u16, vmull_s16, vmulq_n_s32, vreinterpret_s16_u16, vreinterpret_u16_s16,
        vreinterpretq_u16_s16, vshlq_n_s32, vshrq_n_s32, vsubq_s32, vtrn1q_s32, vtrn2q_s32,
        vzip1q_s64, vzip2q_s64,
    };
    use ferrisma_simd::neon as nsimd;

    use super::{
        CB_B, CB_G, CB_R, CBCR_BIAS, CONST_BITS, CR_B, CR_G, CR_R, FIX_0_298_631_336,
        FIX_0_390_180_644, FIX_0_541_196_100, FIX_0_765_366_865, FIX_0_899_976_223,
        FIX_1_175_875_602, FIX_1_501_321_110, FIX_1_847_759_065, FIX_1_961_570_560,
        FIX_2_053_119_869, FIX_2_562_915_447, FIX_3_072_711_026, PASS1_BITS, Y_B, Y_BIAS, Y_G, Y_R,
        rgb_row_to_ycbcr_scalar, rgba_row_to_ycbcr_opaque_scalar,
    };

    #[target_feature(enable = "neon")]
    #[inline]
    fn convert_8_rgb_lanes(
        r: uint8x8_t,
        g: uint8x8_t,
        b: uint8x8_t,
    ) -> (uint8x8_t, uint8x8_t, uint8x8_t) {
        let r16 = core::arch::aarch64::vreinterpretq_s16_u16(core::arch::aarch64::vmovl_u8(r));
        let g16 = core::arch::aarch64::vreinterpretq_s16_u16(core::arch::aarch64::vmovl_u8(g));
        let b16 = core::arch::aarch64::vreinterpretq_s16_u16(core::arch::aarch64::vmovl_u8(b));

        let r_lo = vget_low_s16(r16);
        let r_hi = vget_high_s16(r16);
        let g_lo = vget_low_s16(g16);
        let g_hi = vget_high_s16(g16);
        let b_lo = vget_low_s16(b16);
        let b_hi = vget_high_s16(b16);

        let y_bias = vdupq_n_s32(Y_BIAS);
        let cbcr_bias = vdupq_n_s32(CBCR_BIAS);

        #[allow(clippy::cast_possible_truncation)]
        let (ky_r, ky_g, ky_b) = (
            vdup_n_s16(Y_R as i16),
            vdup_n_s16(Y_G as i16),
            vdup_n_s16(Y_B as i16),
        );
        #[allow(clippy::cast_possible_truncation)]
        let (kcb_r, kcb_g, kcb_b) = (
            vdup_n_s16(CB_R as i16),
            vdup_n_s16(CB_G as i16),
            vdup_n_s16(CB_B as i16),
        );
        #[allow(clippy::cast_possible_truncation)]
        let (kcr_r, kcr_g, kcr_b) = (
            vdup_n_s16(CR_R as i16),
            vdup_n_s16(CR_G as i16),
            vdup_n_s16(CR_B as i16),
        );

        let y_lo = vshrq_n_s32::<15>(vmlal_s16(
            vmlal_s16(vmlal_s16(y_bias, r_lo, ky_r), g_lo, ky_g),
            b_lo,
            ky_b,
        ));
        let y_hi = vshrq_n_s32::<15>(vmlal_s16(
            vmlal_s16(vmlal_s16(y_bias, r_hi, ky_r), g_hi, ky_g),
            b_hi,
            ky_b,
        ));
        let cb_lo = vshrq_n_s32::<15>(vmlal_s16(
            vmlal_s16(vmlal_s16(cbcr_bias, r_lo, kcb_r), g_lo, kcb_g),
            b_lo,
            kcb_b,
        ));
        let cb_hi = vshrq_n_s32::<15>(vmlal_s16(
            vmlal_s16(vmlal_s16(cbcr_bias, r_hi, kcb_r), g_hi, kcb_g),
            b_hi,
            kcb_b,
        ));
        let cr_lo = vshrq_n_s32::<15>(vmlal_s16(
            vmlal_s16(vmlal_s16(cbcr_bias, r_lo, kcr_r), g_lo, kcr_g),
            b_lo,
            kcr_b,
        ));
        let cr_hi = vshrq_n_s32::<15>(vmlal_s16(
            vmlal_s16(vmlal_s16(cbcr_bias, r_hi, kcr_r), g_hi, kcr_g),
            b_hi,
            kcr_b,
        ));

        let y_u8 = vmovn_u16(vcombine_u16(
            vreinterpret_u16_s16(vmovn_s32(y_lo)),
            vreinterpret_u16_s16(vmovn_s32(y_hi)),
        ));
        let cb_u8 = vmovn_u16(vcombine_u16(
            vreinterpret_u16_s16(vmovn_s32(cb_lo)),
            vreinterpret_u16_s16(vmovn_s32(cb_hi)),
        ));
        let cr_u8 = vmovn_u16(vcombine_u16(
            vreinterpret_u16_s16(vmovn_s32(cr_lo)),
            vreinterpret_u16_s16(vmovn_s32(cr_hi)),
        ));
        // Silence unused import warning for `vadd_s16`/`vreinterpret_s16_u16`/`vreinterpretq_u16_s16`/`vmull_s16`.
        let _ = (
            vadd_s16,
            vreinterpret_s16_u16,
            vreinterpretq_u16_s16,
            vmull_s16,
        );
        (y_u8, cb_u8, cr_u8)
    }

    /// NEON RGB24 → planar `Y`, `Cb`, `Cr` (bit-identical to scalar).
    ///
    /// # Panics
    /// Panics if slice lengths do not match `y.len()`.
    ///
    /// # Safety
    /// Caller must verify `AArch64` NEON support.
    #[target_feature(enable = "neon")]
    pub fn rgb_row_to_ycbcr_neon(rgb: &[u8], y: &mut [u8], cb: &mut [u8], cr: &mut [u8]) {
        let width = y.len();
        assert!(cb.len() >= width && cr.len() >= width && rgb.len() >= width * 3);
        let mut x = 0;
        while x + 8 <= width {
            let px = nsimd::vld3_u8(&rgb[x * 3..]);
            let (yv, cbv, crv) = convert_8_rgb_lanes(px.0, px.1, px.2);
            nsimd::vst1_u8(&mut y[x..], yv);
            nsimd::vst1_u8(&mut cb[x..], cbv);
            nsimd::vst1_u8(&mut cr[x..], crv);
            x += 8;
        }
        if x < width {
            rgb_row_to_ycbcr_scalar(&rgb[x * 3..], &mut y[x..], &mut cb[x..], &mut cr[x..]);
        }
    }

    /// NEON RGBA32 → planar `Y`, `Cb`, `Cr` with exact opacity check (bit-identical to scalar).
    ///
    /// # Panics
    /// Panics if slice lengths do not match `y.len()`.
    ///
    /// # Safety
    /// Caller must verify `AArch64` NEON support.
    #[target_feature(enable = "neon")]
    pub fn rgba_row_to_ycbcr_opaque_neon(
        rgba: &[u8],
        y: &mut [u8],
        cb: &mut [u8],
        cr: &mut [u8],
    ) -> bool {
        let width = y.len();
        assert!(cb.len() >= width && cr.len() >= width && rgba.len() >= width * 4);
        let mut x = 0;
        while x + 8 <= width {
            let px = nsimd::vld4_u8(&rgba[x * 4..]);
            if vminv_u8(px.3) != 255 {
                return false;
            }
            let (yv, cbv, crv) = convert_8_rgb_lanes(px.0, px.1, px.2);
            nsimd::vst1_u8(&mut y[x..], yv);
            nsimd::vst1_u8(&mut cb[x..], cbv);
            nsimd::vst1_u8(&mut cr[x..], crv);
            x += 8;
        }
        if x < width {
            return rgba_row_to_ycbcr_opaque_scalar(
                &rgba[x * 4..],
                &mut y[x..],
                &mut cb[x..],
                &mut cr[x..],
            );
        }
        true
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn transpose_4x4_s32(
        r0: int32x4_t,
        r1: int32x4_t,
        r2: int32x4_t,
        r3: int32x4_t,
    ) -> [int32x4_t; 4] {
        let t0 = vtrn1q_s32(r0, r1);
        let t1 = vtrn2q_s32(r0, r1);
        let t2 = vtrn1q_s32(r2, r3);
        let t3 = vtrn2q_s32(r2, r3);
        let q0 = core::arch::aarch64::vreinterpretq_s32_s64(vzip1q_s64(
            core::arch::aarch64::vreinterpretq_s64_s32(t0),
            core::arch::aarch64::vreinterpretq_s64_s32(t2),
        ));
        let q1 = core::arch::aarch64::vreinterpretq_s32_s64(vzip1q_s64(
            core::arch::aarch64::vreinterpretq_s64_s32(t1),
            core::arch::aarch64::vreinterpretq_s64_s32(t3),
        ));
        let q2 = core::arch::aarch64::vreinterpretq_s32_s64(vzip2q_s64(
            core::arch::aarch64::vreinterpretq_s64_s32(t0),
            core::arch::aarch64::vreinterpretq_s64_s32(t2),
        ));
        let q3 = core::arch::aarch64::vreinterpretq_s32_s64(vzip2q_s64(
            core::arch::aarch64::vreinterpretq_s64_s32(t1),
            core::arch::aarch64::vreinterpretq_s64_s32(t3),
        ));
        [q0, q1, q2, q3]
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn dct_1d_4wide<const SHIFT_EVEN: i32, const SHIFT_ODD: i32, const IS_PASS1: bool>(
        x: [int32x4_t; 8],
    ) -> [int32x4_t; 8] {
        let t0 = vaddq_s32(x[0], x[7]);
        let t1 = vaddq_s32(x[1], x[6]);
        let t2 = vaddq_s32(x[2], x[5]);
        let t3 = vaddq_s32(x[3], x[4]);

        let t10 = vaddq_s32(t0, t3);
        let t13 = vsubq_s32(t0, t3);
        let t11 = vaddq_s32(t1, t2);
        let t12 = vsubq_s32(t1, t2);

        let even_round = vdupq_n_s32(if IS_PASS1 { 0 } else { 1 << (SHIFT_EVEN - 1) });
        let odd_round = vdupq_n_s32(1 << (SHIFT_ODD - 1));

        let out0 = if IS_PASS1 {
            vshlq_n_s32::<{ PASS1_BITS.cast_signed() }>(vaddq_s32(t10, t11))
        } else {
            vshrq_n_s32::<SHIFT_EVEN>(vaddq_s32(vaddq_s32(t10, t11), even_round))
        };
        let out4 = if IS_PASS1 {
            vshlq_n_s32::<{ PASS1_BITS.cast_signed() }>(vsubq_s32(t10, t11))
        } else {
            vshrq_n_s32::<SHIFT_EVEN>(vaddq_s32(vsubq_s32(t10, t11), even_round))
        };

        let z1 = vmulq_n_s32(vaddq_s32(t12, t13), FIX_0_541_196_100);
        let out2 = vshrq_n_s32::<SHIFT_ODD>(vaddq_s32(
            vaddq_s32(z1, vmulq_n_s32(t13, FIX_0_765_366_865)),
            odd_round,
        ));
        let out6 = vshrq_n_s32::<SHIFT_ODD>(vaddq_s32(
            vsubq_s32(z1, vmulq_n_s32(t12, FIX_1_847_759_065)),
            odd_round,
        ));

        let t4 = vsubq_s32(x[3], x[4]);
        let t5 = vsubq_s32(x[2], x[5]);
        let t6 = vsubq_s32(x[1], x[6]);
        let t7 = vsubq_s32(x[0], x[7]);

        let z1 = vaddq_s32(t4, t7);
        let z2 = vaddq_s32(t5, t6);
        let z3 = vaddq_s32(t4, t6);
        let z4 = vaddq_s32(t5, t7);
        let z5 = vmulq_n_s32(vaddq_s32(z3, z4), FIX_1_175_875_602);

        let p4 = vmulq_n_s32(t4, FIX_0_298_631_336);
        let p5 = vmulq_n_s32(t5, FIX_2_053_119_869);
        let p6 = vmulq_n_s32(t6, FIX_3_072_711_026);
        let p7 = vmulq_n_s32(t7, FIX_1_501_321_110);
        let m1 = vmulq_n_s32(z1, -FIX_0_899_976_223);
        let m2 = vmulq_n_s32(z2, -FIX_2_562_915_447);
        let m3 = vaddq_s32(vmulq_n_s32(z3, -FIX_1_961_570_560), z5);
        let m4 = vaddq_s32(vmulq_n_s32(z4, -FIX_0_390_180_644), z5);

        let out7 = vshrq_n_s32::<SHIFT_ODD>(vaddq_s32(vaddq_s32(vaddq_s32(p4, m1), m3), odd_round));
        let out5 = vshrq_n_s32::<SHIFT_ODD>(vaddq_s32(vaddq_s32(vaddq_s32(p5, m2), m4), odd_round));
        let out3 = vshrq_n_s32::<SHIFT_ODD>(vaddq_s32(vaddq_s32(vaddq_s32(p6, m2), m3), odd_round));
        let out1 = vshrq_n_s32::<SHIFT_ODD>(vaddq_s32(vaddq_s32(vaddq_s32(p7, m1), m4), odd_round));

        [out0, out1, out2, out3, out4, out5, out6, out7]
    }

    /// NEON 8×8 integer forward DCT (bit-identical to [`crate::dct::fdct_8x8_scalar`]).
    ///
    /// # Safety
    /// Caller must verify `AArch64` NEON support.
    #[target_feature(enable = "neon")]
    #[must_use]
    pub fn fdct_8x8_neon(input: &[i16; 64]) -> [i16; 64] {
        const P1_ODD: i32 = (CONST_BITS - PASS1_BITS).cast_signed();
        const P2_EVEN: i32 = (PASS1_BITS + 3).cast_signed();
        const P2_ODD: i32 = (CONST_BITS + PASS1_BITS + 3).cast_signed();

        // Load 8 rows of 8 i16s, widen to 16 int32x4 vectors (left 4 & right 4),
        // transpose into column-major vectors to run Pass 1 (row DCT) across 4 rows at once.
        let mut lo = [vdupq_n_s32(0); 8];
        let mut hi = [vdupq_n_s32(0); 8];
        for r in 0..8 {
            let v: int16x8_t = nsimd::vld1q_s16(&input[r * 8..]);
            lo[r] = core::arch::aarch64::vmovl_s16(vget_low_s16(v));
            hi[r] = core::arch::aarch64::vmovl_s16(vget_high_s16(v));
        }

        // Transpose top 4 rows (rows 0..4) and bottom 4 rows (rows 4..8).
        let tl = transpose_4x4_s32(lo[0], lo[1], lo[2], lo[3]);
        let tr = transpose_4x4_s32(hi[0], hi[1], hi[2], hi[3]);
        let bl = transpose_4x4_s32(lo[4], lo[5], lo[6], lo[7]);
        let br = transpose_4x4_s32(hi[4], hi[5], hi[6], hi[7]);

        // Pass 1 on rows 0..4 (top) and rows 4..8 (bottom).
        let p1_top = dct_1d_4wide::<1, P1_ODD, true>([
            tl[0], tl[1], tl[2], tl[3], tr[0], tr[1], tr[2], tr[3],
        ]);
        let p1_bot = dct_1d_4wide::<1, P1_ODD, true>([
            bl[0], bl[1], bl[2], bl[3], br[0], br[1], br[2], br[3],
        ]);

        // Transpose back so each vector holds 4 columns of a single row.
        let r_tl = transpose_4x4_s32(p1_top[0], p1_top[1], p1_top[2], p1_top[3]);
        let r_tr = transpose_4x4_s32(p1_top[4], p1_top[5], p1_top[6], p1_top[7]);
        let r_bl = transpose_4x4_s32(p1_bot[0], p1_bot[1], p1_bot[2], p1_bot[3]);
        let r_br = transpose_4x4_s32(p1_bot[4], p1_bot[5], p1_bot[6], p1_bot[7]);

        // Pass 2 on columns 0..4 and columns 4..8.
        let p2_left = dct_1d_4wide::<P2_EVEN, P2_ODD, false>([
            r_tl[0], r_tl[1], r_tl[2], r_tl[3], r_bl[0], r_bl[1], r_bl[2], r_bl[3],
        ]);
        let p2_right = dct_1d_4wide::<P2_EVEN, P2_ODD, false>([
            r_tr[0], r_tr[1], r_tr[2], r_tr[3], r_br[0], r_br[1], r_br[2], r_br[3],
        ]);

        let mut out = [0i16; 64];
        for r in 0..8 {
            let l16: int16x4_t = vmovn_s32(p2_left[r]);
            let r16: int16x4_t = vmovn_s32(p2_right[r]);
            nsimd::vst1q_s16(&mut out[r * 8..], vcombine_s16(l16, r16));
        }
        out
    }
}

#[cfg(target_arch = "x86_64")]
pub mod x86_impl {
    use core::arch::x86_64::{
        __m128i, __m256i, _mm_add_epi32, _mm_cmpeq_epi8, _mm_madd_epi16, _mm_movemask_epi8,
        _mm_mul_epu32, _mm_packs_epi32, _mm_packus_epi16, _mm_set1_epi8, _mm_set1_epi16,
        _mm_set1_epi32, _mm_setr_epi16, _mm_shuffle_epi32, _mm_slli_epi32, _mm_srai_epi32,
        _mm_srli_si128, _mm_sub_epi32, _mm_unpackhi_epi32, _mm_unpackhi_epi64, _mm_unpacklo_epi32,
        _mm_unpacklo_epi64, _mm256_add_epi32, _mm256_castsi256_si128, _mm256_extracti128_si256,
        _mm256_madd_epi16, _mm256_mullo_epi32, _mm256_packs_epi32, _mm256_permute4x64_epi64,
        _mm256_set1_epi16, _mm256_set1_epi32, _mm256_setr_epi16, _mm256_slli_epi32,
        _mm256_srai_epi32, _mm256_sub_epi32,
    };
    use ferrisma_simd::x86 as xsimd;

    use super::{
        CB_B, CB_G, CB_R, CBCR_BIAS, CONST_BITS, CR_B, CR_G, CR_R, FIX_0_298_631_336,
        FIX_0_390_180_644, FIX_0_541_196_100, FIX_0_765_366_865, FIX_0_899_976_223,
        FIX_1_175_875_602, FIX_1_501_321_110, FIX_1_847_759_065, FIX_1_961_570_560,
        FIX_2_053_119_869, FIX_2_562_915_447, FIX_3_072_711_026, PASS1_BITS, Y_B, Y_BIAS, Y_G, Y_R,
        rgb_row_to_ycbcr_scalar, rgba_row_to_ycbcr_opaque_scalar,
    };

    /// Exact signed 32×32→low32 multiply using pure SSE2 (`_mm_mul_epu32`, no SSE4.1).
    #[target_feature(enable = "sse2")]
    #[inline]
    fn mullo_epi32_sse2(a: __m128i, b: __m128i) -> __m128i {
        let even = _mm_mul_epu32(a, b);
        let odd = _mm_mul_epu32(_mm_srli_si128::<4>(a), _mm_srli_si128::<4>(b));
        _mm_unpacklo_epi32(
            _mm_shuffle_epi32::<0x08>(even),
            _mm_shuffle_epi32::<0x08>(odd),
        )
    }

    #[target_feature(enable = "sse2")]
    #[inline]
    fn transpose_4x4_sse2(r0: __m128i, r1: __m128i, r2: __m128i, r3: __m128i) -> [__m128i; 4] {
        let t0 = _mm_unpacklo_epi32(r0, r1);
        let t1 = _mm_unpackhi_epi32(r0, r1);
        let t2 = _mm_unpacklo_epi32(r2, r3);
        let t3 = _mm_unpackhi_epi32(r2, r3);
        [
            _mm_unpacklo_epi64(t0, t2),
            _mm_unpackhi_epi64(t0, t2),
            _mm_unpacklo_epi64(t1, t3),
            _mm_unpackhi_epi64(t1, t3),
        ]
    }

    #[target_feature(enable = "sse2")]
    #[inline]
    fn convert_4_rgb_sse2(r: [i16; 4], g: [i16; 4], b: [i16; 4]) -> ([u8; 4], [u8; 4], [u8; 4]) {
        // Pack (r0, g0, r1, g1, r2, g2, r3, g3) and (b0, 0, b1, 0, b2, 0, b3, 0).
        let rg = _mm_setr_epi16(r[0], g[0], r[1], g[1], r[2], g[2], r[3], g[3]);
        let b0 = _mm_setr_epi16(b[0], 0, b[1], 0, b[2], 0, b[3], 0);

        #[allow(clippy::cast_possible_truncation)]
        let ky_rg = _mm_setr_epi16(
            Y_R as i16, Y_G as i16, Y_R as i16, Y_G as i16, Y_R as i16, Y_G as i16, Y_R as i16,
            Y_G as i16,
        );
        #[allow(clippy::cast_possible_truncation)]
        let ky_b = _mm_set1_epi16(Y_B as i16);
        #[allow(clippy::cast_possible_truncation)]
        let kcb_rg = _mm_setr_epi16(
            CB_R as i16,
            CB_G as i16,
            CB_R as i16,
            CB_G as i16,
            CB_R as i16,
            CB_G as i16,
            CB_R as i16,
            CB_G as i16,
        );
        #[allow(clippy::cast_possible_truncation)]
        let kcb_b = _mm_set1_epi16(CB_B as i16);
        #[allow(clippy::cast_possible_truncation)]
        let kcr_rg = _mm_setr_epi16(
            CR_R as i16,
            CR_G as i16,
            CR_R as i16,
            CR_G as i16,
            CR_R as i16,
            CR_G as i16,
            CR_R as i16,
            CR_G as i16,
        );
        #[allow(clippy::cast_possible_truncation)]
        let kcr_b = _mm_set1_epi16(CR_B as i16);

        let y_bias = _mm_set1_epi32(Y_BIAS);
        let cbcr_bias = _mm_set1_epi32(CBCR_BIAS);

        let y32 = _mm_srai_epi32::<15>(_mm_add_epi32(
            _mm_add_epi32(_mm_madd_epi16(rg, ky_rg), _mm_madd_epi16(b0, ky_b)),
            y_bias,
        ));
        let cb32 = _mm_srai_epi32::<15>(_mm_add_epi32(
            _mm_add_epi32(_mm_madd_epi16(rg, kcb_rg), _mm_madd_epi16(b0, kcb_b)),
            cbcr_bias,
        ));
        let cr32 = _mm_srai_epi32::<15>(_mm_add_epi32(
            _mm_add_epi32(_mm_madd_epi16(rg, kcr_rg), _mm_madd_epi16(b0, kcr_b)),
            cbcr_bias,
        ));

        let y8 = _mm_packus_epi16(_mm_packs_epi32(y32, y32), _mm_packs_epi32(y32, y32));
        let cb8 = _mm_packus_epi16(_mm_packs_epi32(cb32, cb32), _mm_packs_epi32(cb32, cb32));
        let cr8 = _mm_packus_epi16(_mm_packs_epi32(cr32, cr32), _mm_packs_epi32(cr32, cr32));

        let mut ys = [0u8; 8];
        let mut cbs = [0u8; 8];
        let mut crs = [0u8; 8];
        xsimd::storel_epi64(&mut ys, y8);
        xsimd::storel_epi64(&mut cbs, cb8);
        xsimd::storel_epi64(&mut crs, cr8);
        (
            [ys[0], ys[1], ys[2], ys[3]],
            [cbs[0], cbs[1], cbs[2], cbs[3]],
            [crs[0], crs[1], crs[2], crs[3]],
        )
    }

    /// SSE2 RGB24 → planar `Y`, `Cb`, `Cr` (bit-identical to scalar).
    ///
    /// # Panics
    /// Panics if slice lengths do not match `y.len()`.
    ///
    /// # Safety
    /// Caller must verify x86-64 SSE2 support.
    #[target_feature(enable = "sse2")]
    pub fn rgb_row_to_ycbcr_sse2(rgb: &[u8], y: &mut [u8], cb: &mut [u8], cr: &mut [u8]) {
        let width = y.len();
        assert!(cb.len() >= width && cr.len() >= width && rgb.len() >= width * 3);
        let mut x = 0;
        while x + 4 <= width {
            let p = &rgb[x * 3..x * 3 + 12];
            let r = [
                i16::from(p[0]),
                i16::from(p[3]),
                i16::from(p[6]),
                i16::from(p[9]),
            ];
            let g = [
                i16::from(p[1]),
                i16::from(p[4]),
                i16::from(p[7]),
                i16::from(p[10]),
            ];
            let b = [
                i16::from(p[2]),
                i16::from(p[5]),
                i16::from(p[8]),
                i16::from(p[11]),
            ];
            let (yv, cbv, crv) = convert_4_rgb_sse2(r, g, b);
            y[x..x + 4].copy_from_slice(&yv);
            cb[x..x + 4].copy_from_slice(&cbv);
            cr[x..x + 4].copy_from_slice(&crv);
            x += 4;
        }
        if x < width {
            rgb_row_to_ycbcr_scalar(&rgb[x * 3..], &mut y[x..], &mut cb[x..], &mut cr[x..]);
        }
    }

    /// SSE2 RGBA32 → planar `Y`, `Cb`, `Cr` with exact opacity check (bit-identical to scalar).
    ///
    /// # Panics
    /// Panics if slice lengths do not match `y.len()`.
    ///
    /// # Safety
    /// Caller must verify x86-64 SSE2 support.
    #[target_feature(enable = "sse2")]
    pub fn rgba_row_to_ycbcr_opaque_sse2(
        rgba: &[u8],
        y: &mut [u8],
        cb: &mut [u8],
        cr: &mut [u8],
    ) -> bool {
        let width = y.len();
        assert!(cb.len() >= width && cr.len() >= width && rgba.len() >= width * 4);
        let all_ff = _mm_set1_epi8(-1);
        let mut x = 0;
        while x + 4 <= width {
            let v = xsimd::loadu_si128(&rgba[x * 4..]);
            let mask = _mm_movemask_epi8(_mm_cmpeq_epi8(v, all_ff));
            if (mask & 0x8888) != 0x8888 {
                return false;
            }
            let p = &rgba[x * 4..x * 4 + 16];
            let r = [
                i16::from(p[0]),
                i16::from(p[4]),
                i16::from(p[8]),
                i16::from(p[12]),
            ];
            let g = [
                i16::from(p[1]),
                i16::from(p[5]),
                i16::from(p[9]),
                i16::from(p[13]),
            ];
            let b = [
                i16::from(p[2]),
                i16::from(p[6]),
                i16::from(p[10]),
                i16::from(p[14]),
            ];
            let (yv, cbv, crv) = convert_4_rgb_sse2(r, g, b);
            y[x..x + 4].copy_from_slice(&yv);
            cb[x..x + 4].copy_from_slice(&cbv);
            cr[x..x + 4].copy_from_slice(&crv);
            x += 4;
        }
        if x < width {
            return rgba_row_to_ycbcr_opaque_scalar(
                &rgba[x * 4..],
                &mut y[x..],
                &mut cb[x..],
                &mut cr[x..],
            );
        }
        true
    }

    #[target_feature(enable = "avx2")]
    #[inline]
    fn convert_8_rgb_avx2(r: [i16; 8], g: [i16; 8], b: [i16; 8]) -> ([u8; 8], [u8; 8], [u8; 8]) {
        let rg = _mm256_setr_epi16(
            r[0], g[0], r[1], g[1], r[2], g[2], r[3], g[3], r[4], g[4], r[5], g[5], r[6], g[6],
            r[7], g[7],
        );
        let b0 = _mm256_setr_epi16(
            b[0], 0, b[1], 0, b[2], 0, b[3], 0, b[4], 0, b[5], 0, b[6], 0, b[7], 0,
        );

        #[allow(clippy::cast_possible_truncation)]
        let ky_rg = _mm256_setr_epi16(
            Y_R as i16, Y_G as i16, Y_R as i16, Y_G as i16, Y_R as i16, Y_G as i16, Y_R as i16,
            Y_G as i16, Y_R as i16, Y_G as i16, Y_R as i16, Y_G as i16, Y_R as i16, Y_G as i16,
            Y_R as i16, Y_G as i16,
        );
        #[allow(clippy::cast_possible_truncation)]
        let ky_b = _mm256_set1_epi16(Y_B as i16);
        #[allow(clippy::cast_possible_truncation)]
        let kcb_rg = _mm256_setr_epi16(
            CB_R as i16,
            CB_G as i16,
            CB_R as i16,
            CB_G as i16,
            CB_R as i16,
            CB_G as i16,
            CB_R as i16,
            CB_G as i16,
            CB_R as i16,
            CB_G as i16,
            CB_R as i16,
            CB_G as i16,
            CB_R as i16,
            CB_G as i16,
            CB_R as i16,
            CB_G as i16,
        );
        #[allow(clippy::cast_possible_truncation)]
        let kcb_b = _mm256_set1_epi16(CB_B as i16);
        #[allow(clippy::cast_possible_truncation)]
        let kcr_rg = _mm256_setr_epi16(
            CR_R as i16,
            CR_G as i16,
            CR_R as i16,
            CR_G as i16,
            CR_R as i16,
            CR_G as i16,
            CR_R as i16,
            CR_G as i16,
            CR_R as i16,
            CR_G as i16,
            CR_R as i16,
            CR_G as i16,
            CR_R as i16,
            CR_G as i16,
            CR_R as i16,
            CR_G as i16,
        );
        #[allow(clippy::cast_possible_truncation)]
        let kcr_b = _mm256_set1_epi16(CR_B as i16);

        let y_bias = _mm256_set1_epi32(Y_BIAS);
        let cbcr_bias = _mm256_set1_epi32(CBCR_BIAS);

        let y32 = _mm256_srai_epi32::<15>(_mm256_add_epi32(
            _mm256_add_epi32(_mm256_madd_epi16(rg, ky_rg), _mm256_madd_epi16(b0, ky_b)),
            y_bias,
        ));
        let cb32 = _mm256_srai_epi32::<15>(_mm256_add_epi32(
            _mm256_add_epi32(_mm256_madd_epi16(rg, kcb_rg), _mm256_madd_epi16(b0, kcb_b)),
            cbcr_bias,
        ));
        let cr32 = _mm256_srai_epi32::<15>(_mm256_add_epi32(
            _mm256_add_epi32(_mm256_madd_epi16(rg, kcr_rg), _mm256_madd_epi16(b0, kcr_b)),
            cbcr_bias,
        ));

        let pack_8 = |v: __m256i| -> [u8; 8] {
            let p16 = _mm256_permute4x64_epi64::<0xD8>(_mm256_packs_epi32(v, v));
            let lo128 = _mm256_castsi256_si128(p16);
            let p8 = _mm_packus_epi16(lo128, lo128);
            let mut out = [0u8; 8];
            xsimd::storel_epi64(&mut out, p8);
            out
        };
        (pack_8(y32), pack_8(cb32), pack_8(cr32))
    }

    /// AVX2 RGB24 → planar `Y`, `Cb`, `Cr` (bit-identical to scalar).
    ///
    /// # Panics
    /// Panics if slice lengths do not match `y.len()`.
    ///
    /// # Safety
    /// Caller must verify x86-64 AVX2 support.
    #[target_feature(enable = "avx2")]
    pub fn rgb_row_to_ycbcr_avx2(rgb: &[u8], y: &mut [u8], cb: &mut [u8], cr: &mut [u8]) {
        let width = y.len();
        assert!(cb.len() >= width && cr.len() >= width && rgb.len() >= width * 3);
        let mut x = 0;
        while x + 8 <= width {
            let p = &rgb[x * 3..x * 3 + 24];
            let r = [
                i16::from(p[0]),
                i16::from(p[3]),
                i16::from(p[6]),
                i16::from(p[9]),
                i16::from(p[12]),
                i16::from(p[15]),
                i16::from(p[18]),
                i16::from(p[21]),
            ];
            let g = [
                i16::from(p[1]),
                i16::from(p[4]),
                i16::from(p[7]),
                i16::from(p[10]),
                i16::from(p[13]),
                i16::from(p[16]),
                i16::from(p[19]),
                i16::from(p[22]),
            ];
            let b = [
                i16::from(p[2]),
                i16::from(p[5]),
                i16::from(p[8]),
                i16::from(p[11]),
                i16::from(p[14]),
                i16::from(p[17]),
                i16::from(p[20]),
                i16::from(p[23]),
            ];
            let (yv, cbv, crv) = convert_8_rgb_avx2(r, g, b);
            y[x..x + 8].copy_from_slice(&yv);
            cb[x..x + 8].copy_from_slice(&cbv);
            cr[x..x + 8].copy_from_slice(&crv);
            x += 8;
        }
        if x < width {
            rgb_row_to_ycbcr_sse2(&rgb[x * 3..], &mut y[x..], &mut cb[x..], &mut cr[x..]);
        }
    }

    /// AVX2 RGBA32 → planar `Y`, `Cb`, `Cr` with exact opacity check (bit-identical to scalar).
    ///
    /// # Panics
    /// Panics if slice lengths do not match `y.len()`.
    ///
    /// # Safety
    /// Caller must verify x86-64 AVX2 support.
    #[target_feature(enable = "avx2")]
    pub fn rgba_row_to_ycbcr_opaque_avx2(
        rgba: &[u8],
        y: &mut [u8],
        cb: &mut [u8],
        cr: &mut [u8],
    ) -> bool {
        let width = y.len();
        assert!(cb.len() >= width && cr.len() >= width && rgba.len() >= width * 4);
        let all_ff = _mm_set1_epi8(-1);
        let mut x = 0;
        while x + 8 <= width {
            let v0 = xsimd::loadu_si128(&rgba[x * 4..]);
            let v1 = xsimd::loadu_si128(&rgba[x * 4 + 16..]);
            let m0 = _mm_movemask_epi8(_mm_cmpeq_epi8(v0, all_ff));
            let m1 = _mm_movemask_epi8(_mm_cmpeq_epi8(v1, all_ff));
            if (m0 & 0x8888) != 0x8888 || (m1 & 0x8888) != 0x8888 {
                return false;
            }
            let p = &rgba[x * 4..x * 4 + 32];
            let r = [
                i16::from(p[0]),
                i16::from(p[4]),
                i16::from(p[8]),
                i16::from(p[12]),
                i16::from(p[16]),
                i16::from(p[20]),
                i16::from(p[24]),
                i16::from(p[28]),
            ];
            let g = [
                i16::from(p[1]),
                i16::from(p[5]),
                i16::from(p[9]),
                i16::from(p[13]),
                i16::from(p[17]),
                i16::from(p[21]),
                i16::from(p[25]),
                i16::from(p[29]),
            ];
            let b = [
                i16::from(p[2]),
                i16::from(p[6]),
                i16::from(p[10]),
                i16::from(p[14]),
                i16::from(p[18]),
                i16::from(p[22]),
                i16::from(p[26]),
                i16::from(p[30]),
            ];
            let (yv, cbv, crv) = convert_8_rgb_avx2(r, g, b);
            y[x..x + 8].copy_from_slice(&yv);
            cb[x..x + 8].copy_from_slice(&cbv);
            cr[x..x + 8].copy_from_slice(&crv);
            x += 8;
        }
        if x < width {
            return rgba_row_to_ycbcr_opaque_sse2(
                &rgba[x * 4..],
                &mut y[x..],
                &mut cb[x..],
                &mut cr[x..],
            );
        }
        true
    }

    #[target_feature(enable = "sse2")]
    #[inline]
    fn dct_1d_4wide_sse2<const SHIFT_EVEN: i32, const SHIFT_ODD: i32, const IS_PASS1: bool>(
        x: [__m128i; 8],
    ) -> [__m128i; 8] {
        let t0 = _mm_add_epi32(x[0], x[7]);
        let t1 = _mm_add_epi32(x[1], x[6]);
        let t2 = _mm_add_epi32(x[2], x[5]);
        let t3 = _mm_add_epi32(x[3], x[4]);

        let t10 = _mm_add_epi32(t0, t3);
        let t13 = _mm_sub_epi32(t0, t3);
        let t11 = _mm_add_epi32(t1, t2);
        let t12 = _mm_sub_epi32(t1, t2);

        let even_round = _mm_set1_epi32(if IS_PASS1 { 0 } else { 1 << (SHIFT_EVEN - 1) });
        let odd_round = _mm_set1_epi32(1 << (SHIFT_ODD - 1));

        let out0 = if IS_PASS1 {
            _mm_slli_epi32::<{ PASS1_BITS.cast_signed() }>(_mm_add_epi32(t10, t11))
        } else {
            _mm_srai_epi32::<SHIFT_EVEN>(_mm_add_epi32(_mm_add_epi32(t10, t11), even_round))
        };
        let out4 = if IS_PASS1 {
            _mm_slli_epi32::<{ PASS1_BITS.cast_signed() }>(_mm_sub_epi32(t10, t11))
        } else {
            _mm_srai_epi32::<SHIFT_EVEN>(_mm_add_epi32(_mm_sub_epi32(t10, t11), even_round))
        };

        let z1 = mullo_epi32_sse2(_mm_add_epi32(t12, t13), _mm_set1_epi32(FIX_0_541_196_100));
        let out2 = _mm_srai_epi32::<SHIFT_ODD>(_mm_add_epi32(
            _mm_add_epi32(z1, mullo_epi32_sse2(t13, _mm_set1_epi32(FIX_0_765_366_865))),
            odd_round,
        ));
        let out6 = _mm_srai_epi32::<SHIFT_ODD>(_mm_add_epi32(
            _mm_sub_epi32(z1, mullo_epi32_sse2(t12, _mm_set1_epi32(FIX_1_847_759_065))),
            odd_round,
        ));

        let t4 = _mm_sub_epi32(x[3], x[4]);
        let t5 = _mm_sub_epi32(x[2], x[5]);
        let t6 = _mm_sub_epi32(x[1], x[6]);
        let t7 = _mm_sub_epi32(x[0], x[7]);

        let z1 = _mm_add_epi32(t4, t7);
        let z2 = _mm_add_epi32(t5, t6);
        let z3 = _mm_add_epi32(t4, t6);
        let z4 = _mm_add_epi32(t5, t7);
        let z5 = mullo_epi32_sse2(_mm_add_epi32(z3, z4), _mm_set1_epi32(FIX_1_175_875_602));

        let p4 = mullo_epi32_sse2(t4, _mm_set1_epi32(FIX_0_298_631_336));
        let p5 = mullo_epi32_sse2(t5, _mm_set1_epi32(FIX_2_053_119_869));
        let p6 = mullo_epi32_sse2(t6, _mm_set1_epi32(FIX_3_072_711_026));
        let p7 = mullo_epi32_sse2(t7, _mm_set1_epi32(FIX_1_501_321_110));
        let m1 = mullo_epi32_sse2(z1, _mm_set1_epi32(-FIX_0_899_976_223));
        let m2 = mullo_epi32_sse2(z2, _mm_set1_epi32(-FIX_2_562_915_447));
        let m3 = _mm_add_epi32(mullo_epi32_sse2(z3, _mm_set1_epi32(-FIX_1_961_570_560)), z5);
        let m4 = _mm_add_epi32(mullo_epi32_sse2(z4, _mm_set1_epi32(-FIX_0_390_180_644)), z5);

        let out7 = _mm_srai_epi32::<SHIFT_ODD>(_mm_add_epi32(
            _mm_add_epi32(_mm_add_epi32(p4, m1), m3),
            odd_round,
        ));
        let out5 = _mm_srai_epi32::<SHIFT_ODD>(_mm_add_epi32(
            _mm_add_epi32(_mm_add_epi32(p5, m2), m4),
            odd_round,
        ));
        let out3 = _mm_srai_epi32::<SHIFT_ODD>(_mm_add_epi32(
            _mm_add_epi32(_mm_add_epi32(p6, m2), m3),
            odd_round,
        ));
        let out1 = _mm_srai_epi32::<SHIFT_ODD>(_mm_add_epi32(
            _mm_add_epi32(_mm_add_epi32(p7, m1), m4),
            odd_round,
        ));

        [out0, out1, out2, out3, out4, out5, out6, out7]
    }

    /// SSE2 8×8 integer forward DCT (bit-identical to [`crate::dct::fdct_8x8_scalar`]).
    ///
    /// # Safety
    /// Caller must verify x86-64 SSE2 support.
    #[target_feature(enable = "sse2")]
    #[must_use]
    pub fn fdct_8x8_sse2(input: &[i16; 64]) -> [i16; 64] {
        const P1_ODD: i32 = (CONST_BITS - PASS1_BITS).cast_signed();
        const P2_EVEN: i32 = (PASS1_BITS + 3).cast_signed();
        const P2_ODD: i32 = (CONST_BITS + PASS1_BITS + 3).cast_signed();

        let mut lo = [_mm_set1_epi32(0); 8];
        let mut hi = [_mm_set1_epi32(0); 8];
        for r in 0..8 {
            let b = r * 8;
            lo[r] = core::arch::x86_64::_mm_setr_epi32(
                i32::from(input[b]),
                i32::from(input[b + 1]),
                i32::from(input[b + 2]),
                i32::from(input[b + 3]),
            );
            hi[r] = core::arch::x86_64::_mm_setr_epi32(
                i32::from(input[b + 4]),
                i32::from(input[b + 5]),
                i32::from(input[b + 6]),
                i32::from(input[b + 7]),
            );
        }

        let tl = transpose_4x4_sse2(lo[0], lo[1], lo[2], lo[3]);
        let tr = transpose_4x4_sse2(hi[0], hi[1], hi[2], hi[3]);
        let bl = transpose_4x4_sse2(lo[4], lo[5], lo[6], lo[7]);
        let br = transpose_4x4_sse2(hi[4], hi[5], hi[6], hi[7]);

        let p1_top = dct_1d_4wide_sse2::<1, P1_ODD, true>([
            tl[0], tl[1], tl[2], tl[3], tr[0], tr[1], tr[2], tr[3],
        ]);
        let p1_bot = dct_1d_4wide_sse2::<1, P1_ODD, true>([
            bl[0], bl[1], bl[2], bl[3], br[0], br[1], br[2], br[3],
        ]);

        let r_tl = transpose_4x4_sse2(p1_top[0], p1_top[1], p1_top[2], p1_top[3]);
        let r_tr = transpose_4x4_sse2(p1_top[4], p1_top[5], p1_top[6], p1_top[7]);
        let r_bl = transpose_4x4_sse2(p1_bot[0], p1_bot[1], p1_bot[2], p1_bot[3]);
        let r_br = transpose_4x4_sse2(p1_bot[4], p1_bot[5], p1_bot[6], p1_bot[7]);

        let p2_left = dct_1d_4wide_sse2::<P2_EVEN, P2_ODD, false>([
            r_tl[0], r_tl[1], r_tl[2], r_tl[3], r_bl[0], r_bl[1], r_bl[2], r_bl[3],
        ]);
        let p2_right = dct_1d_4wide_sse2::<P2_EVEN, P2_ODD, false>([
            r_tr[0], r_tr[1], r_tr[2], r_tr[3], r_br[0], r_br[1], r_br[2], r_br[3],
        ]);

        let mut out = [0i16; 64];
        for r in 0..8 {
            let row = _mm_packs_epi32(p2_left[r], p2_right[r]);
            xsimd::storeu_si128(&mut out[r * 8..], row);
        }
        out
    }

    #[target_feature(enable = "avx2")]
    #[inline]
    fn dct_1d_8wide_avx2<const SHIFT_EVEN: i32, const SHIFT_ODD: i32, const IS_PASS1: bool>(
        x: [__m256i; 8],
    ) -> [__m256i; 8] {
        let t0 = _mm256_add_epi32(x[0], x[7]);
        let t1 = _mm256_add_epi32(x[1], x[6]);
        let t2 = _mm256_add_epi32(x[2], x[5]);
        let t3 = _mm256_add_epi32(x[3], x[4]);

        let t10 = _mm256_add_epi32(t0, t3);
        let t13 = _mm256_sub_epi32(t0, t3);
        let t11 = _mm256_add_epi32(t1, t2);
        let t12 = _mm256_sub_epi32(t1, t2);

        let even_round = _mm256_set1_epi32(if IS_PASS1 { 0 } else { 1 << (SHIFT_EVEN - 1) });
        let odd_round = _mm256_set1_epi32(1 << (SHIFT_ODD - 1));

        let out0 = if IS_PASS1 {
            _mm256_slli_epi32::<{ PASS1_BITS.cast_signed() }>(_mm256_add_epi32(t10, t11))
        } else {
            _mm256_srai_epi32::<SHIFT_EVEN>(_mm256_add_epi32(
                _mm256_add_epi32(t10, t11),
                even_round,
            ))
        };
        let out4 = if IS_PASS1 {
            _mm256_slli_epi32::<{ PASS1_BITS.cast_signed() }>(_mm256_sub_epi32(t10, t11))
        } else {
            _mm256_srai_epi32::<SHIFT_EVEN>(_mm256_add_epi32(
                _mm256_sub_epi32(t10, t11),
                even_round,
            ))
        };

        let z1 = _mm256_mullo_epi32(
            _mm256_add_epi32(t12, t13),
            _mm256_set1_epi32(FIX_0_541_196_100),
        );
        let out2 = _mm256_srai_epi32::<SHIFT_ODD>(_mm256_add_epi32(
            _mm256_add_epi32(
                z1,
                _mm256_mullo_epi32(t13, _mm256_set1_epi32(FIX_0_765_366_865)),
            ),
            odd_round,
        ));
        let out6 = _mm256_srai_epi32::<SHIFT_ODD>(_mm256_add_epi32(
            _mm256_sub_epi32(
                z1,
                _mm256_mullo_epi32(t12, _mm256_set1_epi32(FIX_1_847_759_065)),
            ),
            odd_round,
        ));

        let t4 = _mm256_sub_epi32(x[3], x[4]);
        let t5 = _mm256_sub_epi32(x[2], x[5]);
        let t6 = _mm256_sub_epi32(x[1], x[6]);
        let t7 = _mm256_sub_epi32(x[0], x[7]);

        let z1 = _mm256_add_epi32(t4, t7);
        let z2 = _mm256_add_epi32(t5, t6);
        let z3 = _mm256_add_epi32(t4, t6);
        let z4 = _mm256_add_epi32(t5, t7);
        let z5 = _mm256_mullo_epi32(
            _mm256_add_epi32(z3, z4),
            _mm256_set1_epi32(FIX_1_175_875_602),
        );

        let p4 = _mm256_mullo_epi32(t4, _mm256_set1_epi32(FIX_0_298_631_336));
        let p5 = _mm256_mullo_epi32(t5, _mm256_set1_epi32(FIX_2_053_119_869));
        let p6 = _mm256_mullo_epi32(t6, _mm256_set1_epi32(FIX_3_072_711_026));
        let p7 = _mm256_mullo_epi32(t7, _mm256_set1_epi32(FIX_1_501_321_110));
        let m1 = _mm256_mullo_epi32(z1, _mm256_set1_epi32(-FIX_0_899_976_223));
        let m2 = _mm256_mullo_epi32(z2, _mm256_set1_epi32(-FIX_2_562_915_447));
        let m3 = _mm256_add_epi32(
            _mm256_mullo_epi32(z3, _mm256_set1_epi32(-FIX_1_961_570_560)),
            z5,
        );
        let m4 = _mm256_add_epi32(
            _mm256_mullo_epi32(z4, _mm256_set1_epi32(-FIX_0_390_180_644)),
            z5,
        );

        let out7 = _mm256_srai_epi32::<SHIFT_ODD>(_mm256_add_epi32(
            _mm256_add_epi32(_mm256_add_epi32(p4, m1), m3),
            odd_round,
        ));
        let out5 = _mm256_srai_epi32::<SHIFT_ODD>(_mm256_add_epi32(
            _mm256_add_epi32(_mm256_add_epi32(p5, m2), m4),
            odd_round,
        ));
        let out3 = _mm256_srai_epi32::<SHIFT_ODD>(_mm256_add_epi32(
            _mm256_add_epi32(_mm256_add_epi32(p6, m2), m3),
            odd_round,
        ));
        let out1 = _mm256_srai_epi32::<SHIFT_ODD>(_mm256_add_epi32(
            _mm256_add_epi32(_mm256_add_epi32(p7, m1), m4),
            odd_round,
        ));

        [out0, out1, out2, out3, out4, out5, out6, out7]
    }

    #[target_feature(enable = "avx2")]
    #[inline]
    fn transpose_8x8_avx2(m: [__m256i; 8]) -> [__m256i; 8] {
        use core::arch::x86_64::{
            _mm256_permute2x128_si256, _mm256_unpackhi_epi32, _mm256_unpackhi_epi64,
            _mm256_unpacklo_epi32, _mm256_unpacklo_epi64,
        };
        let t0 = _mm256_unpacklo_epi32(m[0], m[1]);
        let t1 = _mm256_unpackhi_epi32(m[0], m[1]);
        let t2 = _mm256_unpacklo_epi32(m[2], m[3]);
        let t3 = _mm256_unpackhi_epi32(m[2], m[3]);
        let t4 = _mm256_unpacklo_epi32(m[4], m[5]);
        let t5 = _mm256_unpackhi_epi32(m[4], m[5]);
        let t6 = _mm256_unpacklo_epi32(m[6], m[7]);
        let t7 = _mm256_unpackhi_epi32(m[6], m[7]);

        let s0 = _mm256_unpacklo_epi64(t0, t2);
        let s1 = _mm256_unpackhi_epi64(t0, t2);
        let s2 = _mm256_unpacklo_epi64(t1, t3);
        let s3 = _mm256_unpackhi_epi64(t1, t3);
        let s4 = _mm256_unpacklo_epi64(t4, t6);
        let s5 = _mm256_unpackhi_epi64(t4, t6);
        let s6 = _mm256_unpacklo_epi64(t5, t7);
        let s7 = _mm256_unpackhi_epi64(t5, t7);

        [
            _mm256_permute2x128_si256::<0x20>(s0, s4),
            _mm256_permute2x128_si256::<0x20>(s1, s5),
            _mm256_permute2x128_si256::<0x20>(s2, s6),
            _mm256_permute2x128_si256::<0x20>(s3, s7),
            _mm256_permute2x128_si256::<0x31>(s0, s4),
            _mm256_permute2x128_si256::<0x31>(s1, s5),
            _mm256_permute2x128_si256::<0x31>(s2, s6),
            _mm256_permute2x128_si256::<0x31>(s3, s7),
        ]
    }

    /// AVX2 8×8 integer forward DCT (bit-identical to [`crate::dct::fdct_8x8_scalar`]).
    ///
    /// # Safety
    /// Caller must verify x86-64 AVX2 support.
    #[target_feature(enable = "avx2")]
    #[must_use]
    pub fn fdct_8x8_avx2(input: &[i16; 64]) -> [i16; 64] {
        use core::arch::x86_64::_mm256_cvtepi16_epi32;
        const P1_ODD: i32 = (CONST_BITS - PASS1_BITS).cast_signed();
        const P2_EVEN: i32 = (PASS1_BITS + 3).cast_signed();
        const P2_ODD: i32 = (CONST_BITS + PASS1_BITS + 3).cast_signed();

        let mut rows = [_mm256_set1_epi32(0); 8];
        for r in 0..8 {
            let v16 = xsimd::loadu_si128(&input[r * 8..]);
            rows[r] = _mm256_cvtepi16_epi32(v16);
        }

        // Transpose -> Pass 1 (all 8 rows in parallel) -> Transpose -> Pass 2 (all 8 cols in parallel).
        let cols = transpose_8x8_avx2(rows);
        let p1 = dct_1d_8wide_avx2::<1, P1_ODD, true>(cols);
        let p1_rows = transpose_8x8_avx2(p1);
        let p2 = dct_1d_8wide_avx2::<P2_EVEN, P2_ODD, false>(p1_rows);

        let mut out = [0i16; 64];
        for r in 0..8 {
            let lo = _mm256_castsi256_si128(p2[r]);
            let hi = _mm256_extracti128_si256::<1>(p2[r]);
            xsimd::storeu_si128(&mut out[r * 8..], _mm_packs_epi32(lo, hi));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_supported_simd_levels_match_scalar_bit_identically() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next_u8 = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 56) as u8
        };

        let mut block = [0i16; 64];
        for v in &mut block {
            *v = i16::from(next_u8()) - 128;
        }
        let scalar_dct = fdct_8x8_scalar(&block);
        assert_eq!(scalar_dct, fdct_8x8(&block));

        let width = 37usize;
        let rgb: Vec<u8> = (0..width * 3).map(|_| next_u8()).collect();
        let mut rgba = Vec::with_capacity(width * 4);
        for px in rgb.as_chunks::<3>().0 {
            rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
        let (mut ys, mut cbs, mut crs) = (vec![0u8; width], vec![0u8; width], vec![0u8; width]);
        rgb_row_to_ycbcr_scalar(&rgb, &mut ys, &mut cbs, &mut crs);

        #[cfg(target_arch = "x86_64")]
        {
            let f = CpuFeatures::detect();
            if f.sse2 {
                // SAFETY: `f.sse2` verified x86-64 SSE2 support.
                let d = unsafe { x86_impl::fdct_8x8_sse2(&block) };
                assert_eq!(scalar_dct, d, "SSE2 FDCT mismatch");

                let (mut y2, mut cb2, mut cr2) =
                    (vec![0u8; width], vec![0u8; width], vec![0u8; width]);
                // SAFETY: `f.sse2` verified x86-64 SSE2 support.
                unsafe { x86_impl::rgb_row_to_ycbcr_sse2(&rgb, &mut y2, &mut cb2, &mut cr2) };
                assert_eq!((&ys, &cbs, &crs), (&y2, &cb2, &cr2));

                // SAFETY: `f.sse2` verified x86-64 SSE2 support.
                let ok = unsafe {
                    x86_impl::rgba_row_to_ycbcr_opaque_sse2(&rgba, &mut y2, &mut cb2, &mut cr2)
                };
                assert!(ok);
                assert_eq!((&ys, &cbs, &crs), (&y2, &cb2, &cr2));
            }
            if f.avx2 {
                // SAFETY: `f.avx2` verified x86-64 AVX2 support.
                let d = unsafe { x86_impl::fdct_8x8_avx2(&block) };
                assert_eq!(scalar_dct, d, "AVX2 FDCT mismatch");

                let (mut y2, mut cb2, mut cr2) =
                    (vec![0u8; width], vec![0u8; width], vec![0u8; width]);
                // SAFETY: `f.avx2` verified x86-64 AVX2 support.
                unsafe { x86_impl::rgb_row_to_ycbcr_avx2(&rgb, &mut y2, &mut cb2, &mut cr2) };
                assert_eq!((&ys, &cbs, &crs), (&y2, &cb2, &cr2));

                // SAFETY: `f.avx2` verified x86-64 AVX2 support.
                let ok = unsafe {
                    x86_impl::rgba_row_to_ycbcr_opaque_avx2(&rgba, &mut y2, &mut cb2, &mut cr2)
                };
                assert!(ok);
                assert_eq!((&ys, &cbs, &crs), (&y2, &cb2, &cr2));
            }
        }
    }
}
