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
//!   division `(dy << 16) / dx` with an exact, branch-free threshold count.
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
pub(crate) fn parse_c_radix0(s: &str) -> u64 {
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
// Superblock Sobel + HOG gradient computation (zero-division, branch-free)
// ============================================================================

/// Magnitudes of the negative bin thresholds of `get_hist_bin_idx` that have a
/// positive counterpart, which is `HOG_POSITIVE_BIAS - 1` more. The remaining
/// two are below.
const HOG_THRESHOLDS: [i32; 14] = [
    441_798, 261_605, 183_158, 138_560, 109_331, 88_359, 72_303, 59_392, 39_272, 30_982, 23_445,
    16_400, 9_715, 3_194,
];
const HOG_POSITIVE_BIAS: i32 = 34;
/// Its positive counterpart is one less than the bias says.
const HOG_UNEVEN_THRESHOLD: i32 = 48_579;
/// It has no positive counterpart.
const HOG_LOWEST_THRESHOLD: i32 = 1_334_015;

/// `get_hist_bin_idx(dx, dy)` of `N` pixels, for `dx != 0`.
///
/// The bin is the number of thresholds below `trunc((dy << 16) / dx)`. Instead
/// of the division, this counts the thresholds `t` with
/// `|dy| << 16 < t * |dx|`. All of them are compared, as a search mispredicts
/// most of its branches on a photo and the fixed work vectorizes.
///
/// 8-bit gradients (`|dx|, |dy| <= 1020`) keep the products in `i32`. `HBD`
/// takes gradients of any 16-bit samples (`<= 262140`), as the caller can turn
/// the range check of the input off: it splits the thresholds into the integer
/// part and two bytes of the fraction.
#[inline(always)]
fn hist_bins<const N: usize, const HBD: bool>(dx: &[i32; N], dy: &[i32; N]) -> [i32; N] {
    let width = dx.map(i32::abs);
    let height = dy.map(|dy| if HBD { dy.abs() } else { dy.abs() << 16 });
    // All ones for a negative ratio. `dy == 0` is in bin 16 either way.
    let negative: [i32; N] = core::array::from_fn(|i| (dx[i] ^ dy[i]) >> 31);
    let below = |i: usize, threshold: i32, bias: i32| {
        i32::from(if HBD {
            let low = (threshold & 0xff) * width[i] + bias - 1;
            let middle = (threshold >> 8 & 0xff) * width[i] + (low >> 8);
            height[i] <= (threshold >> 16) * width[i] + (middle >> 8)
        } else {
            height[i] < threshold * width[i] + bias
        })
    };
    let bias: [i32; N] = core::array::from_fn(|i| (HOG_POSITIVE_BIAS * width[i]) & !negative[i]);
    let mut count = [0; N];
    for threshold in HOG_THRESHOLDS {
        for i in 0..N {
            count[i] += below(i, threshold, bias[i]);
        }
    }
    for i in 0..N {
        count[i] += below(i, HOG_UNEVEN_THRESHOLD, bias[i] - (width[i] & !negative[i]));
        let lowest = below(i, HOG_LOWEST_THRESHOLD, 0);
        count[i] = if negative[i] != 0 {
            count[i] + lowest
        } else {
            31 - count[i]
        };
    }
    count
}

/// Gradients of the `N` pixels from `at + 1` on, of the row between `above` and
/// `below`.
#[inline(always)]
fn gradient_info<T: Copy + Into<i32>, const N: usize, const HBD: bool>(
    [above, row, below]: [&[T]; 3],
    at: usize,
    out: &mut [MaybeUninit<crate::av1::encoder::types::PixelLevelGradientInfo>],
) {
    let load = |row: &[T], at: usize| -> [i32; N] {
        let row = &row[at..at + N];
        core::array::from_fn(|i| row[i].into())
    };
    let (a0, a1, a2) = (load(above, at), load(above, at + 1), load(above, at + 2));
    let (r0, r2) = (load(row, at), load(row, at + 2));
    let (b0, b1, b2) = (load(below, at), load(below, at + 1), load(below, at + 2));
    let dx: [i32; N] =
        core::array::from_fn(|i| (a2[i] + 2 * r2[i] + b2[i]) - (a0[i] + 2 * r0[i] + b0[i]));
    let dy: [i32; N] =
        core::array::from_fn(|i| (b0[i] + 2 * b1[i] + b2[i]) - (a0[i] + 2 * a1[i] + a2[i]));
    let bins = hist_bins::<N, HBD>(&dx, &dy);
    for (i, out) in out[at + 1..at + 1 + N].iter_mut().enumerate() {
        out.write(crate::av1::encoder::types::PixelLevelGradientInfo {
            abs_dx_abs_dy_sum: (dx[i].abs() + dy[i].abs()) as u16,
            hist_bin_idx: if dx[i] != 0 { bins[i] as i8 } else { -1 },
            is_dx_zero: dx[i] == 0,
        });
    }
}

/// `N` is four vectors of the target, which is what the compiler schedules best.
#[inline(always)]
fn compute_gradient_info_sb_impl<T: Copy + Into<i32>, const N: usize, const HBD: bool>(
    src: &[T],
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
        let rows = [r - 1, r, r + 1].map(|r| &src[r * stride..r * stride + sb_width]);
        let out = &mut grad_info[r * sb_width..(r + 1) * sb_width];
        if inner_w < N {
            for at in 0..inner_w {
                gradient_info::<T, 1, HBD>(rows, at, out);
            }
            continue;
        }
        for at in (0..inner_w).step_by(N) {
            // The last block overlaps the one before it.
            gradient_info::<T, N, HBD>(rows, at.min(inner_w - N), out);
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
    compute_gradient_info_sb_impl::<u8, 32, false>(src, stride, sb_width, sb_height, grad_info);
}

pub(crate) fn compute_gradient_info_sb_u8(
    src: &[u8],
    stride: usize,
    sb_width: usize,
    sb_height: usize,
    grad_info: &mut [MaybeUninit<crate::av1::encoder::types::PixelLevelGradientInfo>],
) {
    compute_gradient_info_sb_impl::<u8, 16, false>(src, stride, sb_width, sb_height, grad_info);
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
    compute_gradient_info_sb_impl::<u16, 32, true>(src, stride, sb_width, sb_height, grad_info);
}

pub(crate) fn compute_gradient_info_sb_u16(
    src: &[u16],
    stride: usize,
    sb_width: usize,
    sb_height: usize,
    grad_info: &mut [MaybeUninit<crate::av1::encoder::types::PixelLevelGradientInfo>],
) {
    compute_gradient_info_sb_impl::<u16, 16, true>(src, stride, sb_width, sb_height, grad_info);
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

/// Safe NEON implementation of `aom_fdct4x4_neon` matching
/// `upstream/aom/aom_dsp/arm/fwd_txfm_neon.c` bit-for-bit across all 16-bit
/// inputs (including the 16-bit intermediate wrap on 10- and 12-bit residuals
/// reached from `av1_block_yrd` at high speeds, ADR-0041).
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
pub(crate) fn fdct4x4_neon(rows: [[i16; 4]; 4]) -> [i32; 16] {
    use core::arch::aarch64::*;

    const COSPI_8_64: i16 = 15137;
    const COSPI_16_64: i32 = 11585;
    const COSPI_24_64: i16 = 6270;
    const DCT_CONST_BITS: i32 = 14;

    #[inline]
    #[target_feature(enable = "neon")]
    fn load_row(row: [i16; 4]) -> int16x4_t {
        let b0 = row[0].to_ne_bytes();
        let b1 = row[1].to_ne_bytes();
        let b2 = row[2].to_ne_bytes();
        let b3 = row[3].to_ne_bytes();
        let bits = u64::from_ne_bytes([b0[0], b0[1], b1[0], b1[1], b2[0], b2[1], b3[0], b3[1]]);
        vreinterpret_s16_u64(vdup_n_u64(bits))
    }

    #[inline]
    #[target_feature(enable = "neon")]
    fn store_s16q_as_i32(v: int16x8_t, out: &mut [i32]) {
        let lo = vmovl_s16(vget_low_s16(v));
        let hi = vmovl_s16(vget_high_s16(v));
        out[0] = vgetq_lane_s32::<0>(lo);
        out[1] = vgetq_lane_s32::<1>(lo);
        out[2] = vgetq_lane_s32::<2>(lo);
        out[3] = vgetq_lane_s32::<3>(lo);
        out[4] = vgetq_lane_s32::<0>(hi);
        out[5] = vgetq_lane_s32::<1>(hi);
        out[6] = vgetq_lane_s32::<2>(hi);
        out[7] = vgetq_lane_s32::<3>(hi);
    }

    let mut input_0 = vshl_n_s16::<4>(load_row(rows[0]));
    let mut input_1 = vshl_n_s16::<4>(load_row(rows[1]));
    let mut input_2 = vshl_n_s16::<4>(load_row(rows[2]));
    let mut input_3 = vshl_n_s16::<4>(load_row(rows[3]));

    // Match upstream `aom_fdct4x4_helper`: if `input[0] != 0`, add 1 to lane 0.
    if rows[0][0] != 0 {
        let one = vreinterpret_s16_s64(vdup_n_s64(1));
        input_0 = vadd_s16(input_0, one);
    }

    for pass in 0..2 {
        let input_01 = vcombine_s16(input_0, input_1);
        let input_32 = vcombine_s16(input_3, input_2);

        let s_01 = vaddq_s16(input_01, input_32);
        let s_32 = vsubq_s16(input_01, input_32);

        let s_0 = vget_low_s16(s_01);
        let s_1 = vget_high_s16(s_01);
        let s_2 = vget_high_s16(s_32);
        let s_3 = vget_low_s16(s_32);

        let s_0_p_s_1 = vaddl_s16(s_0, s_1);
        let s_0_m_s_1 = vsubl_s16(s_0, s_1);
        let temp1 = vmulq_n_s32(s_0_p_s_1, COSPI_16_64);
        let temp2 = vmulq_n_s32(s_0_m_s_1, COSPI_16_64);

        let mut out_0 = vrshrn_n_s32::<DCT_CONST_BITS>(temp1);
        let mut out_2 = vrshrn_n_s32::<DCT_CONST_BITS>(temp2);

        let s_3_cospi_8_64 = vmull_n_s16(s_3, COSPI_8_64);
        let s_3_cospi_24_64 = vmull_n_s16(s_3, COSPI_24_64);

        let temp3 = vmlal_n_s16(s_3_cospi_8_64, s_2, COSPI_24_64);
        let temp4 = vmlsl_n_s16(s_3_cospi_24_64, s_2, COSPI_8_64);

        let mut out_1 = vrshrn_n_s32::<DCT_CONST_BITS>(temp3);
        let mut out_3 = vrshrn_n_s32::<DCT_CONST_BITS>(temp4);

        if pass == 0 {
            let t0 = vtrn1_s16(out_0, out_1);
            let t1 = vtrn2_s16(out_0, out_1);
            let t2 = vtrn1_s16(out_2, out_3);
            let t3 = vtrn2_s16(out_2, out_3);

            out_0 = vreinterpret_s16_s32(vtrn1_s32(
                vreinterpret_s32_s16(t0),
                vreinterpret_s32_s16(t2),
            ));
            out_1 = vreinterpret_s16_s32(vtrn1_s32(
                vreinterpret_s32_s16(t1),
                vreinterpret_s32_s16(t3),
            ));
            out_2 = vreinterpret_s16_s32(vtrn2_s32(
                vreinterpret_s32_s16(t0),
                vreinterpret_s32_s16(t2),
            ));
            out_3 = vreinterpret_s16_s32(vtrn2_s32(
                vreinterpret_s32_s16(t1),
                vreinterpret_s32_s16(t3),
            ));
        }

        input_0 = out_0;
        input_1 = out_1;
        input_2 = out_2;
        input_3 = out_3;
    }

    let one = vdupq_n_s16(1);
    let out_01 = vshrq_n_s16::<2>(vaddq_s16(vcombine_s16(input_0, input_1), one));
    let out_23 = vshrq_n_s16::<2>(vaddq_s16(vcombine_s16(input_2, input_3), one));
    let mut out = [0i32; 16];
    store_s16q_as_i32(out_01, &mut out[0..8]);
    store_s16q_as_i32(out_23, &mut out[8..16]);
    out
}

/// Safe SSE2 implementation of `aom_fdct4x4_sse2` matching
/// `upstream/aom/aom_dsp/x86/fwd_txfm_impl_sse2.h` (`DCT_HIGH_BIT_DEPTH == 0`)
/// bit-for-bit across all 16-bit inputs (including 16-bit wrap and `_mm_packs_epi32`
/// saturation on 10- and 12-bit residuals reached from `av1_block_yrd` at high
/// speeds, ADR-0041).
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse2")]
pub(crate) fn fdct4x4_sse2(rows: [[i16; 4]; 4]) -> [i32; 16] {
    use core::arch::x86_64::*;

    const COSPI_8_64: i16 = 15137;
    const COSPI_16_64: i16 = 11585;
    const COSPI_24_64: i16 = 6270;
    const DCT_CONST_BITS: i32 = 14;
    const DCT_CONST_ROUNDING: i32 = 1 << (DCT_CONST_BITS - 1);
    const DCT_CONST_ROUNDING2: i32 = DCT_CONST_ROUNDING + (DCT_CONST_ROUNDING << 1);
    const DCT_CONST_BITS2: i32 = DCT_CONST_BITS + 2;

    let k_cospi_a = _mm_setr_epi16(
        COSPI_16_64,
        COSPI_16_64,
        COSPI_16_64,
        COSPI_16_64,
        COSPI_16_64,
        -COSPI_16_64,
        COSPI_16_64,
        -COSPI_16_64,
    );
    let k_cospi_b = _mm_setr_epi16(
        COSPI_16_64,
        -COSPI_16_64,
        COSPI_16_64,
        -COSPI_16_64,
        COSPI_16_64,
        COSPI_16_64,
        COSPI_16_64,
        COSPI_16_64,
    );
    let k_cospi_c = _mm_setr_epi16(
        COSPI_8_64,
        COSPI_24_64,
        COSPI_8_64,
        COSPI_24_64,
        COSPI_24_64,
        -COSPI_8_64,
        COSPI_24_64,
        -COSPI_8_64,
    );
    let k_cospi_d = _mm_setr_epi16(
        COSPI_24_64,
        -COSPI_8_64,
        COSPI_24_64,
        -COSPI_8_64,
        COSPI_8_64,
        COSPI_24_64,
        COSPI_8_64,
        COSPI_24_64,
    );
    let k_cospi_e = _mm_setr_epi16(
        COSPI_16_64,
        COSPI_16_64,
        COSPI_16_64,
        COSPI_16_64,
        COSPI_16_64,
        COSPI_16_64,
        COSPI_16_64,
        COSPI_16_64,
    );
    let k_cospi_f = _mm_setr_epi16(
        COSPI_16_64,
        -COSPI_16_64,
        COSPI_16_64,
        -COSPI_16_64,
        COSPI_16_64,
        -COSPI_16_64,
        COSPI_16_64,
        -COSPI_16_64,
    );
    let k_cospi_g = _mm_setr_epi16(
        COSPI_8_64,
        COSPI_24_64,
        COSPI_8_64,
        COSPI_24_64,
        -COSPI_8_64,
        -COSPI_24_64,
        -COSPI_8_64,
        -COSPI_24_64,
    );
    let k_cospi_h = _mm_setr_epi16(
        COSPI_24_64,
        -COSPI_8_64,
        COSPI_24_64,
        -COSPI_8_64,
        -COSPI_24_64,
        COSPI_8_64,
        -COSPI_24_64,
        COSPI_8_64,
    );

    let k_dct_const_rounding = _mm_set1_epi32(DCT_CONST_ROUNDING);
    let k_dct_const_rounding2 = _mm_set1_epi32(DCT_CONST_ROUNDING2);
    let k_nonzero_bias_a = _mm_setr_epi16(0, 1, 1, 1, 1, 1, 1, 1);
    let k_nonzero_bias_b = _mm_setr_epi16(1, 0, 0, 0, 0, 0, 0, 0);

    let mut in0 = _mm_setr_epi16(
        rows[0][0], rows[0][1], rows[0][2], rows[0][3], rows[3][0], rows[3][1], rows[3][2],
        rows[3][3],
    );
    let mut in1 = _mm_setr_epi16(
        rows[1][0], rows[1][1], rows[1][2], rows[1][3], rows[2][0], rows[2][1], rows[2][2],
        rows[2][3],
    );

    in0 = _mm_slli_epi16::<4>(in0);
    in1 = _mm_slli_epi16::<4>(in1);
    {
        let mask = _mm_cmpeq_epi16(in0, k_nonzero_bias_a);
        in0 = _mm_add_epi16(in0, mask);
        in0 = _mm_add_epi16(in0, k_nonzero_bias_b);
    }

    // Stage 1 & 2: vertical DCTs.
    {
        let r0 = _mm_unpacklo_epi16(in0, in1);
        let r1 = _mm_unpackhi_epi16(in0, in1);
        let r2 = _mm_shuffle_epi32::<0xB4>(r0);
        let r3 = _mm_shuffle_epi32::<0xB4>(r1);

        let t0 = _mm_add_epi16(r2, r3);
        let t1 = _mm_sub_epi16(r2, r3);

        let u0 = _mm_madd_epi16(t0, k_cospi_a);
        let u2 = _mm_madd_epi16(t0, k_cospi_b);
        let u1 = _mm_madd_epi16(t1, k_cospi_c);
        let u3 = _mm_madd_epi16(t1, k_cospi_d);

        let w0 = _mm_srai_epi32::<DCT_CONST_BITS>(_mm_add_epi32(u0, k_dct_const_rounding));
        let w1 = _mm_srai_epi32::<DCT_CONST_BITS>(_mm_add_epi32(u1, k_dct_const_rounding));
        let w2 = _mm_srai_epi32::<DCT_CONST_BITS>(_mm_add_epi32(u2, k_dct_const_rounding));
        let w3 = _mm_srai_epi32::<DCT_CONST_BITS>(_mm_add_epi32(u3, k_dct_const_rounding));

        let x0 = _mm_packs_epi32(w0, w1);
        let x1 = _mm_packs_epi32(w2, w3);

        in0 = _mm_shuffle_epi32::<0xD8>(x0);
        in1 = _mm_shuffle_epi32::<0x8D>(x1);
    }

    // Stage 3 & 4: horizontal DCTs.
    {
        let t0 = _mm_add_epi16(in0, in1);
        let t1 = _mm_sub_epi16(in0, in1);

        let u0 = _mm_madd_epi16(t0, k_cospi_e);
        let u1 = _mm_madd_epi16(t0, k_cospi_f);
        let u2 = _mm_madd_epi16(t1, k_cospi_g);
        let u3 = _mm_madd_epi16(t1, k_cospi_h);

        let w0 = _mm_srai_epi32::<DCT_CONST_BITS2>(_mm_add_epi32(u0, k_dct_const_rounding2));
        let w1 = _mm_srai_epi32::<DCT_CONST_BITS2>(_mm_add_epi32(u1, k_dct_const_rounding2));
        let w2 = _mm_srai_epi32::<DCT_CONST_BITS2>(_mm_add_epi32(u2, k_dct_const_rounding2));
        let w3 = _mm_srai_epi32::<DCT_CONST_BITS2>(_mm_add_epi32(u3, k_dct_const_rounding2));

        in0 = _mm_packs_epi32(w0, w2);
        in1 = _mm_packs_epi32(w1, w3);
    }

    [
        _mm_extract_epi16::<0>(in0) as i16 as i32,
        _mm_extract_epi16::<1>(in0) as i16 as i32,
        _mm_extract_epi16::<2>(in0) as i16 as i32,
        _mm_extract_epi16::<3>(in0) as i16 as i32,
        _mm_extract_epi16::<4>(in0) as i16 as i32,
        _mm_extract_epi16::<5>(in0) as i16 as i32,
        _mm_extract_epi16::<6>(in0) as i16 as i32,
        _mm_extract_epi16::<7>(in0) as i16 as i32,
        _mm_extract_epi16::<0>(in1) as i16 as i32,
        _mm_extract_epi16::<1>(in1) as i16 as i32,
        _mm_extract_epi16::<2>(in1) as i16 as i32,
        _mm_extract_epi16::<3>(in1) as i16 as i32,
        _mm_extract_epi16::<4>(in1) as i16 as i32,
        _mm_extract_epi16::<5>(in1) as i16 as i32,
        _mm_extract_epi16::<6>(in1) as i16 as i32,
        _mm_extract_epi16::<7>(in1) as i16 as i32,
    ]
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
        // In 64 bits, as 16-bit samples have gradients beyond the source's range.
        let ratio = (i64::from(dy) << 16) / i64::from(dx);
        let mut lo = 0usize;
        let mut hi = 31usize;
        while lo < hi {
            let mid = (lo + hi) / 2;
            if ratio > i64::from(THRESHOLDS[mid]) {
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
        let hist_bin_idx_u8 = |dx, dy| hist_bins::<1, false>(&[dx], &[dy])[0] as i8;
        let hist_bin_idx_hbd = |dx, dy| hist_bins::<1, true>(&[dx], &[dy])[0] as i8;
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
        // Samples of 16 bits, which the encoder takes without its range check.
        for dx in [-262_140, -131_071, -33_001, 1, 40_000, 65_536, 262_139] {
            for dy in (-262_140..=262_140).step_by(61) {
                let expected = ref_hist_bin_idx(dx, dy);
                assert_eq!(hist_bin_idx_hbd(dx, dy), expected, "hbd dx={dx} dy={dy}");
            }
        }
        // Ratios around each threshold.
        for dx in [-262_140, -100_003, -4_097, 4_097, 100_003, 262_140] {
            for ratio in HOG_THRESHOLDS {
                for ratio in [-ratio, ratio + HOG_POSITIVE_BIAS] {
                    let near = (i64::from(ratio) * i64::from(dx) >> 16) as i32;
                    for dy in (near - 3..=near + 3).filter(|dy| dy.abs() <= 262_140) {
                        let expected = ref_hist_bin_idx(dx, dy);
                        assert_eq!(hist_bin_idx_hbd(dx, dy), expected, "hbd dx={dx} dy={dy}");
                    }
                }
            }
        }
    }
}
