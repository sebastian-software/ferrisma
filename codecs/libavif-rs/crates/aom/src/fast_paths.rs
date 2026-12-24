//! Safe, bit-identical hot-path implementations for `ferrisma-libaom` (#625).
//!
//! All functions in this module forbid `unsafe` code and produce outputs
//! bit-identical to the translated C `libaom 3.15.2` helpers they accelerate:
//!
//! - Quantization with quantization matrices (`quantize_fp_qmatrix`,
//!   `highbd_quantize_fp_qmatrix`, `quantize_b_qmatrix`,
//!   `highbd_quantize_b_qmatrix`), which upstream `libaom 3.15.2` runs on scalar
//!   indirect `scan[i]` loops under `libavif`'s default `AOM_TUNE_IQ`.
//!   Processing contiguous slices in linear `0..n_coeffs` order with `iscan`
//!   eliminates `scan[i]` gather/scatter, removes `memset` and `idx_arr[4096]`
//!   stack zero-initialization, removes per-coefficient branch mispredictions,
//!   and accelerates the entire `0..n` loop (including DC + first 7 AC) with
//!   safe value-based NEON (`aarch64`) and AVX2 (`x86_64`) intrinsics.
//! - Superblock Sobel + HOG gradient computation (`compute_gradient_info_sb_u8`,
//!   `compute_gradient_info_sb_u16`), replacing the per-pixel 32-bit integer
//!   division `(dy << 16) / dx` with an exact zero-division 5-step binary search.
//! - Transform-domain distortion with quantization matrices (`block_error_qm`),
//!   a scalar 64-bit loop upstream, in 32-bit products that vectorize.
//!
//! Output buffers use `&mut [MaybeUninit<T>]` so callers may soundly pass
//! freshly `malloc`-allocated or uninitialized stack scratch buffers.
#![forbid(unsafe_code)]

use core::mem::MaybeUninit;
use std::sync::OnceLock;

const AOM_QM_BITS: u32 = 5;
const AOM_QM_HALF: i32 = 1 << (AOM_QM_BITS - 1);
/// Upper bound on `|coeff|` for which `(abs_c + rounding) * 255` and the
/// subsequent `((tmp * quant) >> 16) + tmp` step stay strictly within `i32`
/// (maximum real 12-bit AV1 64x64 transform coefficient is `< 1 << 20`).
const FAST_I32_COEFF_LIMIT: u32 = 1 << 21;

/// `HAS_NEON` bit in `aom_ports/arm.h` (`aom_arm_cpu_caps()`).
#[cfg(any(target_arch = "aarch64", test))]
const AOM_HAS_NEON: u64 = 1 << 0;
/// `HAS_AVX2` bit in `aom_ports/x86.h` (`x86_simd_caps()`).
#[cfg(any(target_arch = "x86_64", test))]
const AOM_HAS_AVX2: u64 = 0x80;

/// Parse an integer matching C `strtol(s, NULL, 0)` / `strtoul(s, NULL, 0)`
/// semantics used by `libaom`'s `AOM_SIMD_CAPS` and `AOM_SIMD_CAPS_MASK`.
fn parse_c_radix0(s: &str) -> u64 {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let mut neg = false;
    if i < bytes.len() {
        match bytes[i] {
            b'-' => {
                neg = true;
                i += 1;
            }
            b'+' => {
                i += 1;
            }
            _ => {}
        }
    }
    let radix: u32 =
        if i + 1 < bytes.len() && bytes[i] == b'0' && matches!(bytes[i + 1], b'x' | b'X') {
            i += 2;
            16
        } else if i < bytes.len() && bytes[i] == b'0' {
            8
        } else {
            10
        };
    let mut acc: u64 = 0;
    while i < bytes.len() {
        let d = match bytes[i] {
            b'0'..=b'9' => (bytes[i] - b'0') as u32,
            b'a'..=b'f' => (bytes[i] - b'a' + 10) as u32,
            b'A'..=b'F' => (bytes[i] - b'A' + 10) as u32,
            _ => break,
        };
        if d >= radix {
            break;
        }
        acc = acc
            .wrapping_mul(u64::from(radix))
            .wrapping_add(u64::from(d));
        i += 1;
    }
    if neg {
        acc.wrapping_neg()
    } else {
        acc
    }
}

/// Evaluate whether `AOM_SIMD_CAPS` / `AOM_SIMD_CAPS_MASK` permit `cap_bit`.
///
/// Mirrors `aom_arm_cpu_caps()` and `x86_simd_caps()`: a non-empty
/// `AOM_SIMD_CAPS` overrides detected caps directly; otherwise a non-empty
/// `AOM_SIMD_CAPS_MASK` masks detected caps.
fn env_allows_cap_from(caps_env: Option<&str>, mask_env: Option<&str>, cap_bit: u64) -> bool {
    if let Some(v) = caps_env.filter(|s| !s.is_empty()) {
        return (parse_c_radix0(v) & cap_bit) != 0;
    }
    if let Some(v) = mask_env.filter(|s| !s.is_empty()) {
        return (parse_c_radix0(v) & cap_bit) != 0;
    }
    true
}

fn env_allows_cap(cap_bit: u64) -> bool {
    let caps = std::env::var("AOM_SIMD_CAPS").ok();
    let mask = std::env::var("AOM_SIMD_CAPS_MASK").ok();
    env_allows_cap_from(caps.as_deref(), mask.as_deref(), cap_bit)
}

/// Returns true iff NEON fast paths are permitted by `libaom`'s effective RTCD
/// capabilities (cached per process, matching `setup_rtcd_internal()`).
#[cfg(target_arch = "aarch64")]
#[inline]
pub(crate) fn neon_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| env_allows_cap(AOM_HAS_NEON))
}

/// Returns true iff AVX2 fast paths are both supported by hardware and
/// permitted by `libaom`'s effective RTCD capabilities (cached per process,
/// matching `setup_rtcd_internal()`).
#[cfg(target_arch = "x86_64")]
#[inline]
pub(crate) fn avx2_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED
        .get_or_init(|| std::arch::is_x86_feature_detected!("avx2") && env_allows_cap(AOM_HAS_AVX2))
}

#[inline(always)]
const fn log_scaled(val: i16, log_scale: i32) -> i32 {
    let ls = log_scale as u32;
    (val as i32 + ((1i32 << ls) >> 1)) >> ls
}

#[inline(always)]
fn horizontal_max_i32_8(lanes: [i32; 8]) -> i32 {
    let a = lanes[0].max(lanes[1]).max(lanes[2].max(lanes[3]));
    let b = lanes[4].max(lanes[5]).max(lanes[6].max(lanes[7]));
    a.max(b)
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn scalar_fp_elem<const CLAMP_I16: bool>(
    c: i32,
    qm: u8,
    iqm: u8,
    iscan: i16,
    qc: &mut MaybeUninit<i32>,
    dqc: &mut MaybeUninit<i32>,
    rounding: i32,
    quant: i32,
    dequant: i32,
    thresh: i64,
    qshift: u32,
    ls: u32,
    eob: &mut i32,
) {
    let sign = c >> 31;
    let abs_c = i64::from((c ^ sign).wrapping_sub(sign));
    let wt = i64::from(qm);
    if abs_c * wt >= thresh {
        let tmp = if CLAMP_I16 {
            (abs_c + i64::from(rounding)).clamp(i64::from(i16::MIN), i64::from(i16::MAX))
        } else {
            abs_c + i64::from(rounding)
        };
        let abs_q = ((tmp * i64::from(quant) * wt) >> qshift) as i32;
        let deq = (dequant * i32::from(iqm) + AOM_QM_HALF) >> AOM_QM_BITS;
        let abs_dq = abs_q.wrapping_mul(deq) >> ls;
        qc.write((abs_q ^ sign).wrapping_sub(sign));
        dqc.write((abs_dq ^ sign).wrapping_sub(sign));
        if abs_q != 0 {
            *eob = (*eob).max(i32::from(iscan));
        }
    } else {
        qc.write(0);
        dqc.write(0);
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn scalar_b_elem<const HIGHBD: bool>(
    c: i32,
    qm: u8,
    iqm: u8,
    iscan: i16,
    qc: &mut MaybeUninit<i32>,
    dqc: &mut MaybeUninit<i32>,
    zbin: i32,
    nzbin: i32,
    rounding: i32,
    quant: i32,
    qshift_val: i32,
    dequant: i32,
    qshift: u32,
    ls: u32,
    eob: &mut i32,
) {
    let sign = c >> 31;
    let abs_c = (c ^ sign).wrapping_sub(sign);
    let wt = i32::from(qm);
    let active = if HIGHBD {
        let c_wt = c.wrapping_mul(wt);
        c_wt >= zbin || c_wt <= nzbin
    } else {
        abs_c.wrapping_mul(wt) >= zbin
    };
    if active {
        let tmp = if HIGHBD {
            i64::from(abs_c.wrapping_add(rounding)) * i64::from(wt)
        } else {
            i64::from(
                abs_c
                    .wrapping_add(rounding)
                    .clamp(i32::from(i16::MIN), i32::from(i16::MAX)),
            ) * i64::from(wt)
        };
        let tmp2 = ((tmp * i64::from(quant)) >> 16) + tmp;
        let abs_q = ((tmp2 * i64::from(qshift_val)) >> qshift) as i32;
        let deq = (dequant * i32::from(iqm) + AOM_QM_HALF) >> AOM_QM_BITS;
        let abs_dq = abs_q.wrapping_mul(deq) >> ls;
        qc.write((abs_q ^ sign).wrapping_sub(sign));
        dqc.write((abs_dq ^ sign).wrapping_sub(sign));
        if abs_q != 0 {
            *eob = (*eob).max(i32::from(iscan));
        }
    } else {
        qc.write(0);
        dqc.write(0);
    }
}

// ============================================================================
// Safe NEON (aarch64) value-based SIMD kernels (all 0..n in SIMD)
// ============================================================================

#[cfg(target_arch = "aarch64")]
mod neon_qmatrix {
    use super::*;
    use core::arch::aarch64::*;

    #[target_feature(enable = "neon")]
    #[inline]
    fn load_s32x4(s: &[i32]) -> int32x4_t {
        let v = vdupq_n_s32(s[0]);
        let v = vsetq_lane_s32::<1>(s[1], v);
        let v = vsetq_lane_s32::<2>(s[2], v);
        vsetq_lane_s32::<3>(s[3], v)
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn load_u8x8_as_s32x4_pair(s: &[u8]) -> (int32x4_t, int32x4_t) {
        let w = u64::from_ne_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]);
        let u8x8 = vreinterpret_u8_u64(vdup_n_u64(w));
        let u16x8 = vmovl_u8(u8x8);
        let lo = vreinterpretq_s32_u32(vmovl_u16(vget_low_u16(u16x8)));
        let hi = vreinterpretq_s32_u32(vmovl_high_u16(u16x8));
        (lo, hi)
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn load_s16x4_as_s32x4(s: &[i16]) -> int32x4_t {
        let b0 = s[0].to_ne_bytes();
        let b1 = s[1].to_ne_bytes();
        let b2 = s[2].to_ne_bytes();
        let b3 = s[3].to_ne_bytes();
        let w = u64::from_ne_bytes([b0[0], b0[1], b1[0], b1[1], b2[0], b2[1], b3[0], b3[1]]);
        vmovl_s16(vreinterpret_s16_u64(vdup_n_u64(w)))
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn store_s32x4(dst: &mut [MaybeUninit<i32>], v: int32x4_t) {
        dst[0].write(vgetq_lane_s32::<0>(v));
        dst[1].write(vgetq_lane_s32::<1>(v));
        dst[2].write(vgetq_lane_s32::<2>(v));
        dst[3].write(vgetq_lane_s32::<3>(v));
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn store_zero8(dst: &mut [MaybeUninit<i32>]) {
        let z = vdupq_n_s32(0);
        store_s32x4(&mut dst[..4], z);
        store_s32x4(&mut dst[4..8], z);
    }

    /// Quantizes four coefficients. A macro, because Rust offers no way to demand
    /// that a `target_feature` function is inlined, and a call in this loop costs
    /// about 1 % of an encode.
    macro_rules! fp_lane4 {
        (
            $clamp_i16:expr,
            $v_abs:expr,
            $v_sign:expr,
            $v_qm:expr,
            $v_iqm:expr,
            $v_act:expr,
            $is4:expr,
            $qc4:expr,
            $dqc4:expr,
            $v_round:expr,
            $v_quant:expr,
            $v_dequant:expr,
            $v_neg_qshift:expr,
            $v_neg_ls:expr,
            $v_eob:expr $(,)?
        ) => {{
            let (
                v_abs,
                v_sign,
                v_qm,
                v_iqm,
                v_act,
                is4,
                qc4,
                dqc4,
                v_round,
                v_quant,
                v_dequant,
                v_neg_qshift,
                v_neg_ls,
                v_eob,
            ) = (
                $v_abs,
                $v_sign,
                $v_qm,
                $v_iqm,
                $v_act,
                $is4,
                $qc4,
                $dqc4,
                $v_round,
                $v_quant,
                $v_dequant,
                $v_neg_qshift,
                $v_neg_ls,
                $v_eob,
            );
            let v_zero = vdupq_n_s32(0);
            let v_neg1 = vdupq_n_s32(-1);
            let v_qm_half = vdupq_n_s32(AOM_QM_HALF);

            let mut v_tmp = vaddq_s32(v_abs, v_round);
            if $clamp_i16 {
                v_tmp = vminq_s32(
                    vmaxq_s32(v_tmp, vdupq_n_s32(i32::from(i16::MIN))),
                    vdupq_n_s32(i32::from(i16::MAX)),
                );
            }
            let v_qwt = vmulq_s32(v_qm, v_quant);
            let p_lo = vmull_s32(vget_low_s32(v_tmp), vget_low_s32(v_qwt));
            let p_hi = vmull_high_s32(v_tmp, v_qwt);
            let q_lo = vmovn_s64(vshlq_s64(p_lo, v_neg_qshift));
            let q_hi = vmovn_s64(vshlq_s64(p_hi, v_neg_qshift));
            let v_abs_q = vandq_s32(vcombine_s32(q_lo, q_hi), vreinterpretq_s32_u32(v_act));

            let v_deq = vshrq_n_s32::<5>(vmlaq_s32(v_qm_half, v_dequant, v_iqm));
            let v_abs_dq = vshlq_s32(vmulq_s32(v_abs_q, v_deq), v_neg_ls);

            let v_qc = vsubq_s32(veorq_s32(v_abs_q, v_sign), v_sign);
            let v_dqc = vsubq_s32(veorq_s32(v_abs_dq, v_sign), v_sign);
            store_s32x4(qc4, v_qc);
            store_s32x4(dqc4, v_dqc);

            let v_nz = vmvnq_u32(vceqq_s32(v_abs_q, v_zero));
            let v_is = load_s16x4_as_s32x4(is4);
            let v_cand = vbslq_s32(v_nz, v_is, v_neg1);
            vmaxq_s32(v_eob, v_cand)
        }};
    }

    #[target_feature(enable = "neon")]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn quantize_fp_all<const CLAMP_I16: bool>(
        coeff: &[i32],
        qm: &[u8],
        iqm: &[u8],
        iscan: &[i16],
        qcoeff: &mut [MaybeUninit<i32>],
        dqcoeff: &mut [MaybeUninit<i32>],
        rounding: [i32; 2],
        quant: [i32; 2],
        dequant: [i32; 2],
        thresh_i32: [i32; 2],
        thresh: [i64; 2],
        qshift: u32,
        ls: u32,
    ) -> i32 {
        let n = coeff.len();
        let mut eob_scalar = -1i32;
        if n < 8 {
            scalar_fp_elem::<CLAMP_I16>(
                coeff[0],
                qm[0],
                iqm[0],
                iscan[0],
                &mut qcoeff[0],
                &mut dqcoeff[0],
                rounding[0],
                quant[0],
                dequant[0],
                thresh[0],
                qshift,
                ls,
                &mut eob_scalar,
            );
            for rc in 1..n {
                scalar_fp_elem::<CLAMP_I16>(
                    coeff[rc],
                    qm[rc],
                    iqm[rc],
                    iscan[rc],
                    &mut qcoeff[rc],
                    &mut dqcoeff[rc],
                    rounding[1],
                    quant[1],
                    dequant[1],
                    thresh[1],
                    qshift,
                    ls,
                    &mut eob_scalar,
                );
            }
            return eob_scalar;
        }

        let v_round_ac = vdupq_n_s32(rounding[1]);
        let v_quant_ac = vdupq_n_s32(quant[1]);
        let v_dequant_ac = vdupq_n_s32(dequant[1]);
        let v_thresh_ac = vdupq_n_s32(thresh_i32[1]);
        let v_neg_qshift = vdupq_n_s64(-(qshift as i64));
        let v_neg_ls = vdupq_n_s32(-(ls as i32));
        let mut v_eob_lo = vdupq_n_s32(-1);
        let mut v_eob_hi = vdupq_n_s32(-1);

        // Chunk 0..8: lane 0 uses DC parameters, lanes 1..7 use AC parameters.
        {
            let v_c0 = load_s32x4(&coeff[0..4]);
            let v_c1 = load_s32x4(&coeff[4..8]);
            let v_sign0 = vshrq_n_s32::<31>(v_c0);
            let v_sign1 = vshrq_n_s32::<31>(v_c1);
            let v_abs0 = vsubq_s32(veorq_s32(v_c0, v_sign0), v_sign0);
            let v_abs1 = vsubq_s32(veorq_s32(v_c1, v_sign1), v_sign1);

            let max_abs = vmaxvq_u32(vorrq_u32(
                vreinterpretq_u32_s32(v_abs0),
                vreinterpretq_u32_s32(v_abs1),
            ));
            if max_abs < FAST_I32_COEFF_LIMIT {
                let (v_qm0, v_qm1) = load_u8x8_as_s32x4_pair(&qm[0..8]);
                let v_thresh0 = vsetq_lane_s32::<0>(thresh_i32[0], v_thresh_ac);
                let v_act0 = vcgeq_s32(vmulq_s32(v_abs0, v_qm0), v_thresh0);
                let v_act1 = vcgeq_s32(vmulq_s32(v_abs1, v_qm1), v_thresh_ac);

                if vmaxvq_u32(vorrq_u32(v_act0, v_act1)) == 0 {
                    store_zero8(&mut qcoeff[0..8]);
                    store_zero8(&mut dqcoeff[0..8]);
                } else {
                    let (v_iqm0, v_iqm1) = load_u8x8_as_s32x4_pair(&iqm[0..8]);
                    let v_round0 = vsetq_lane_s32::<0>(rounding[0], v_round_ac);
                    let v_quant0 = vsetq_lane_s32::<0>(quant[0], v_quant_ac);
                    let v_dequant0 = vsetq_lane_s32::<0>(dequant[0], v_dequant_ac);
                    v_eob_lo = fp_lane4!(
                        CLAMP_I16,
                        v_abs0,
                        v_sign0,
                        v_qm0,
                        v_iqm0,
                        v_act0,
                        &iscan[0..4],
                        &mut qcoeff[0..4],
                        &mut dqcoeff[0..4],
                        v_round0,
                        v_quant0,
                        v_dequant0,
                        v_neg_qshift,
                        v_neg_ls,
                        v_eob_lo,
                    );
                    v_eob_hi = fp_lane4!(
                        CLAMP_I16,
                        v_abs1,
                        v_sign1,
                        v_qm1,
                        v_iqm1,
                        v_act1,
                        &iscan[4..8],
                        &mut qcoeff[4..8],
                        &mut dqcoeff[4..8],
                        v_round_ac,
                        v_quant_ac,
                        v_dequant_ac,
                        v_neg_qshift,
                        v_neg_ls,
                        v_eob_hi,
                    );
                }
            } else {
                scalar_fp_elem::<CLAMP_I16>(
                    coeff[0],
                    qm[0],
                    iqm[0],
                    iscan[0],
                    &mut qcoeff[0],
                    &mut dqcoeff[0],
                    rounding[0],
                    quant[0],
                    dequant[0],
                    thresh[0],
                    qshift,
                    ls,
                    &mut eob_scalar,
                );
                for rc in 1..8 {
                    scalar_fp_elem::<CLAMP_I16>(
                        coeff[rc],
                        qm[rc],
                        iqm[rc],
                        iscan[rc],
                        &mut qcoeff[rc],
                        &mut dqcoeff[rc],
                        rounding[1],
                        quant[1],
                        dequant[1],
                        thresh[1],
                        qshift,
                        ls,
                        &mut eob_scalar,
                    );
                }
            }
        }

        // Remaining AC chunks 8..body_end.
        let aligned_len = ((n - 8) / 8) * 8;
        let body_end = 8 + aligned_len;
        if aligned_len > 0 {
            let c_chunks = coeff[8..body_end].chunks_exact(8);
            let qm_chunks = qm[8..body_end].chunks_exact(8);
            let iqm_chunks = iqm[8..body_end].chunks_exact(8);
            let is_chunks = iscan[8..body_end].chunks_exact(8);
            let qc_chunks = qcoeff[8..body_end].chunks_exact_mut(8);
            let dqc_chunks = dqcoeff[8..body_end].chunks_exact_mut(8);

            for (((((c8, qm8), iqm8), is8), qc8), dqc8) in c_chunks
                .zip(qm_chunks)
                .zip(iqm_chunks)
                .zip(is_chunks)
                .zip(qc_chunks)
                .zip(dqc_chunks)
            {
                let v_c0 = load_s32x4(&c8[..4]);
                let v_c1 = load_s32x4(&c8[4..8]);
                let v_sign0 = vshrq_n_s32::<31>(v_c0);
                let v_sign1 = vshrq_n_s32::<31>(v_c1);
                let v_abs0 = vsubq_s32(veorq_s32(v_c0, v_sign0), v_sign0);
                let v_abs1 = vsubq_s32(veorq_s32(v_c1, v_sign1), v_sign1);

                let max_abs = vmaxvq_u32(vorrq_u32(
                    vreinterpretq_u32_s32(v_abs0),
                    vreinterpretq_u32_s32(v_abs1),
                ));
                if max_abs < FAST_I32_COEFF_LIMIT {
                    let (v_qm0, v_qm1) = load_u8x8_as_s32x4_pair(qm8);
                    let v_act0 = vcgeq_s32(vmulq_s32(v_abs0, v_qm0), v_thresh_ac);
                    let v_act1 = vcgeq_s32(vmulq_s32(v_abs1, v_qm1), v_thresh_ac);

                    if vmaxvq_u32(vorrq_u32(v_act0, v_act1)) == 0 {
                        store_zero8(qc8);
                        store_zero8(dqc8);
                        continue;
                    }

                    let (v_iqm0, v_iqm1) = load_u8x8_as_s32x4_pair(iqm8);
                    v_eob_lo = fp_lane4!(
                        CLAMP_I16,
                        v_abs0,
                        v_sign0,
                        v_qm0,
                        v_iqm0,
                        v_act0,
                        &is8[..4],
                        &mut qc8[..4],
                        &mut dqc8[..4],
                        v_round_ac,
                        v_quant_ac,
                        v_dequant_ac,
                        v_neg_qshift,
                        v_neg_ls,
                        v_eob_lo,
                    );
                    v_eob_hi = fp_lane4!(
                        CLAMP_I16,
                        v_abs1,
                        v_sign1,
                        v_qm1,
                        v_iqm1,
                        v_act1,
                        &is8[4..8],
                        &mut qc8[4..8],
                        &mut dqc8[4..8],
                        v_round_ac,
                        v_quant_ac,
                        v_dequant_ac,
                        v_neg_qshift,
                        v_neg_ls,
                        v_eob_hi,
                    );
                } else {
                    for k in 0..8 {
                        scalar_fp_elem::<CLAMP_I16>(
                            c8[k],
                            qm8[k],
                            iqm8[k],
                            is8[k],
                            &mut qc8[k],
                            &mut dqc8[k],
                            rounding[1],
                            quant[1],
                            dequant[1],
                            thresh[1],
                            qshift,
                            ls,
                            &mut eob_scalar,
                        );
                    }
                }
            }
        }

        for rc in body_end..n {
            scalar_fp_elem::<CLAMP_I16>(
                coeff[rc],
                qm[rc],
                iqm[rc],
                iscan[rc],
                &mut qcoeff[rc],
                &mut dqcoeff[rc],
                rounding[1],
                quant[1],
                dequant[1],
                thresh[1],
                qshift,
                ls,
                &mut eob_scalar,
            );
        }

        vmaxvq_s32(vmaxq_s32(v_eob_lo, v_eob_hi)).max(eob_scalar)
    }

    #[target_feature(enable = "neon")]
    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn b_lane4<const CLAMP_I16: bool>(
        v_abs: int32x4_t,
        v_sign: int32x4_t,
        v_qm: int32x4_t,
        v_iqm: int32x4_t,
        v_act: uint32x4_t,
        is4: &[i16],
        qc4: &mut [MaybeUninit<i32>],
        dqc4: &mut [MaybeUninit<i32>],
        v_round: int32x4_t,
        v_quant: int32x4_t,
        v_qshift_val: int32x4_t,
        v_dequant: int32x4_t,
        v_neg_qshift: int64x2_t,
        v_neg_ls: int32x4_t,
        v_eob: int32x4_t,
    ) -> int32x4_t {
        let v_zero = vdupq_n_s32(0);
        let v_neg1 = vdupq_n_s32(-1);
        let v_qm_half = vdupq_n_s32(AOM_QM_HALF);

        let mut v_tmp = vaddq_s32(v_abs, v_round);
        if CLAMP_I16 {
            v_tmp = vminq_s32(
                vmaxq_s32(v_tmp, vdupq_n_s32(i32::from(i16::MIN))),
                vdupq_n_s32(i32::from(i16::MAX)),
            );
        }
        let v_tmpw = vmulq_s32(v_tmp, v_qm);
        let m_lo = vshrq_n_s64::<16>(vmull_s32(vget_low_s32(v_tmpw), vget_low_s32(v_quant)));
        let m_hi = vshrq_n_s64::<16>(vmull_high_s32(v_tmpw, v_quant));
        let v_tmp2 = vaddq_s32(vcombine_s32(vmovn_s64(m_lo), vmovn_s64(m_hi)), v_tmpw);

        let q_lo = vmovn_s64(vshlq_s64(
            vmull_s32(vget_low_s32(v_tmp2), vget_low_s32(v_qshift_val)),
            v_neg_qshift,
        ));
        let q_hi = vmovn_s64(vshlq_s64(
            vmull_high_s32(v_tmp2, v_qshift_val),
            v_neg_qshift,
        ));
        let v_abs_q = vandq_s32(vcombine_s32(q_lo, q_hi), vreinterpretq_s32_u32(v_act));

        let v_deq = vshrq_n_s32::<5>(vmlaq_s32(v_qm_half, v_dequant, v_iqm));
        let v_abs_dq = vshlq_s32(vmulq_s32(v_abs_q, v_deq), v_neg_ls);

        let v_qc = vsubq_s32(veorq_s32(v_abs_q, v_sign), v_sign);
        let v_dqc = vsubq_s32(veorq_s32(v_abs_dq, v_sign), v_sign);
        store_s32x4(qc4, v_qc);
        store_s32x4(dqc4, v_dqc);

        let v_nz = vmvnq_u32(vceqq_s32(v_abs_q, v_zero));
        let v_is = load_s16x4_as_s32x4(is4);
        let v_cand = vbslq_s32(v_nz, v_is, v_neg1);
        vmaxq_s32(v_eob, v_cand)
    }

    #[target_feature(enable = "neon")]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn quantize_b_all<const HIGHBD: bool>(
        coeff: &[i32],
        qm: &[u8],
        iqm: &[u8],
        iscan: &[i16],
        qcoeff: &mut [MaybeUninit<i32>],
        dqcoeff: &mut [MaybeUninit<i32>],
        zbin: [i32; 2],
        rounding: [i32; 2],
        quant: [i32; 2],
        qshift_val: [i32; 2],
        dequant: [i32; 2],
        qshift: u32,
        ls: u32,
    ) -> i32 {
        let n = coeff.len();
        let nzbin = [-zbin[0], -zbin[1]];
        let mut eob_scalar = -1i32;
        if n < 8 {
            scalar_b_elem::<HIGHBD>(
                coeff[0],
                qm[0],
                iqm[0],
                iscan[0],
                &mut qcoeff[0],
                &mut dqcoeff[0],
                zbin[0],
                nzbin[0],
                rounding[0],
                quant[0],
                qshift_val[0],
                dequant[0],
                qshift,
                ls,
                &mut eob_scalar,
            );
            for rc in 1..n {
                scalar_b_elem::<HIGHBD>(
                    coeff[rc],
                    qm[rc],
                    iqm[rc],
                    iscan[rc],
                    &mut qcoeff[rc],
                    &mut dqcoeff[rc],
                    zbin[1],
                    nzbin[1],
                    rounding[1],
                    quant[1],
                    qshift_val[1],
                    dequant[1],
                    qshift,
                    ls,
                    &mut eob_scalar,
                );
            }
            return eob_scalar;
        }

        let v_zbin_ac = vdupq_n_s32(zbin[1]);
        let v_nzbin_ac = vdupq_n_s32(nzbin[1]);
        let v_round_ac = vdupq_n_s32(rounding[1]);
        let v_quant_ac = vdupq_n_s32(quant[1]);
        let v_qshift_ac = vdupq_n_s32(qshift_val[1]);
        let v_dequant_ac = vdupq_n_s32(dequant[1]);
        let v_neg_qshift = vdupq_n_s64(-(qshift as i64));
        let v_neg_ls = vdupq_n_s32(-(ls as i32));
        let mut v_eob_lo = vdupq_n_s32(-1);
        let mut v_eob_hi = vdupq_n_s32(-1);

        // Chunk 0..8: lane 0 uses DC params, lanes 1..7 use AC params.
        {
            let v_c0 = load_s32x4(&coeff[0..4]);
            let v_c1 = load_s32x4(&coeff[4..8]);
            let (v_qm0, v_qm1) = load_u8x8_as_s32x4_pair(&qm[0..8]);
            let v_sign0 = vshrq_n_s32::<31>(v_c0);
            let v_sign1 = vshrq_n_s32::<31>(v_c1);
            let v_abs0 = vsubq_s32(veorq_s32(v_c0, v_sign0), v_sign0);
            let v_abs1 = vsubq_s32(veorq_s32(v_c1, v_sign1), v_sign1);

            let v_zbin0 = vsetq_lane_s32::<0>(zbin[0], v_zbin_ac);
            let (v_act0, v_act1) = if HIGHBD {
                let v_nzbin0 = vsetq_lane_s32::<0>(nzbin[0], v_nzbin_ac);
                let cwt0 = vmulq_s32(v_c0, v_qm0);
                let cwt1 = vmulq_s32(v_c1, v_qm1);
                (
                    vorrq_u32(vcgeq_s32(cwt0, v_zbin0), vcleq_s32(cwt0, v_nzbin0)),
                    vorrq_u32(vcgeq_s32(cwt1, v_zbin_ac), vcleq_s32(cwt1, v_nzbin_ac)),
                )
            } else {
                (
                    vcgeq_s32(vmulq_s32(v_abs0, v_qm0), v_zbin0),
                    vcgeq_s32(vmulq_s32(v_abs1, v_qm1), v_zbin_ac),
                )
            };

            if vmaxvq_u32(vorrq_u32(v_act0, v_act1)) == 0 {
                store_zero8(&mut qcoeff[0..8]);
                store_zero8(&mut dqcoeff[0..8]);
            } else {
                let can_fast_i32 = !HIGHBD
                    || vmaxvq_u32(vorrq_u32(
                        vreinterpretq_u32_s32(v_abs0),
                        vreinterpretq_u32_s32(v_abs1),
                    )) < FAST_I32_COEFF_LIMIT;
                if can_fast_i32 {
                    let (v_iqm0, v_iqm1) = load_u8x8_as_s32x4_pair(&iqm[0..8]);
                    let v_round0 = vsetq_lane_s32::<0>(rounding[0], v_round_ac);
                    let v_quant0 = vsetq_lane_s32::<0>(quant[0], v_quant_ac);
                    let v_qshift0 = vsetq_lane_s32::<0>(qshift_val[0], v_qshift_ac);
                    let v_dequant0 = vsetq_lane_s32::<0>(dequant[0], v_dequant_ac);
                    if HIGHBD {
                        v_eob_lo = b_lane4::<false>(
                            v_abs0,
                            v_sign0,
                            v_qm0,
                            v_iqm0,
                            v_act0,
                            &iscan[0..4],
                            &mut qcoeff[0..4],
                            &mut dqcoeff[0..4],
                            v_round0,
                            v_quant0,
                            v_qshift0,
                            v_dequant0,
                            v_neg_qshift,
                            v_neg_ls,
                            v_eob_lo,
                        );
                        v_eob_hi = b_lane4::<false>(
                            v_abs1,
                            v_sign1,
                            v_qm1,
                            v_iqm1,
                            v_act1,
                            &iscan[4..8],
                            &mut qcoeff[4..8],
                            &mut dqcoeff[4..8],
                            v_round_ac,
                            v_quant_ac,
                            v_qshift_ac,
                            v_dequant_ac,
                            v_neg_qshift,
                            v_neg_ls,
                            v_eob_hi,
                        );
                    } else {
                        v_eob_lo = b_lane4::<true>(
                            v_abs0,
                            v_sign0,
                            v_qm0,
                            v_iqm0,
                            v_act0,
                            &iscan[0..4],
                            &mut qcoeff[0..4],
                            &mut dqcoeff[0..4],
                            v_round0,
                            v_quant0,
                            v_qshift0,
                            v_dequant0,
                            v_neg_qshift,
                            v_neg_ls,
                            v_eob_lo,
                        );
                        v_eob_hi = b_lane4::<true>(
                            v_abs1,
                            v_sign1,
                            v_qm1,
                            v_iqm1,
                            v_act1,
                            &iscan[4..8],
                            &mut qcoeff[4..8],
                            &mut dqcoeff[4..8],
                            v_round_ac,
                            v_quant_ac,
                            v_qshift_ac,
                            v_dequant_ac,
                            v_neg_qshift,
                            v_neg_ls,
                            v_eob_hi,
                        );
                    }
                } else {
                    scalar_b_elem::<HIGHBD>(
                        coeff[0],
                        qm[0],
                        iqm[0],
                        iscan[0],
                        &mut qcoeff[0],
                        &mut dqcoeff[0],
                        zbin[0],
                        nzbin[0],
                        rounding[0],
                        quant[0],
                        qshift_val[0],
                        dequant[0],
                        qshift,
                        ls,
                        &mut eob_scalar,
                    );
                    for rc in 1..8 {
                        scalar_b_elem::<HIGHBD>(
                            coeff[rc],
                            qm[rc],
                            iqm[rc],
                            iscan[rc],
                            &mut qcoeff[rc],
                            &mut dqcoeff[rc],
                            zbin[1],
                            nzbin[1],
                            rounding[1],
                            quant[1],
                            qshift_val[1],
                            dequant[1],
                            qshift,
                            ls,
                            &mut eob_scalar,
                        );
                    }
                }
            }
        }

        // Remaining AC chunks 8..body_end.
        let aligned_len = ((n - 8) / 8) * 8;
        let body_end = 8 + aligned_len;
        if aligned_len > 0 {
            let c_chunks = coeff[8..body_end].chunks_exact(8);
            let qm_chunks = qm[8..body_end].chunks_exact(8);
            let iqm_chunks = iqm[8..body_end].chunks_exact(8);
            let is_chunks = iscan[8..body_end].chunks_exact(8);
            let qc_chunks = qcoeff[8..body_end].chunks_exact_mut(8);
            let dqc_chunks = dqcoeff[8..body_end].chunks_exact_mut(8);

            for (((((c8, qm8), iqm8), is8), qc8), dqc8) in c_chunks
                .zip(qm_chunks)
                .zip(iqm_chunks)
                .zip(is_chunks)
                .zip(qc_chunks)
                .zip(dqc_chunks)
            {
                let v_c0 = load_s32x4(&c8[..4]);
                let v_c1 = load_s32x4(&c8[4..8]);
                let (v_qm0, v_qm1) = load_u8x8_as_s32x4_pair(qm8);
                let v_sign0 = vshrq_n_s32::<31>(v_c0);
                let v_sign1 = vshrq_n_s32::<31>(v_c1);
                let v_abs0 = vsubq_s32(veorq_s32(v_c0, v_sign0), v_sign0);
                let v_abs1 = vsubq_s32(veorq_s32(v_c1, v_sign1), v_sign1);

                let (v_act0, v_act1) = if HIGHBD {
                    let cwt0 = vmulq_s32(v_c0, v_qm0);
                    let cwt1 = vmulq_s32(v_c1, v_qm1);
                    (
                        vorrq_u32(vcgeq_s32(cwt0, v_zbin_ac), vcleq_s32(cwt0, v_nzbin_ac)),
                        vorrq_u32(vcgeq_s32(cwt1, v_zbin_ac), vcleq_s32(cwt1, v_nzbin_ac)),
                    )
                } else {
                    (
                        vcgeq_s32(vmulq_s32(v_abs0, v_qm0), v_zbin_ac),
                        vcgeq_s32(vmulq_s32(v_abs1, v_qm1), v_zbin_ac),
                    )
                };

                if vmaxvq_u32(vorrq_u32(v_act0, v_act1)) == 0 {
                    store_zero8(qc8);
                    store_zero8(dqc8);
                    continue;
                }

                let can_fast_i32 = !HIGHBD
                    || vmaxvq_u32(vorrq_u32(
                        vreinterpretq_u32_s32(v_abs0),
                        vreinterpretq_u32_s32(v_abs1),
                    )) < FAST_I32_COEFF_LIMIT;

                if can_fast_i32 {
                    let (v_iqm0, v_iqm1) = load_u8x8_as_s32x4_pair(iqm8);
                    if HIGHBD {
                        v_eob_lo = b_lane4::<false>(
                            v_abs0,
                            v_sign0,
                            v_qm0,
                            v_iqm0,
                            v_act0,
                            &is8[..4],
                            &mut qc8[..4],
                            &mut dqc8[..4],
                            v_round_ac,
                            v_quant_ac,
                            v_qshift_ac,
                            v_dequant_ac,
                            v_neg_qshift,
                            v_neg_ls,
                            v_eob_lo,
                        );
                        v_eob_hi = b_lane4::<false>(
                            v_abs1,
                            v_sign1,
                            v_qm1,
                            v_iqm1,
                            v_act1,
                            &is8[4..8],
                            &mut qc8[4..8],
                            &mut dqc8[4..8],
                            v_round_ac,
                            v_quant_ac,
                            v_qshift_ac,
                            v_dequant_ac,
                            v_neg_qshift,
                            v_neg_ls,
                            v_eob_hi,
                        );
                    } else {
                        v_eob_lo = b_lane4::<true>(
                            v_abs0,
                            v_sign0,
                            v_qm0,
                            v_iqm0,
                            v_act0,
                            &is8[..4],
                            &mut qc8[..4],
                            &mut dqc8[..4],
                            v_round_ac,
                            v_quant_ac,
                            v_qshift_ac,
                            v_dequant_ac,
                            v_neg_qshift,
                            v_neg_ls,
                            v_eob_lo,
                        );
                        v_eob_hi = b_lane4::<true>(
                            v_abs1,
                            v_sign1,
                            v_qm1,
                            v_iqm1,
                            v_act1,
                            &is8[4..8],
                            &mut qc8[4..8],
                            &mut dqc8[4..8],
                            v_round_ac,
                            v_quant_ac,
                            v_qshift_ac,
                            v_dequant_ac,
                            v_neg_qshift,
                            v_neg_ls,
                            v_eob_hi,
                        );
                    }
                } else {
                    for k in 0..8 {
                        scalar_b_elem::<HIGHBD>(
                            c8[k],
                            qm8[k],
                            iqm8[k],
                            is8[k],
                            &mut qc8[k],
                            &mut dqc8[k],
                            zbin[1],
                            nzbin[1],
                            rounding[1],
                            quant[1],
                            qshift_val[1],
                            dequant[1],
                            qshift,
                            ls,
                            &mut eob_scalar,
                        );
                    }
                }
            }
        }

        for rc in body_end..n {
            scalar_b_elem::<HIGHBD>(
                coeff[rc],
                qm[rc],
                iqm[rc],
                iscan[rc],
                &mut qcoeff[rc],
                &mut dqcoeff[rc],
                zbin[1],
                nzbin[1],
                rounding[1],
                quant[1],
                qshift_val[1],
                dequant[1],
                qshift,
                ls,
                &mut eob_scalar,
            );
        }

        vmaxvq_s32(vmaxq_s32(v_eob_lo, v_eob_hi)).max(eob_scalar)
    }
}

// ============================================================================
// Safe AVX2 (x86_64) value-based SIMD kernels (all 0..n in SIMD)
// ============================================================================

#[cfg(target_arch = "x86_64")]
mod avx2_qmatrix {
    use super::*;
    use core::arch::x86_64::*;

    #[target_feature(enable = "avx2")]
    #[inline]
    fn load_s32x8(s: &[i32]) -> __m256i {
        _mm256_setr_epi32(s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7])
    }

    #[target_feature(enable = "avx2")]
    #[inline]
    fn load_u8x8_as_s32x8(s: &[u8]) -> __m256i {
        let w = i64::from_ne_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]);
        _mm256_cvtepu8_epi32(_mm_cvtsi64_si128(w))
    }

    #[target_feature(enable = "avx2")]
    #[inline]
    fn load_s16x8_as_s32x8(s: &[i16]) -> __m256i {
        _mm256_cvtepi16_epi32(_mm_setr_epi16(
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
        ))
    }

    #[target_feature(enable = "avx2")]
    #[inline]
    fn store_s32x8(dst: &mut [MaybeUninit<i32>], v: __m256i) {
        let lo = _mm256_castsi256_si128(v);
        let hi = _mm256_extracti128_si256::<1>(v);
        dst[0].write(_mm_extract_epi32::<0>(lo));
        dst[1].write(_mm_extract_epi32::<1>(lo));
        dst[2].write(_mm_extract_epi32::<2>(lo));
        dst[3].write(_mm_extract_epi32::<3>(lo));
        dst[4].write(_mm_extract_epi32::<0>(hi));
        dst[5].write(_mm_extract_epi32::<1>(hi));
        dst[6].write(_mm_extract_epi32::<2>(hi));
        dst[7].write(_mm_extract_epi32::<3>(hi));
    }

    #[target_feature(enable = "avx2")]
    #[inline]
    fn horizontal_max_epi32(v: __m256i) -> i32 {
        let lo = _mm256_castsi256_si128(v);
        let hi = _mm256_extracti128_si256::<1>(v);
        let m4 = _mm_max_epi32(lo, hi);
        let m2 = _mm_max_epi32(m4, _mm_shuffle_epi32::<0b01_00_11_10>(m4));
        let m1 = _mm_max_epi32(m2, _mm_shuffle_epi32::<0b00_00_00_01>(m2));
        _mm_cvtsi128_si32(m1)
    }

    /// Compute `((i64(a) * i64(b)) >> shift) as i32` across all 8 lanes when
    /// `a >= 0` and `b >= 0` (so logical right shift on `u64` matches arithmetic
    /// right shift on `i64` bit-identically).
    #[target_feature(enable = "avx2")]
    #[inline]
    fn mul_rshift_nonneg_epi32(a: __m256i, b: __m256i, shift_cnt: __m128i) -> __m256i {
        let even = _mm256_srl_epi64(_mm256_mul_epi32(a, b), shift_cnt);
        let a_odd = _mm256_srli_epi64::<32>(a);
        let b_odd = _mm256_srli_epi64::<32>(b);
        let odd = _mm256_srl_epi64(_mm256_mul_epi32(a_odd, b_odd), shift_cnt);
        _mm256_blend_epi32::<0xAA>(even, _mm256_slli_epi64::<32>(odd))
    }

    #[target_feature(enable = "avx2")]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn quantize_fp_all<const CLAMP_I16: bool>(
        coeff: &[i32],
        qm: &[u8],
        iqm: &[u8],
        iscan: &[i16],
        qcoeff: &mut [MaybeUninit<i32>],
        dqcoeff: &mut [MaybeUninit<i32>],
        rounding: [i32; 2],
        quant: [i32; 2],
        dequant: [i32; 2],
        thresh_i32: [i32; 2],
        thresh: [i64; 2],
        qshift: u32,
        ls: u32,
    ) -> i32 {
        let n = coeff.len();
        let mut eob_scalar = -1i32;
        if n < 8 {
            scalar_fp_elem::<CLAMP_I16>(
                coeff[0],
                qm[0],
                iqm[0],
                iscan[0],
                &mut qcoeff[0],
                &mut dqcoeff[0],
                rounding[0],
                quant[0],
                dequant[0],
                thresh[0],
                qshift,
                ls,
                &mut eob_scalar,
            );
            for rc in 1..n {
                scalar_fp_elem::<CLAMP_I16>(
                    coeff[rc],
                    qm[rc],
                    iqm[rc],
                    iscan[rc],
                    &mut qcoeff[rc],
                    &mut dqcoeff[rc],
                    rounding[1],
                    quant[1],
                    dequant[1],
                    thresh[1],
                    qshift,
                    ls,
                    &mut eob_scalar,
                );
            }
            return eob_scalar;
        }

        let nonneg_dc_ac = rounding[0] >= 0
            && rounding[1] >= 0
            && quant[0] >= 0
            && quant[1] >= 0
            && thresh_i32[0] > i32::MIN
            && thresh_i32[1] > i32::MIN;
        let v_round_ac = _mm256_set1_epi32(rounding[1]);
        let v_quant_ac = _mm256_set1_epi32(quant[1]);
        let v_dequant_ac = _mm256_set1_epi32(dequant[1]);
        let v_thresh_ac_m1 = _mm256_set1_epi32(thresh_i32[1].wrapping_sub(1));
        let v_qm_half = _mm256_set1_epi32(AOM_QM_HALF);
        let v_limit_m1 = _mm256_set1_epi32((FAST_I32_COEFF_LIMIT - 1) as i32);
        let v_zero = _mm256_setzero_si256();
        let v_neg1 = _mm256_set1_epi32(-1);
        let v_i16_min = _mm256_set1_epi32(i32::from(i16::MIN));
        let v_i16_max = _mm256_set1_epi32(i32::from(i16::MAX));
        let qshift_cnt = _mm_cvtsi32_si128(qshift as i32);
        let ls_cnt = _mm_cvtsi32_si128(ls as i32);
        let mut v_eob = v_neg1;

        // Chunk 0..8: lane 0 uses DC parameters, lanes 1..7 use AC parameters.
        {
            let v_c = load_s32x8(&coeff[0..8]);
            let v_sign = _mm256_srai_epi32::<31>(v_c);
            let v_abs = _mm256_sub_epi32(_mm256_xor_si256(v_c, v_sign), v_sign);
            let out_of_range = _mm256_or_si256(
                _mm256_cmpgt_epi32(v_abs, v_limit_m1),
                _mm256_cmpgt_epi32(v_zero, v_abs),
            );
            if nonneg_dc_ac && _mm256_testz_si256(out_of_range, out_of_range) != 0 {
                let v_qm = load_u8x8_as_s32x8(&qm[0..8]);
                let v_thresh0_m1 = _mm256_setr_epi32(
                    thresh_i32[0].wrapping_sub(1),
                    thresh_i32[1].wrapping_sub(1),
                    thresh_i32[1].wrapping_sub(1),
                    thresh_i32[1].wrapping_sub(1),
                    thresh_i32[1].wrapping_sub(1),
                    thresh_i32[1].wrapping_sub(1),
                    thresh_i32[1].wrapping_sub(1),
                    thresh_i32[1].wrapping_sub(1),
                );
                let v_act = _mm256_cmpgt_epi32(_mm256_mullo_epi32(v_abs, v_qm), v_thresh0_m1);
                if _mm256_testz_si256(v_act, v_act) != 0 {
                    store_s32x8(&mut qcoeff[0..8], v_zero);
                    store_s32x8(&mut dqcoeff[0..8], v_zero);
                } else {
                    let v_round0 = _mm256_setr_epi32(
                        rounding[0],
                        rounding[1],
                        rounding[1],
                        rounding[1],
                        rounding[1],
                        rounding[1],
                        rounding[1],
                        rounding[1],
                    );
                    let v_quant0 = _mm256_setr_epi32(
                        quant[0], quant[1], quant[1], quant[1], quant[1], quant[1], quant[1],
                        quant[1],
                    );
                    let v_dequant0 = _mm256_setr_epi32(
                        dequant[0], dequant[1], dequant[1], dequant[1], dequant[1], dequant[1],
                        dequant[1], dequant[1],
                    );
                    let mut v_tmp = _mm256_add_epi32(v_abs, v_round0);
                    if CLAMP_I16 {
                        v_tmp = _mm256_min_epi32(_mm256_max_epi32(v_tmp, v_i16_min), v_i16_max);
                    }
                    let v_qwt = _mm256_mullo_epi32(v_qm, v_quant0);
                    let v_raw_q = mul_rshift_nonneg_epi32(v_tmp, v_qwt, qshift_cnt);
                    let v_abs_q = _mm256_and_si256(v_raw_q, v_act);

                    let v_iqm = load_u8x8_as_s32x8(&iqm[0..8]);
                    let v_deq = _mm256_srai_epi32::<5>(_mm256_add_epi32(
                        _mm256_mullo_epi32(v_dequant0, v_iqm),
                        v_qm_half,
                    ));
                    let v_abs_dq = _mm256_sra_epi32(_mm256_mullo_epi32(v_abs_q, v_deq), ls_cnt);

                    let v_qc = _mm256_sub_epi32(_mm256_xor_si256(v_abs_q, v_sign), v_sign);
                    let v_dqc = _mm256_sub_epi32(_mm256_xor_si256(v_abs_dq, v_sign), v_sign);
                    store_s32x8(&mut qcoeff[0..8], v_qc);
                    store_s32x8(&mut dqcoeff[0..8], v_dqc);

                    let v_is = load_s16x8_as_s32x8(&iscan[0..8]);
                    let v_zero_mask = _mm256_cmpeq_epi32(v_abs_q, v_zero);
                    let v_cand = _mm256_blendv_epi8(v_is, v_neg1, v_zero_mask);
                    v_eob = _mm256_max_epi32(v_eob, v_cand);
                }
            } else {
                scalar_fp_elem::<CLAMP_I16>(
                    coeff[0],
                    qm[0],
                    iqm[0],
                    iscan[0],
                    &mut qcoeff[0],
                    &mut dqcoeff[0],
                    rounding[0],
                    quant[0],
                    dequant[0],
                    thresh[0],
                    qshift,
                    ls,
                    &mut eob_scalar,
                );
                for rc in 1..8 {
                    scalar_fp_elem::<CLAMP_I16>(
                        coeff[rc],
                        qm[rc],
                        iqm[rc],
                        iscan[rc],
                        &mut qcoeff[rc],
                        &mut dqcoeff[rc],
                        rounding[1],
                        quant[1],
                        dequant[1],
                        thresh[1],
                        qshift,
                        ls,
                        &mut eob_scalar,
                    );
                }
            }
        }

        let aligned_len = ((n - 8) / 8) * 8;
        let body_end = 8 + aligned_len;
        if aligned_len > 0 {
            let c_chunks = coeff[8..body_end].chunks_exact(8);
            let qm_chunks = qm[8..body_end].chunks_exact(8);
            let iqm_chunks = iqm[8..body_end].chunks_exact(8);
            let is_chunks = iscan[8..body_end].chunks_exact(8);
            let qc_chunks = qcoeff[8..body_end].chunks_exact_mut(8);
            let dqc_chunks = dqcoeff[8..body_end].chunks_exact_mut(8);

            for (((((c8, qm8), iqm8), is8), qc8), dqc8) in c_chunks
                .zip(qm_chunks)
                .zip(iqm_chunks)
                .zip(is_chunks)
                .zip(qc_chunks)
                .zip(dqc_chunks)
            {
                let v_c = load_s32x8(c8);
                let v_sign = _mm256_srai_epi32::<31>(v_c);
                let v_abs = _mm256_sub_epi32(_mm256_xor_si256(v_c, v_sign), v_sign);

                let out_of_range = _mm256_or_si256(
                    _mm256_cmpgt_epi32(v_abs, v_limit_m1),
                    _mm256_cmpgt_epi32(v_zero, v_abs),
                );
                if nonneg_dc_ac && _mm256_testz_si256(out_of_range, out_of_range) != 0 {
                    let v_qm = load_u8x8_as_s32x8(qm8);
                    let v_act = _mm256_cmpgt_epi32(_mm256_mullo_epi32(v_abs, v_qm), v_thresh_ac_m1);
                    if _mm256_testz_si256(v_act, v_act) != 0 {
                        store_s32x8(qc8, v_zero);
                        store_s32x8(dqc8, v_zero);
                        continue;
                    }

                    let mut v_tmp = _mm256_add_epi32(v_abs, v_round_ac);
                    if CLAMP_I16 {
                        v_tmp = _mm256_min_epi32(_mm256_max_epi32(v_tmp, v_i16_min), v_i16_max);
                    }
                    let v_qwt = _mm256_mullo_epi32(v_qm, v_quant_ac);
                    let v_raw_q = mul_rshift_nonneg_epi32(v_tmp, v_qwt, qshift_cnt);
                    let v_abs_q = _mm256_and_si256(v_raw_q, v_act);

                    let v_iqm = load_u8x8_as_s32x8(iqm8);
                    let v_deq = _mm256_srai_epi32::<5>(_mm256_add_epi32(
                        _mm256_mullo_epi32(v_dequant_ac, v_iqm),
                        v_qm_half,
                    ));
                    let v_abs_dq = _mm256_sra_epi32(_mm256_mullo_epi32(v_abs_q, v_deq), ls_cnt);

                    let v_qc = _mm256_sub_epi32(_mm256_xor_si256(v_abs_q, v_sign), v_sign);
                    let v_dqc = _mm256_sub_epi32(_mm256_xor_si256(v_abs_dq, v_sign), v_sign);
                    store_s32x8(qc8, v_qc);
                    store_s32x8(dqc8, v_dqc);

                    let v_is = load_s16x8_as_s32x8(is8);
                    let v_zero_mask = _mm256_cmpeq_epi32(v_abs_q, v_zero);
                    let v_cand = _mm256_blendv_epi8(v_is, v_neg1, v_zero_mask);
                    v_eob = _mm256_max_epi32(v_eob, v_cand);
                } else {
                    for k in 0..8 {
                        scalar_fp_elem::<CLAMP_I16>(
                            c8[k],
                            qm8[k],
                            iqm8[k],
                            is8[k],
                            &mut qc8[k],
                            &mut dqc8[k],
                            rounding[1],
                            quant[1],
                            dequant[1],
                            thresh[1],
                            qshift,
                            ls,
                            &mut eob_scalar,
                        );
                    }
                }
            }
        }

        for rc in body_end..n {
            scalar_fp_elem::<CLAMP_I16>(
                coeff[rc],
                qm[rc],
                iqm[rc],
                iscan[rc],
                &mut qcoeff[rc],
                &mut dqcoeff[rc],
                rounding[1],
                quant[1],
                dequant[1],
                thresh[1],
                qshift,
                ls,
                &mut eob_scalar,
            );
        }

        horizontal_max_epi32(v_eob).max(eob_scalar)
    }

    #[target_feature(enable = "avx2")]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn quantize_b_all<const HIGHBD: bool>(
        coeff: &[i32],
        qm: &[u8],
        iqm: &[u8],
        iscan: &[i16],
        qcoeff: &mut [MaybeUninit<i32>],
        dqcoeff: &mut [MaybeUninit<i32>],
        zbin: [i32; 2],
        rounding: [i32; 2],
        quant: [i32; 2],
        qshift_val: [i32; 2],
        dequant: [i32; 2],
        qshift: u32,
        ls: u32,
    ) -> i32 {
        let n = coeff.len();
        let nzbin = [-zbin[0], -zbin[1]];
        let mut eob_scalar = -1i32;
        if n < 8 {
            scalar_b_elem::<HIGHBD>(
                coeff[0],
                qm[0],
                iqm[0],
                iscan[0],
                &mut qcoeff[0],
                &mut dqcoeff[0],
                zbin[0],
                nzbin[0],
                rounding[0],
                quant[0],
                qshift_val[0],
                dequant[0],
                qshift,
                ls,
                &mut eob_scalar,
            );
            for rc in 1..n {
                scalar_b_elem::<HIGHBD>(
                    coeff[rc],
                    qm[rc],
                    iqm[rc],
                    iscan[rc],
                    &mut qcoeff[rc],
                    &mut dqcoeff[rc],
                    zbin[1],
                    nzbin[1],
                    rounding[1],
                    quant[1],
                    qshift_val[1],
                    dequant[1],
                    qshift,
                    ls,
                    &mut eob_scalar,
                );
            }
            return eob_scalar;
        }

        let nonneg_params = rounding[0] >= 0
            && rounding[1] >= 0
            && quant[0] >= 0
            && quant[1] >= 0
            && qshift_val[0] >= 0
            && qshift_val[1] >= 0
            && zbin[0] > i32::MIN
            && zbin[0] < i32::MAX
            && zbin[1] > i32::MIN
            && zbin[1] < i32::MAX;
        let v_zbin_ac_m1 = _mm256_set1_epi32(zbin[1].wrapping_sub(1));
        let v_nzbin_ac_p1 = _mm256_set1_epi32(nzbin[1].wrapping_add(1));
        let v_round_ac = _mm256_set1_epi32(rounding[1]);
        let v_quant_ac = _mm256_set1_epi32(quant[1]);
        let v_qshift_ac = _mm256_set1_epi32(qshift_val[1]);
        let v_dequant_ac = _mm256_set1_epi32(dequant[1]);
        let v_qm_half = _mm256_set1_epi32(AOM_QM_HALF);
        let v_limit_m1 = _mm256_set1_epi32((FAST_I32_COEFF_LIMIT - 1) as i32);
        let v_zero = _mm256_setzero_si256();
        let v_neg1 = _mm256_set1_epi32(-1);
        let v_i16_min = _mm256_set1_epi32(i32::from(i16::MIN));
        let v_i16_max = _mm256_set1_epi32(i32::from(i16::MAX));
        let shift16_cnt = _mm_cvtsi32_si128(16);
        let qshift_cnt = _mm_cvtsi32_si128(qshift as i32);
        let ls_cnt = _mm_cvtsi32_si128(ls as i32);
        let mut v_eob = v_neg1;

        // Chunk 0..8: lane 0 uses DC params, lanes 1..7 use AC params.
        {
            let v_c = load_s32x8(&coeff[0..8]);
            let v_qm = load_u8x8_as_s32x8(&qm[0..8]);
            let v_sign = _mm256_srai_epi32::<31>(v_c);
            let v_abs = _mm256_sub_epi32(_mm256_xor_si256(v_c, v_sign), v_sign);

            let v_zbin0_m1 = _mm256_setr_epi32(
                zbin[0].wrapping_sub(1),
                zbin[1].wrapping_sub(1),
                zbin[1].wrapping_sub(1),
                zbin[1].wrapping_sub(1),
                zbin[1].wrapping_sub(1),
                zbin[1].wrapping_sub(1),
                zbin[1].wrapping_sub(1),
                zbin[1].wrapping_sub(1),
            );
            let v_act = if HIGHBD {
                let v_nzbin0_p1 = _mm256_setr_epi32(
                    nzbin[0].wrapping_add(1),
                    nzbin[1].wrapping_add(1),
                    nzbin[1].wrapping_add(1),
                    nzbin[1].wrapping_add(1),
                    nzbin[1].wrapping_add(1),
                    nzbin[1].wrapping_add(1),
                    nzbin[1].wrapping_add(1),
                    nzbin[1].wrapping_add(1),
                );
                let cwt = _mm256_mullo_epi32(v_c, v_qm);
                _mm256_or_si256(
                    _mm256_cmpgt_epi32(cwt, v_zbin0_m1),
                    _mm256_cmpgt_epi32(v_nzbin0_p1, cwt),
                )
            } else {
                _mm256_cmpgt_epi32(_mm256_mullo_epi32(v_abs, v_qm), v_zbin0_m1)
            };

            if nonneg_params && _mm256_testz_si256(v_act, v_act) != 0 {
                store_s32x8(&mut qcoeff[0..8], v_zero);
                store_s32x8(&mut dqcoeff[0..8], v_zero);
            } else {
                let out_of_range = _mm256_or_si256(
                    _mm256_cmpgt_epi32(v_abs, v_limit_m1),
                    _mm256_cmpgt_epi32(v_zero, v_abs),
                );
                let can_fast = nonneg_params && _mm256_testz_si256(out_of_range, out_of_range) != 0;
                if can_fast {
                    let v_round0 = _mm256_setr_epi32(
                        rounding[0],
                        rounding[1],
                        rounding[1],
                        rounding[1],
                        rounding[1],
                        rounding[1],
                        rounding[1],
                        rounding[1],
                    );
                    let v_quant0 = _mm256_setr_epi32(
                        quant[0], quant[1], quant[1], quant[1], quant[1], quant[1], quant[1],
                        quant[1],
                    );
                    let v_qshift0 = _mm256_setr_epi32(
                        qshift_val[0],
                        qshift_val[1],
                        qshift_val[1],
                        qshift_val[1],
                        qshift_val[1],
                        qshift_val[1],
                        qshift_val[1],
                        qshift_val[1],
                    );
                    let v_dequant0 = _mm256_setr_epi32(
                        dequant[0], dequant[1], dequant[1], dequant[1], dequant[1], dequant[1],
                        dequant[1], dequant[1],
                    );
                    let mut v_tmp = _mm256_add_epi32(v_abs, v_round0);
                    if !HIGHBD {
                        v_tmp = _mm256_min_epi32(_mm256_max_epi32(v_tmp, v_i16_min), v_i16_max);
                    }
                    let v_tmpw = _mm256_mullo_epi32(v_tmp, v_qm);
                    let v_mul1 = mul_rshift_nonneg_epi32(v_tmpw, v_quant0, shift16_cnt);
                    let v_tmp2 = _mm256_add_epi32(v_mul1, v_tmpw);
                    let v_raw_q = mul_rshift_nonneg_epi32(v_tmp2, v_qshift0, qshift_cnt);
                    let v_abs_q = _mm256_and_si256(v_raw_q, v_act);

                    let v_iqm = load_u8x8_as_s32x8(&iqm[0..8]);
                    let v_deq = _mm256_srai_epi32::<5>(_mm256_add_epi32(
                        _mm256_mullo_epi32(v_dequant0, v_iqm),
                        v_qm_half,
                    ));
                    let v_abs_dq = _mm256_sra_epi32(_mm256_mullo_epi32(v_abs_q, v_deq), ls_cnt);

                    let v_qc = _mm256_sub_epi32(_mm256_xor_si256(v_abs_q, v_sign), v_sign);
                    let v_dqc = _mm256_sub_epi32(_mm256_xor_si256(v_abs_dq, v_sign), v_sign);
                    store_s32x8(&mut qcoeff[0..8], v_qc);
                    store_s32x8(&mut dqcoeff[0..8], v_dqc);

                    let v_is = load_s16x8_as_s32x8(&iscan[0..8]);
                    let v_zero_mask = _mm256_cmpeq_epi32(v_abs_q, v_zero);
                    let v_cand = _mm256_blendv_epi8(v_is, v_neg1, v_zero_mask);
                    v_eob = _mm256_max_epi32(v_eob, v_cand);
                } else {
                    scalar_b_elem::<HIGHBD>(
                        coeff[0],
                        qm[0],
                        iqm[0],
                        iscan[0],
                        &mut qcoeff[0],
                        &mut dqcoeff[0],
                        zbin[0],
                        nzbin[0],
                        rounding[0],
                        quant[0],
                        qshift_val[0],
                        dequant[0],
                        qshift,
                        ls,
                        &mut eob_scalar,
                    );
                    for rc in 1..8 {
                        scalar_b_elem::<HIGHBD>(
                            coeff[rc],
                            qm[rc],
                            iqm[rc],
                            iscan[rc],
                            &mut qcoeff[rc],
                            &mut dqcoeff[rc],
                            zbin[1],
                            nzbin[1],
                            rounding[1],
                            quant[1],
                            qshift_val[1],
                            dequant[1],
                            qshift,
                            ls,
                            &mut eob_scalar,
                        );
                    }
                }
            }
        }

        let aligned_len = ((n - 8) / 8) * 8;
        let body_end = 8 + aligned_len;
        if aligned_len > 0 {
            let c_chunks = coeff[8..body_end].chunks_exact(8);
            let qm_chunks = qm[8..body_end].chunks_exact(8);
            let iqm_chunks = iqm[8..body_end].chunks_exact(8);
            let is_chunks = iscan[8..body_end].chunks_exact(8);
            let qc_chunks = qcoeff[8..body_end].chunks_exact_mut(8);
            let dqc_chunks = dqcoeff[8..body_end].chunks_exact_mut(8);

            for (((((c8, qm8), iqm8), is8), qc8), dqc8) in c_chunks
                .zip(qm_chunks)
                .zip(iqm_chunks)
                .zip(is_chunks)
                .zip(qc_chunks)
                .zip(dqc_chunks)
            {
                let v_c = load_s32x8(c8);
                let v_qm = load_u8x8_as_s32x8(qm8);
                let v_sign = _mm256_srai_epi32::<31>(v_c);
                let v_abs = _mm256_sub_epi32(_mm256_xor_si256(v_c, v_sign), v_sign);

                let v_act = if HIGHBD {
                    let cwt = _mm256_mullo_epi32(v_c, v_qm);
                    _mm256_or_si256(
                        _mm256_cmpgt_epi32(cwt, v_zbin_ac_m1),
                        _mm256_cmpgt_epi32(v_nzbin_ac_p1, cwt),
                    )
                } else {
                    _mm256_cmpgt_epi32(_mm256_mullo_epi32(v_abs, v_qm), v_zbin_ac_m1)
                };

                if nonneg_params && _mm256_testz_si256(v_act, v_act) != 0 {
                    store_s32x8(qc8, v_zero);
                    store_s32x8(dqc8, v_zero);
                    continue;
                }

                let out_of_range = _mm256_or_si256(
                    _mm256_cmpgt_epi32(v_abs, v_limit_m1),
                    _mm256_cmpgt_epi32(v_zero, v_abs),
                );
                let can_fast = nonneg_params && _mm256_testz_si256(out_of_range, out_of_range) != 0;

                if can_fast {
                    let mut v_tmp = _mm256_add_epi32(v_abs, v_round_ac);
                    if !HIGHBD {
                        v_tmp = _mm256_min_epi32(_mm256_max_epi32(v_tmp, v_i16_min), v_i16_max);
                    }
                    let v_tmpw = _mm256_mullo_epi32(v_tmp, v_qm);
                    let v_mul1 = mul_rshift_nonneg_epi32(v_tmpw, v_quant_ac, shift16_cnt);
                    let v_tmp2 = _mm256_add_epi32(v_mul1, v_tmpw);
                    let v_raw_q = mul_rshift_nonneg_epi32(v_tmp2, v_qshift_ac, qshift_cnt);
                    let v_abs_q = _mm256_and_si256(v_raw_q, v_act);

                    let v_iqm = load_u8x8_as_s32x8(iqm8);
                    let v_deq = _mm256_srai_epi32::<5>(_mm256_add_epi32(
                        _mm256_mullo_epi32(v_dequant_ac, v_iqm),
                        v_qm_half,
                    ));
                    let v_abs_dq = _mm256_sra_epi32(_mm256_mullo_epi32(v_abs_q, v_deq), ls_cnt);

                    let v_qc = _mm256_sub_epi32(_mm256_xor_si256(v_abs_q, v_sign), v_sign);
                    let v_dqc = _mm256_sub_epi32(_mm256_xor_si256(v_abs_dq, v_sign), v_sign);
                    store_s32x8(qc8, v_qc);
                    store_s32x8(dqc8, v_dqc);

                    let v_is = load_s16x8_as_s32x8(is8);
                    let v_zero_mask = _mm256_cmpeq_epi32(v_abs_q, v_zero);
                    let v_cand = _mm256_blendv_epi8(v_is, v_neg1, v_zero_mask);
                    v_eob = _mm256_max_epi32(v_eob, v_cand);
                } else {
                    for k in 0..8 {
                        scalar_b_elem::<HIGHBD>(
                            c8[k],
                            qm8[k],
                            iqm8[k],
                            is8[k],
                            &mut qc8[k],
                            &mut dqc8[k],
                            zbin[1],
                            nzbin[1],
                            rounding[1],
                            quant[1],
                            qshift_val[1],
                            dequant[1],
                            qshift,
                            ls,
                            &mut eob_scalar,
                        );
                    }
                }
            }
        }

        for rc in body_end..n {
            scalar_b_elem::<HIGHBD>(
                coeff[rc],
                qm[rc],
                iqm[rc],
                iscan[rc],
                &mut qcoeff[rc],
                &mut dqcoeff[rc],
                zbin[1],
                nzbin[1],
                rounding[1],
                quant[1],
                qshift_val[1],
                dequant[1],
                qshift,
                ls,
                &mut eob_scalar,
            );
        }

        horizontal_max_epi32(v_eob).max(eob_scalar)
    }
}

// ============================================================================
// Portable scalar fallback (used when SIMD is unavailable or masked via RTCD)
// ============================================================================

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn scalar_quantize_fp_all<const CLAMP_I16: bool>(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    rounding: [i32; 2],
    quant: [i32; 2],
    dequant: [i32; 2],
    thresh_i32: [i32; 2],
    thresh: [i64; 2],
    qshift: u32,
    ls: u32,
) -> i32 {
    let n = coeff.len();
    let mut eob = -1i32;
    scalar_fp_elem::<CLAMP_I16>(
        coeff[0],
        qm[0],
        iqm[0],
        iscan[0],
        &mut qcoeff[0],
        &mut dqcoeff[0],
        rounding[0],
        quant[0],
        dequant[0],
        thresh[0],
        qshift,
        ls,
        &mut eob,
    );
    let prefix_end = n.min(8);
    for rc in 1..prefix_end {
        scalar_fp_elem::<CLAMP_I16>(
            coeff[rc],
            qm[rc],
            iqm[rc],
            iscan[rc],
            &mut qcoeff[rc],
            &mut dqcoeff[rc],
            rounding[1],
            quant[1],
            dequant[1],
            thresh[1],
            qshift,
            ls,
            &mut eob,
        );
    }
    if n <= 8 {
        return eob;
    }

    let mut eob_lanes = [-1i32; 8];
    let aligned_len = ((n - 8) / 8) * 8;
    let body_end = 8 + aligned_len;
    let c_chunks = coeff[8..body_end].chunks_exact(8);
    let qm_chunks = qm[8..body_end].chunks_exact(8);
    let iqm_chunks = iqm[8..body_end].chunks_exact(8);
    let is_chunks = iscan[8..body_end].chunks_exact(8);
    let qc_chunks = qcoeff[8..body_end].chunks_exact_mut(8);
    let dqc_chunks = dqcoeff[8..body_end].chunks_exact_mut(8);

    for (((((c8, qm8), iqm8), is8), qc8), dqc8) in c_chunks
        .zip(qm_chunks)
        .zip(iqm_chunks)
        .zip(is_chunks)
        .zip(qc_chunks)
        .zip(dqc_chunks)
    {
        let mut or_abs = 0u32;
        let mut abs_arr = [0i32; 8];
        let mut signs = [0i32; 8];
        for k in 0..8 {
            let c = c8[k];
            let sign = c >> 31;
            let abs_c = (c ^ sign).wrapping_sub(sign);
            signs[k] = sign;
            abs_arr[k] = abs_c;
            or_abs |= abs_c as u32;
        }

        if or_abs < FAST_I32_COEFF_LIMIT {
            let mut active_mask = 0u32;
            let mut active = [false; 8];
            for k in 0..8 {
                let a = abs_arr[k].wrapping_mul(i32::from(qm8[k])) >= thresh_i32[1];
                active[k] = a;
                active_mask |= u32::from(a);
            }
            if active_mask == 0 {
                for k in 0..8 {
                    qc8[k].write(0);
                    dqc8[k].write(0);
                }
            } else {
                for k in 0..8 {
                    let wt = i32::from(qm8[k]);
                    let mut tmp = abs_arr[k].wrapping_add(rounding[1]);
                    if CLAMP_I16 {
                        tmp = tmp.clamp(i32::from(i16::MIN), i32::from(i16::MAX));
                    }
                    let q_wt = wt * quant[1];
                    let raw_q = ((i64::from(tmp) * i64::from(q_wt)) >> qshift) as i32;
                    let abs_q = if active[k] { raw_q } else { 0 };
                    let deq = (dequant[1] * i32::from(iqm8[k]) + AOM_QM_HALF) >> AOM_QM_BITS;
                    let abs_dq = abs_q.wrapping_mul(deq) >> ls;
                    let sign = signs[k];
                    qc8[k].write((abs_q ^ sign).wrapping_sub(sign));
                    dqc8[k].write((abs_dq ^ sign).wrapping_sub(sign));
                    let eob_cand = if abs_q != 0 { i32::from(is8[k]) } else { -1 };
                    eob_lanes[k] = eob_lanes[k].max(eob_cand);
                }
            }
        } else {
            for k in 0..8 {
                scalar_fp_elem::<CLAMP_I16>(
                    c8[k],
                    qm8[k],
                    iqm8[k],
                    is8[k],
                    &mut qc8[k],
                    &mut dqc8[k],
                    rounding[1],
                    quant[1],
                    dequant[1],
                    thresh[1],
                    qshift,
                    ls,
                    &mut eob,
                );
            }
        }
    }

    eob = eob.max(horizontal_max_i32_8(eob_lanes));
    for rc in body_end..n {
        scalar_fp_elem::<CLAMP_I16>(
            coeff[rc],
            qm[rc],
            iqm[rc],
            iscan[rc],
            &mut qcoeff[rc],
            &mut dqcoeff[rc],
            rounding[1],
            quant[1],
            dequant[1],
            thresh[1],
            qshift,
            ls,
            &mut eob,
        );
    }
    eob
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn scalar_quantize_b_all<const HIGHBD: bool>(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    zbin: [i32; 2],
    rounding: [i32; 2],
    quant: [i32; 2],
    qshift_val: [i32; 2],
    dequant: [i32; 2],
    qshift: u32,
    ls: u32,
) -> i32 {
    let n = coeff.len();
    let nzbin = [-zbin[0], -zbin[1]];
    let mut eob = -1i32;
    scalar_b_elem::<HIGHBD>(
        coeff[0],
        qm[0],
        iqm[0],
        iscan[0],
        &mut qcoeff[0],
        &mut dqcoeff[0],
        zbin[0],
        nzbin[0],
        rounding[0],
        quant[0],
        qshift_val[0],
        dequant[0],
        qshift,
        ls,
        &mut eob,
    );
    let prefix_end = n.min(8);
    for rc in 1..prefix_end {
        scalar_b_elem::<HIGHBD>(
            coeff[rc],
            qm[rc],
            iqm[rc],
            iscan[rc],
            &mut qcoeff[rc],
            &mut dqcoeff[rc],
            zbin[1],
            nzbin[1],
            rounding[1],
            quant[1],
            qshift_val[1],
            dequant[1],
            qshift,
            ls,
            &mut eob,
        );
    }
    if n <= 8 {
        return eob;
    }

    let quant_ac64 = i64::from(quant[1]);
    let qshift_ac64 = i64::from(qshift_val[1]);
    let mut eob_lanes = [-1i32; 8];
    let aligned_len = ((n - 8) / 8) * 8;
    let body_end = 8 + aligned_len;
    let c_chunks = coeff[8..body_end].chunks_exact(8);
    let qm_chunks = qm[8..body_end].chunks_exact(8);
    let iqm_chunks = iqm[8..body_end].chunks_exact(8);
    let is_chunks = iscan[8..body_end].chunks_exact(8);
    let qc_chunks = qcoeff[8..body_end].chunks_exact_mut(8);
    let dqc_chunks = dqcoeff[8..body_end].chunks_exact_mut(8);

    for (((((c8, qm8), iqm8), is8), qc8), dqc8) in c_chunks
        .zip(qm_chunks)
        .zip(iqm_chunks)
        .zip(is_chunks)
        .zip(qc_chunks)
        .zip(dqc_chunks)
    {
        let mut active_mask = 0u32;
        let mut active = [false; 8];
        let mut signs = [0i32; 8];
        let mut abs_arr = [0i32; 8];
        let mut or_abs = 0u32;
        for k in 0..8 {
            let c = c8[k];
            let sign = c >> 31;
            let abs_c = (c ^ sign).wrapping_sub(sign);
            let wt = i32::from(qm8[k]);
            let a = if HIGHBD {
                let c_wt = c.wrapping_mul(wt);
                c_wt >= zbin[1] || c_wt <= nzbin[1]
            } else {
                abs_c.wrapping_mul(wt) >= zbin[1]
            };
            signs[k] = sign;
            abs_arr[k] = abs_c;
            or_abs |= abs_c as u32;
            active[k] = a;
            active_mask |= u32::from(a);
        }

        if active_mask == 0 {
            for k in 0..8 {
                qc8[k].write(0);
                dqc8[k].write(0);
            }
        } else if !HIGHBD || or_abs < FAST_I32_COEFF_LIMIT {
            for k in 0..8 {
                let wt = i32::from(qm8[k]);
                let mut tmp = abs_arr[k].wrapping_add(rounding[1]);
                if !HIGHBD {
                    tmp = tmp.clamp(i32::from(i16::MIN), i32::from(i16::MAX));
                }
                let tmpw_i32 = tmp.wrapping_mul(wt);
                let tmp2_i32 = ((i64::from(tmpw_i32) * quant_ac64) >> 16) as i32 + tmpw_i32;
                let raw_q = ((i64::from(tmp2_i32) * qshift_ac64) >> qshift) as i32;
                let abs_q = if active[k] { raw_q } else { 0 };
                let deq = (dequant[1] * i32::from(iqm8[k]) + AOM_QM_HALF) >> AOM_QM_BITS;
                let abs_dq = abs_q.wrapping_mul(deq) >> ls;
                let sign = signs[k];
                qc8[k].write((abs_q ^ sign).wrapping_sub(sign));
                dqc8[k].write((abs_dq ^ sign).wrapping_sub(sign));
                let eob_cand = if abs_q != 0 { i32::from(is8[k]) } else { -1 };
                eob_lanes[k] = eob_lanes[k].max(eob_cand);
            }
        } else {
            for k in 0..8 {
                scalar_b_elem::<HIGHBD>(
                    c8[k],
                    qm8[k],
                    iqm8[k],
                    is8[k],
                    &mut qc8[k],
                    &mut dqc8[k],
                    zbin[1],
                    nzbin[1],
                    rounding[1],
                    quant[1],
                    qshift_val[1],
                    dequant[1],
                    qshift,
                    ls,
                    &mut eob,
                );
            }
        }
    }

    eob = eob.max(horizontal_max_i32_8(eob_lanes));
    for rc in body_end..n {
        scalar_b_elem::<HIGHBD>(
            coeff[rc],
            qm[rc],
            iqm[rc],
            iscan[rc],
            &mut qcoeff[rc],
            &mut dqcoeff[rc],
            zbin[1],
            nzbin[1],
            rounding[1],
            quant[1],
            qshift_val[1],
            dequant[1],
            qshift,
            ls,
            &mut eob,
        );
    }
    eob
}

// ============================================================================
// Crate-internal qmatrix quantization entry points
// ============================================================================

#[inline]
#[allow(clippy::too_many_arguments)]
fn quantize_fp_dispatch_scalar<const CLAMP_I16: bool>(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    let n = coeff
        .len()
        .min(qm.len())
        .min(iqm.len())
        .min(iscan.len())
        .min(qcoeff.len())
        .min(dqcoeff.len());
    if n == 0 {
        return 0;
    }

    let ls = log_scale as u32;
    let thresh_shift = (AOM_QM_BITS as i32 - (1 + log_scale)) as u32;
    let qshift = (16 - log_scale + AOM_QM_BITS as i32) as u32;
    let rounding = [
        log_scaled(round[0], log_scale),
        log_scaled(round[1], log_scale),
    ];
    let quant_i32 = [i32::from(quant[0]), i32::from(quant[1])];
    let dequant_i32 = [i32::from(dequant[0]), i32::from(dequant[1])];
    let thresh_i32 = [
        dequant_i32[0] << thresh_shift,
        dequant_i32[1] << thresh_shift,
    ];
    let thresh = [i64::from(thresh_i32[0]), i64::from(thresh_i32[1])];

    let eob = scalar_quantize_fp_all::<CLAMP_I16>(
        &coeff[..n],
        &qm[..n],
        &iqm[..n],
        &iscan[..n],
        &mut qcoeff[..n],
        &mut dqcoeff[..n],
        rounding,
        quant_i32,
        dequant_i32,
        thresh_i32,
        thresh,
        qshift,
        ls,
    );

    (eob + 1) as u16
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[inline]
#[allow(clippy::too_many_arguments)]
fn quantize_fp_dispatch_neon<const CLAMP_I16: bool>(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    let n = coeff
        .len()
        .min(qm.len())
        .min(iqm.len())
        .min(iscan.len())
        .min(qcoeff.len())
        .min(dqcoeff.len());
    if n == 0 {
        return 0;
    }

    let ls = log_scale as u32;
    let thresh_shift = (AOM_QM_BITS as i32 - (1 + log_scale)) as u32;
    let qshift = (16 - log_scale + AOM_QM_BITS as i32) as u32;
    let rounding = [
        log_scaled(round[0], log_scale),
        log_scaled(round[1], log_scale),
    ];
    let quant_i32 = [i32::from(quant[0]), i32::from(quant[1])];
    let dequant_i32 = [i32::from(dequant[0]), i32::from(dequant[1])];
    let thresh_i32 = [
        dequant_i32[0] << thresh_shift,
        dequant_i32[1] << thresh_shift,
    ];
    let thresh = [i64::from(thresh_i32[0]), i64::from(thresh_i32[1])];

    let eob = neon_qmatrix::quantize_fp_all::<CLAMP_I16>(
        &coeff[..n],
        &qm[..n],
        &iqm[..n],
        &iscan[..n],
        &mut qcoeff[..n],
        &mut dqcoeff[..n],
        rounding,
        quant_i32,
        dequant_i32,
        thresh_i32,
        thresh,
        qshift,
        ls,
    );

    (eob + 1) as u16
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[inline]
#[allow(clippy::too_many_arguments)]
fn quantize_fp_dispatch_avx2<const CLAMP_I16: bool>(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    let n = coeff
        .len()
        .min(qm.len())
        .min(iqm.len())
        .min(iscan.len())
        .min(qcoeff.len())
        .min(dqcoeff.len());
    if n == 0 {
        return 0;
    }

    let ls = log_scale as u32;
    let thresh_shift = (AOM_QM_BITS as i32 - (1 + log_scale)) as u32;
    let qshift = (16 - log_scale + AOM_QM_BITS as i32) as u32;
    let rounding = [
        log_scaled(round[0], log_scale),
        log_scaled(round[1], log_scale),
    ];
    let quant_i32 = [i32::from(quant[0]), i32::from(quant[1])];
    let dequant_i32 = [i32::from(dequant[0]), i32::from(dequant[1])];
    let thresh_i32 = [
        dequant_i32[0] << thresh_shift,
        dequant_i32[1] << thresh_shift,
    ];
    let thresh = [i64::from(thresh_i32[0]), i64::from(thresh_i32[1])];

    let eob = avx2_qmatrix::quantize_fp_all::<CLAMP_I16>(
        &coeff[..n],
        &qm[..n],
        &iqm[..n],
        &iscan[..n],
        &mut qcoeff[..n],
        &mut dqcoeff[..n],
        rounding,
        quant_i32,
        dequant_i32,
        thresh_i32,
        thresh,
        qshift,
        ls,
    );
    (eob + 1) as u16
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn quantize_fp_qmatrix_avx2(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    quantize_fp_dispatch_avx2::<true>(
        coeff, qm, iqm, iscan, qcoeff, dqcoeff, round, quant, dequant, log_scale,
    )
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn quantize_fp_qmatrix_neon(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    quantize_fp_dispatch_neon::<true>(
        coeff, qm, iqm, iscan, qcoeff, dqcoeff, round, quant, dequant, log_scale,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn quantize_fp_qmatrix(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    quantize_fp_dispatch_scalar::<true>(
        coeff, qm, iqm, iscan, qcoeff, dqcoeff, round, quant, dequant, log_scale,
    )
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn highbd_quantize_fp_qmatrix_avx2(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    quantize_fp_dispatch_avx2::<false>(
        coeff, qm, iqm, iscan, qcoeff, dqcoeff, round, quant, dequant, log_scale,
    )
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn highbd_quantize_fp_qmatrix_neon(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    quantize_fp_dispatch_neon::<false>(
        coeff, qm, iqm, iscan, qcoeff, dqcoeff, round, quant, dequant, log_scale,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn highbd_quantize_fp_qmatrix(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    round: [i16; 2],
    quant: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    quantize_fp_dispatch_scalar::<false>(
        coeff, qm, iqm, iscan, qcoeff, dqcoeff, round, quant, dequant, log_scale,
    )
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn quantize_b_dispatch_scalar<const HIGHBD: bool>(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    zbin: [i16; 2],
    round: [i16; 2],
    quant: [i16; 2],
    quant_shift: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    let n = coeff
        .len()
        .min(qm.len())
        .min(iqm.len())
        .min(iscan.len())
        .min(qcoeff.len())
        .min(dqcoeff.len());
    if n == 0 {
        return 0;
    }

    let ls = log_scale as u32;
    let qshift = (16 - log_scale + AOM_QM_BITS as i32) as u32;
    let zbin_i32 = [
        log_scaled(zbin[0], log_scale) << AOM_QM_BITS,
        log_scaled(zbin[1], log_scale) << AOM_QM_BITS,
    ];
    let rounding = [
        log_scaled(round[0], log_scale),
        log_scaled(round[1], log_scale),
    ];
    let quant_i32 = [i32::from(quant[0]), i32::from(quant[1])];
    let qshift_val = [i32::from(quant_shift[0]), i32::from(quant_shift[1])];
    let dequant_i32 = [i32::from(dequant[0]), i32::from(dequant[1])];

    let eob = scalar_quantize_b_all::<HIGHBD>(
        &coeff[..n],
        &qm[..n],
        &iqm[..n],
        &iscan[..n],
        &mut qcoeff[..n],
        &mut dqcoeff[..n],
        zbin_i32,
        rounding,
        quant_i32,
        qshift_val,
        dequant_i32,
        qshift,
        ls,
    );

    (eob + 1) as u16
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[inline]
#[allow(clippy::too_many_arguments)]
fn quantize_b_dispatch_neon<const HIGHBD: bool>(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    zbin: [i16; 2],
    round: [i16; 2],
    quant: [i16; 2],
    quant_shift: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    let n = coeff
        .len()
        .min(qm.len())
        .min(iqm.len())
        .min(iscan.len())
        .min(qcoeff.len())
        .min(dqcoeff.len());
    if n == 0 {
        return 0;
    }

    let ls = log_scale as u32;
    let qshift = (16 - log_scale + AOM_QM_BITS as i32) as u32;
    let zbin_i32 = [
        log_scaled(zbin[0], log_scale) << AOM_QM_BITS,
        log_scaled(zbin[1], log_scale) << AOM_QM_BITS,
    ];
    let rounding = [
        log_scaled(round[0], log_scale),
        log_scaled(round[1], log_scale),
    ];
    let quant_i32 = [i32::from(quant[0]), i32::from(quant[1])];
    let qshift_val = [i32::from(quant_shift[0]), i32::from(quant_shift[1])];
    let dequant_i32 = [i32::from(dequant[0]), i32::from(dequant[1])];

    let eob = neon_qmatrix::quantize_b_all::<HIGHBD>(
        &coeff[..n],
        &qm[..n],
        &iqm[..n],
        &iscan[..n],
        &mut qcoeff[..n],
        &mut dqcoeff[..n],
        zbin_i32,
        rounding,
        quant_i32,
        qshift_val,
        dequant_i32,
        qshift,
        ls,
    );

    (eob + 1) as u16
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[inline]
#[allow(clippy::too_many_arguments)]
fn quantize_b_dispatch_avx2<const HIGHBD: bool>(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    zbin: [i16; 2],
    round: [i16; 2],
    quant: [i16; 2],
    quant_shift: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    let n = coeff
        .len()
        .min(qm.len())
        .min(iqm.len())
        .min(iscan.len())
        .min(qcoeff.len())
        .min(dqcoeff.len());
    if n == 0 {
        return 0;
    }

    let ls = log_scale as u32;
    let qshift = (16 - log_scale + AOM_QM_BITS as i32) as u32;
    let zbin_i32 = [
        log_scaled(zbin[0], log_scale) << AOM_QM_BITS,
        log_scaled(zbin[1], log_scale) << AOM_QM_BITS,
    ];
    let rounding = [
        log_scaled(round[0], log_scale),
        log_scaled(round[1], log_scale),
    ];
    let quant_i32 = [i32::from(quant[0]), i32::from(quant[1])];
    let qshift_val = [i32::from(quant_shift[0]), i32::from(quant_shift[1])];
    let dequant_i32 = [i32::from(dequant[0]), i32::from(dequant[1])];

    let eob = avx2_qmatrix::quantize_b_all::<HIGHBD>(
        &coeff[..n],
        &qm[..n],
        &iqm[..n],
        &iscan[..n],
        &mut qcoeff[..n],
        &mut dqcoeff[..n],
        zbin_i32,
        rounding,
        quant_i32,
        qshift_val,
        dequant_i32,
        qshift,
        ls,
    );
    (eob + 1) as u16
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn quantize_b_qmatrix_avx2(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    zbin: [i16; 2],
    round: [i16; 2],
    quant: [i16; 2],
    quant_shift: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    quantize_b_dispatch_avx2::<false>(
        coeff,
        qm,
        iqm,
        iscan,
        qcoeff,
        dqcoeff,
        zbin,
        round,
        quant,
        quant_shift,
        dequant,
        log_scale,
    )
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn quantize_b_qmatrix_neon(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    zbin: [i16; 2],
    round: [i16; 2],
    quant: [i16; 2],
    quant_shift: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    quantize_b_dispatch_neon::<false>(
        coeff,
        qm,
        iqm,
        iscan,
        qcoeff,
        dqcoeff,
        zbin,
        round,
        quant,
        quant_shift,
        dequant,
        log_scale,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn quantize_b_qmatrix(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    zbin: [i16; 2],
    round: [i16; 2],
    quant: [i16; 2],
    quant_shift: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    quantize_b_dispatch_scalar::<false>(
        coeff,
        qm,
        iqm,
        iscan,
        qcoeff,
        dqcoeff,
        zbin,
        round,
        quant,
        quant_shift,
        dequant,
        log_scale,
    )
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn highbd_quantize_b_qmatrix_avx2(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    zbin: [i16; 2],
    round: [i16; 2],
    quant: [i16; 2],
    quant_shift: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    quantize_b_dispatch_avx2::<true>(
        coeff,
        qm,
        iqm,
        iscan,
        qcoeff,
        dqcoeff,
        zbin,
        round,
        quant,
        quant_shift,
        dequant,
        log_scale,
    )
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn highbd_quantize_b_qmatrix_neon(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    zbin: [i16; 2],
    round: [i16; 2],
    quant: [i16; 2],
    quant_shift: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    quantize_b_dispatch_neon::<true>(
        coeff,
        qm,
        iqm,
        iscan,
        qcoeff,
        dqcoeff,
        zbin,
        round,
        quant,
        quant_shift,
        dequant,
        log_scale,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn highbd_quantize_b_qmatrix(
    coeff: &[i32],
    qm: &[u8],
    iqm: &[u8],
    iscan: &[i16],
    qcoeff: &mut [MaybeUninit<i32>],
    dqcoeff: &mut [MaybeUninit<i32>],
    zbin: [i16; 2],
    round: [i16; 2],
    quant: [i16; 2],
    quant_shift: [i16; 2],
    dequant: [i16; 2],
    log_scale: i32,
) -> u16 {
    quantize_b_dispatch_scalar::<true>(
        coeff,
        qm,
        iqm,
        iscan,
        qcoeff,
        dqcoeff,
        zbin,
        round,
        quant,
        quant_shift,
        dequant,
        log_scale,
    )
}

// ============================================================================
// Superblock Sobel + HOG gradient computation (zero-division binary search)
// ============================================================================

const HOG_NEG_THRESHOLDS: [i32; 16] = [
    -1_334_015, -441_798, -261_605, -183_158, -138_560, -109_331, -88_359, -72_303, -59_392,
    -48_579, -39_272, -30_982, -23_445, -16_400, -9_715, -3_194,
];

/// Positive thresholds + 1 (bins 16..30). For `b > 0` and `T >= 0`,
/// `trunc(a / b) > T` iff `a >= (T + 1) * b`.
const HOG_POS_THRESHOLDS_PLUS_ONE: [i32; 15] = [
    3_228, 9_749, 16_434, 23_479, 31_016, 39_306, 48_612, 59_426, 72_337, 88_393, 109_365, 138_594,
    183_192, 261_639, 441_832,
];

/// Exact zero-division replacement for `get_hist_bin_idx(dx, dy)` on 8-bit Sobel
/// gradients (`|dx| <= 1020`, `|dy| <= 1020`), where every `threshold * |dx|`
/// fits in `i32` (`<= 1,360,695,300 < i32::MAX`).
#[inline(always)]
fn hist_bin_idx_u8(dx: i32, dy: i32) -> i8 {
    let mask = dx >> 31;
    let b = (dx ^ mask) - mask;
    let a = ((dy << 16) ^ mask) - mask;
    if a <= HOG_NEG_THRESHOLDS[15] * b {
        let mut idx = 0usize;
        if a > HOG_NEG_THRESHOLDS[idx + 7] * b {
            idx += 8;
        }
        if a > HOG_NEG_THRESHOLDS[idx + 3] * b {
            idx += 4;
        }
        if a > HOG_NEG_THRESHOLDS[idx + 1] * b {
            idx += 2;
        }
        if a > HOG_NEG_THRESHOLDS[idx] * b {
            idx += 1;
        }
        idx as i8
    } else {
        let mut idx = 0usize;
        if a >= HOG_POS_THRESHOLDS_PLUS_ONE[idx + 7] * b {
            idx += 8;
        }
        if a >= HOG_POS_THRESHOLDS_PLUS_ONE[idx + 3] * b {
            idx += 4;
        }
        if a >= HOG_POS_THRESHOLDS_PLUS_ONE[idx + 1] * b {
            idx += 2;
        }
        if idx < 15 && a >= HOG_POS_THRESHOLDS_PLUS_ONE[idx] * b {
            idx += 1;
        }
        (16 + idx) as i8
    }
}

/// Exact zero-division replacement for `get_hist_bin_idx(dx, dy)` on 10/12-bit
/// Sobel gradients (`|dx| <= 16380`, `|dy| <= 16380`) using `i64` products.
#[inline(always)]
fn hist_bin_idx_hbd(dx: i32, dy: i32) -> i8 {
    let mask = dx >> 31;
    let mask64 = i64::from(mask);
    let b = i64::from((dx ^ mask).wrapping_sub(mask));
    let a = ((i64::from(dy) << 16) ^ mask64).wrapping_sub(mask64);
    if a <= i64::from(HOG_NEG_THRESHOLDS[15]) * b {
        let mut idx = 0usize;
        if a > i64::from(HOG_NEG_THRESHOLDS[idx + 7]) * b {
            idx += 8;
        }
        if a > i64::from(HOG_NEG_THRESHOLDS[idx + 3]) * b {
            idx += 4;
        }
        if a > i64::from(HOG_NEG_THRESHOLDS[idx + 1]) * b {
            idx += 2;
        }
        if a > i64::from(HOG_NEG_THRESHOLDS[idx]) * b {
            idx += 1;
        }
        idx as i8
    } else {
        let mut idx = 0usize;
        if a >= i64::from(HOG_POS_THRESHOLDS_PLUS_ONE[idx + 7]) * b {
            idx += 8;
        }
        if a >= i64::from(HOG_POS_THRESHOLDS_PLUS_ONE[idx + 3]) * b {
            idx += 4;
        }
        if a >= i64::from(HOG_POS_THRESHOLDS_PLUS_ONE[idx + 1]) * b {
            idx += 2;
        }
        if idx < 15 && a >= i64::from(HOG_POS_THRESHOLDS_PLUS_ONE[idx]) * b {
            idx += 1;
        }
        (16 + idx) as i8
    }
}

#[inline(always)]
fn compute_gradient_info_sb_u8_impl(
    src: &[u8],
    stride: usize,
    sb_width: usize,
    sb_height: usize,
    grad_info: &mut [MaybeUninit<crate::av1::encoder::types::PixelLevelGradientInfo>],
) {
    if sb_width < 3 || sb_height < 3 {
        return;
    }
    let inner_w = sb_width - 2;
    for r in 1..(sb_height - 1) {
        let prev = &src[(r - 1) * stride..(r - 1) * stride + sb_width];
        let curr = &src[r * stride..r * stride + sb_width];
        let next = &src[(r + 1) * stride..(r + 1) * stride + sb_width];
        let out_inner = &mut grad_info[r * sb_width + 1..r * sb_width + 1 + inner_w];

        let p_l = &prev[..inner_w];
        let p_m = &prev[1..1 + inner_w];
        let p_r = &prev[2..2 + inner_w];
        let c_l = &curr[..inner_w];
        let c_r = &curr[2..2 + inner_w];
        let n_l = &next[..inner_w];
        let n_m = &next[1..1 + inner_w];
        let n_r = &next[2..2 + inner_w];

        for i in 0..inner_w {
            let pl = i32::from(p_l[i]);
            let pm = i32::from(p_m[i]);
            let pr = i32::from(p_r[i]);
            let cl = i32::from(c_l[i]);
            let cr = i32::from(c_r[i]);
            let nl = i32::from(n_l[i]);
            let nm = i32::from(n_m[i]);
            let nr = i32::from(n_r[i]);

            let dx = (pr + 2 * cr + nr) - (pl + 2 * cl + nl);
            let dy = (nl + 2 * nm + nr) - (pl + 2 * pm + pr);
            out_inner[i].write(crate::av1::encoder::types::PixelLevelGradientInfo {
                abs_dx_abs_dy_sum: (dx.abs() + dy.abs()) as u16,
                hist_bin_idx: if dx != 0 { hist_bin_idx_u8(dx, dy) } else { -1 },
                is_dx_zero: dx == 0,
            });
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
pub(crate) fn compute_gradient_info_sb_u8_avx2(
    src: &[u8],
    stride: usize,
    sb_width: usize,
    sb_height: usize,
    grad_info: &mut [MaybeUninit<crate::av1::encoder::types::PixelLevelGradientInfo>],
) {
    compute_gradient_info_sb_u8_impl(src, stride, sb_width, sb_height, grad_info);
}

pub(crate) fn compute_gradient_info_sb_u8(
    src: &[u8],
    stride: usize,
    sb_width: usize,
    sb_height: usize,
    grad_info: &mut [MaybeUninit<crate::av1::encoder::types::PixelLevelGradientInfo>],
) {
    compute_gradient_info_sb_u8_impl(src, stride, sb_width, sb_height, grad_info);
}

#[inline(always)]
fn compute_gradient_info_sb_u16_impl(
    src: &[u16],
    stride: usize,
    sb_width: usize,
    sb_height: usize,
    grad_info: &mut [MaybeUninit<crate::av1::encoder::types::PixelLevelGradientInfo>],
) {
    if sb_width < 3 || sb_height < 3 {
        return;
    }
    let inner_w = sb_width - 2;
    for r in 1..(sb_height - 1) {
        let prev = &src[(r - 1) * stride..(r - 1) * stride + sb_width];
        let curr = &src[r * stride..r * stride + sb_width];
        let next = &src[(r + 1) * stride..(r + 1) * stride + sb_width];
        let out_inner = &mut grad_info[r * sb_width + 1..r * sb_width + 1 + inner_w];

        let p_l = &prev[..inner_w];
        let p_m = &prev[1..1 + inner_w];
        let p_r = &prev[2..2 + inner_w];
        let c_l = &curr[..inner_w];
        let c_r = &curr[2..2 + inner_w];
        let n_l = &next[..inner_w];
        let n_m = &next[1..1 + inner_w];
        let n_r = &next[2..2 + inner_w];

        for i in 0..inner_w {
            let pl = i32::from(p_l[i]);
            let pm = i32::from(p_m[i]);
            let pr = i32::from(p_r[i]);
            let cl = i32::from(c_l[i]);
            let cr = i32::from(c_r[i]);
            let nl = i32::from(n_l[i]);
            let nm = i32::from(n_m[i]);
            let nr = i32::from(n_r[i]);

            let dx = (pr + 2 * cr + nr) - (pl + 2 * cl + nl);
            let dy = (nl + 2 * nm + nr) - (pl + 2 * pm + pr);
            out_inner[i].write(crate::av1::encoder::types::PixelLevelGradientInfo {
                abs_dx_abs_dy_sum: (dx.abs() + dy.abs()) as u16,
                hist_bin_idx: if dx != 0 {
                    hist_bin_idx_hbd(dx, dy)
                } else {
                    -1
                },
                is_dx_zero: dx == 0,
            });
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
pub(crate) fn compute_gradient_info_sb_u16_avx2(
    src: &[u16],
    stride: usize,
    sb_width: usize,
    sb_height: usize,
    grad_info: &mut [MaybeUninit<crate::av1::encoder::types::PixelLevelGradientInfo>],
) {
    compute_gradient_info_sb_u16_impl(src, stride, sb_width, sb_height, grad_info);
}

pub(crate) fn compute_gradient_info_sb_u16(
    src: &[u16],
    stride: usize,
    sb_width: usize,
    sb_height: usize,
    grad_info: &mut [MaybeUninit<crate::av1::encoder::types::PixelLevelGradientInfo>],
) {
    compute_gradient_info_sb_u16_impl(src, stride, sb_width, sb_height, grad_info);
}

/// `av1_block_error_qm()` before its bit-depth shift: the weighted squared
/// error and the weighted squared coefficients, both summed over all of `coeff`.
///
/// As in libaom, the weight of coefficient `i` is `qmatrix[scan[i]]`.
pub(crate) fn block_error_qm(
    coeff: &[i32],
    dqcoeff: &[i32],
    qmatrix: &[u8],
    scan: &[i16],
) -> (i64, i64) {
    let sums = match coeff.len() {
        16 => block_error_qm_narrow::<16>(coeff, dqcoeff, qmatrix, scan),
        32 => block_error_qm_narrow::<32>(coeff, dqcoeff, qmatrix, scan),
        64 => block_error_qm_narrow::<64>(coeff, dqcoeff, qmatrix, scan),
        128 => block_error_qm_narrow::<128>(coeff, dqcoeff, qmatrix, scan),
        256 => block_error_qm_narrow::<256>(coeff, dqcoeff, qmatrix, scan),
        512 => block_error_qm_narrow::<512>(coeff, dqcoeff, qmatrix, scan),
        1024 => block_error_qm_narrow::<1024>(coeff, dqcoeff, qmatrix, scan),
        _ => None,
    };
    sums.unwrap_or_else(|| block_error_qm_wide(coeff, dqcoeff, qmatrix, scan))
}

/// `block_error_qm` of `LEN` coefficients with 32-bit weighted values, or `None`
/// if one does not fit. `LEN` is a power of two, so that masking a scan position
/// changes nothing and shows the compiler that it is in bounds.
fn block_error_qm_narrow<const LEN: usize>(
    coeff: &[i32],
    dqcoeff: &[i32],
    qmatrix: &[u8],
    scan: &[i16],
) -> Option<(i64, i64)> {
    const N: usize = 16;
    // Below this a weighted value fits 31 bits, and its square 62.
    const LIMIT: u32 = 1 << 23;
    const { assert!(LEN.is_power_of_two() && LEN >= N) };
    let qmatrix: &[u8; LEN] = qmatrix.try_into().ok()?;
    let (coeffs, _) = coeff.as_chunks::<N>();
    let (dqcoeffs, _) = dqcoeff.as_chunks::<N>();
    let (scans, _) = scan.as_chunks::<N>();
    let square = |v: u32, w: u32| {
        let v = u64::from(v.wrapping_mul(w));
        (v * v + (1 << (2 * AOM_QM_BITS - 1))) >> (2 * AOM_QM_BITS)
    };
    let mut error = 0u64;
    let mut sqcoeff = 0u64;
    for ((c, dq), s) in coeffs.iter().zip(dqcoeffs).zip(scans) {
        let weight = s.map(|pos| u32::from(qmatrix[pos as usize & (LEN - 1)]));
        let mut magnitudes = 0u32;
        for ((&c, &dq), &w) in c.iter().zip(dq).zip(&weight) {
            let abs_c = c.unsigned_abs();
            let abs_d = c.wrapping_sub(dq).unsigned_abs();
            magnitudes |= abs_c | abs_d;
            sqcoeff = sqcoeff.wrapping_add(square(abs_c, w));
            error = error.wrapping_add(square(abs_d, w));
        }
        if magnitudes >= LIMIT {
            return None;
        }
    }
    Some((error as i64, sqcoeff as i64))
}

/// `block_error_qm` in libaom's 64-bit arithmetic, for any coefficients.
#[cold]
fn block_error_qm_wide(coeff: &[i32], dqcoeff: &[i32], qmatrix: &[u8], scan: &[i16]) -> (i64, i64) {
    let weighted_square = |v: i32, weight: i64| {
        let v = i64::from(v).wrapping_mul(weight);
        v.wrapping_mul(v).wrapping_add(1 << (2 * AOM_QM_BITS - 1)) >> (2 * AOM_QM_BITS)
    };
    let mut error = 0i64;
    let mut sqcoeff = 0i64;
    for ((&c, &dq), &pos) in coeff.iter().zip(dqcoeff).zip(scan) {
        let weight = i64::from(qmatrix[pos as usize]);
        error = error.wrapping_add(weighted_square(c.wrapping_sub(dq), weight));
        sqcoeff = sqcoeff.wrapping_add(weighted_square(c, weight));
    }
    (error, sqcoeff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_error_qm_matches_the_wide_loop() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for n in [16usize, 32, 64, 128, 256, 512, 1024] {
            // The largest values lie on both sides of the 32-bit limit.
            for bits in [4u32, 12, 20, 22, 23, 24, 31, 32] {
                let mut value = || (next() as u32 as i32) >> (32 - bits);
                let coeff: Vec<i32> = (0..n).map(|_| value()).collect();
                let dqcoeff: Vec<i32> = (0..n)
                    .map(|i| if i % 3 == 0 { value() } else { 0 })
                    .collect();
                let qmatrix: Vec<u8> = (0..n).map(|_| next() as u8).collect();
                let mut scan: Vec<i16> = (0..n as i16).collect();
                for i in (1..n).rev() {
                    scan.swap(i, next() as usize % (i + 1));
                }
                assert_eq!(
                    block_error_qm(&coeff, &dqcoeff, &qmatrix, &scan),
                    block_error_qm_wide(&coeff, &dqcoeff, &qmatrix, &scan),
                    "n={n} bits={bits}"
                );
            }
        }
    }

    fn ref_hist_bin_idx(dx: i32, dy: i32) -> i8 {
        const THRESHOLDS: [i32; 31] = [
            -1_334_015, -441_798, -261_605, -183_158, -138_560, -109_331, -88_359, -72_303,
            -59_392, -48_579, -39_272, -30_982, -23_445, -16_400, -9_715, -3_194, 3_227, 9_748,
            16_433, 23_478, 31_015, 39_305, 48_611, 59_425, 72_336, 88_392, 109_364, 138_593,
            183_191, 261_638, 441_831,
        ];
        let ratio = (dy << 16) / dx;
        let mut lo = 0usize;
        let mut hi = 31usize;
        while lo < hi {
            let mid = (lo + hi) / 2;
            if ratio > THRESHOLDS[mid] {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo as i8
    }

    #[test]
    fn rtcd_env_cap_parsing_matches_libaom_semantics() {
        assert_eq!(parse_c_radix0("0"), 0);
        assert_eq!(parse_c_radix0("  0x80 "), 0x80);
        assert_eq!(parse_c_radix0("0X13f"), 0x13f);
        assert_eq!(parse_c_radix0("077"), 0o77);
        assert_eq!(parse_c_radix0("-1"), u64::MAX);
        assert_eq!(parse_c_radix0("+128xyz"), 128);
        assert_eq!(parse_c_radix0("invalid"), 0);

        // Default (unset or empty) allows SIMD.
        assert!(env_allows_cap_from(None, None, AOM_HAS_NEON));
        assert!(env_allows_cap_from(Some(""), Some(""), AOM_HAS_AVX2));

        // AOM_SIMD_CAPS_MASK=0 forces scalar on both architectures.
        assert!(!env_allows_cap_from(None, Some("0"), AOM_HAS_NEON));
        assert!(!env_allows_cap_from(None, Some("0x0"), AOM_HAS_AVX2));
        assert!(!env_allows_cap_from(None, Some("0x7f"), AOM_HAS_AVX2));
        assert!(env_allows_cap_from(None, Some("0xff"), AOM_HAS_AVX2));

        // AOM_SIMD_CAPS overrides AOM_SIMD_CAPS_MASK (e.g. SSE4.1 = 0x13f excludes AVX2).
        assert!(!env_allows_cap_from(
            Some("0x13f"),
            Some("0xff"),
            AOM_HAS_AVX2
        ));
        assert!(env_allows_cap_from(Some("0x80"), Some("0"), AOM_HAS_AVX2));
        assert!(!env_allows_cap_from(Some("0"), Some("1"), AOM_HAS_NEON));
        assert!(env_allows_cap_from(Some("1"), Some("0"), AOM_HAS_NEON));
    }

    #[test]
    fn forced_scalar_env_disables_simd_in_subprocess() {
        if std::env::var("FERRISMA_CHECK_FORCED_SCALAR")
            .ok()
            .as_deref()
            == Some("1")
        {
            #[cfg(target_arch = "aarch64")]
            assert!(
                !neon_enabled(),
                "AOM_SIMD_CAPS_MASK=0 must disable NEON fast path"
            );
            #[cfg(target_arch = "x86_64")]
            assert!(
                !avx2_enabled(),
                "AOM_SIMD_CAPS_MASK=0 must disable AVX2 fast path"
            );
            return;
        }
        let exe = std::env::current_exe().expect("current_exe");
        let status = std::process::Command::new(exe)
            .arg("--exact")
            .arg("fast_paths::tests::forced_scalar_env_disables_simd_in_subprocess")
            .env("FERRISMA_CHECK_FORCED_SCALAR", "1")
            .env("AOM_SIMD_CAPS_MASK", "0")
            .env_remove("AOM_SIMD_CAPS")
            .status()
            .expect("spawn forced-scalar test");
        assert!(status.success(), "forced-scalar subprocess check failed");
    }

    #[test]
    fn hist_bin_idx_matches_division_exhaustively_for_8bit_and_hbd_edges() {
        // Exhaustive over all 4,163,640 valid 8-bit Sobel (dx != 0, dy) pairs.
        for dx in -1020..=1020 {
            if dx == 0 {
                continue;
            }
            for dy in -1020..=1020 {
                let expected = ref_hist_bin_idx(dx, dy);
                assert_eq!(hist_bin_idx_u8(dx, dy), expected, "u8 dx={dx} dy={dy}");
                assert_eq!(hist_bin_idx_hbd(dx, dy), expected, "hbd dx={dx} dy={dy}");
            }
        }
        for dx in [
            -16380, -8191, -1021, -257, -3, -1, 1, 3, 257, 1021, 8191, 16380,
        ] {
            for dy in (-16380..=16380).step_by(37) {
                let expected = ref_hist_bin_idx(dx, dy);
                assert_eq!(hist_bin_idx_hbd(dx, dy), expected, "hbd dx={dx} dy={dy}");
            }
        }
    }
}
