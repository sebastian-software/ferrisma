//! The `Lanes` abstraction and its per-level implementations.
//!
//! A vector holds `SLOTS` RGBA pixels of four `f32` channels each. Methods
//! are `#[inline(always)]` and are only ever called from kernel bodies that
//! the `dispatch` module instantiates inside a `#[target_feature]` entry for
//! the same level, after runtime detection. That is the invariant every
//! `unsafe` block below relies on: the types `Neon` and `Avx2` are private
//! to this crate, and `dispatch` is the only module that names them.
//! Loads and stores take slices and check the length before touching memory.

#![allow(unsafe_code)]

use std::mem::MaybeUninit;

#[inline(always)]
fn write_uninit_array<T: Copy, const N: usize>(dst: &mut [MaybeUninit<T>], src: [T; N]) {
    let out = dst
        .first_chunk_mut::<N>()
        .expect("caller provides enough output slots");
    for (slot, val) in out.iter_mut().zip(src) {
        slot.write(val);
    }
}

pub(crate) trait Lanes {
    /// RGBA pixels per vector.
    const SLOTS: usize;
    /// Number of independent output pixels pipelined together in
    /// `horizontal_rgba` (`1` for Scalar, `4` for Neon, `2` for Avx2 and
    /// Avx512). Each pixel preserves its exact tap accumulation order.
    const HORIZONTAL_PIXELS: usize;
    /// Independent vector accumulators held live across taps in
    /// `vertical_rgba` (`4` for Scalar, `8` for Neon, `4` for Avx2, `2` for
    /// Avx512).
    const VERTICAL_UNROLL: usize;
    type V: Copy;
    fn zero() -> Self::V;
    /// Load `4 * SLOTS` values from the front of `values`.
    fn load(values: &[f32]) -> Self::V;
    /// Store `4 * SLOTS` values to the front of `values`.
    fn store(values: &mut [f32], vector: Self::V);
    fn splat(value: f32) -> Self::V;
    /// Slot `s` holds `weights[s]` in all four channels.
    fn slot_weights(weights: &[f32]) -> Self::V;
    /// `a + b`, per lane.
    fn add(a: Self::V, b: Self::V) -> Self::V;
    /// `a - b`, per lane.
    fn sub(a: Self::V, b: Self::V) -> Self::V;
    /// `a * b`, per lane.
    fn mul(a: Self::V, b: Self::V) -> Self::V;
    /// Per lane: `if a >= b { if_ge } else { if_lt }` (`NaN` selects `if_lt`).
    fn select_ge(a: Self::V, b: Self::V, if_ge: Self::V, if_lt: Self::V) -> Self::V;
    /// Keep channels 0..3 of every pixel from `rgb_from` and channel 3 from `alpha_from`.
    fn blend_alpha(rgb_from: Self::V, alpha_from: Self::V) -> Self::V;
    /// `a * b + acc`, fused, per lane.
    fn fma(acc: Self::V, a: Self::V, b: Self::V) -> Self::V;
    /// Sum of the slots, slot 0 first.
    fn reduce_slots(vector: Self::V) -> [f32; 4];
    /// `a * weights[LANE] + acc` for `LANE` in `0..4`, where `weights` holds
    /// four consecutive tap weights loaded with [`Self::load`]. Only called
    /// when `SLOTS == 1` (`Neon` uses `vfmaq_laneq_f32`).
    #[inline(always)]
    fn fma_lane<const LANE: usize>(acc: Self::V, a: Self::V, weights: Self::V) -> Self::V {
        let _ = (a, weights);
        acc
    }
}

/// `0.5_f64.next_down()`: for every `y >= 0.0` in `[0, 65535]`,
/// `trunc(y + HALF_DOWN)` equals `y.round() as u16` (half away from zero).
const HALF_DOWN: f64 = f64::from_bits(0x3FDF_FFFF_FFFF_FFFF);

/// Offset `0x3FF0_0000_0000_0000 - 0x3FE5_5555_5555_5555` used by
/// `LanesF64::frexp_log2` to split a positive normal `f64` into `(k, m)` with
/// `m in [2/3, 4/3)` (`|m - 1| <= 1/3`) and `x == m * 2^k` using only integer
/// bit ops.
const LOG2_SPLIT_OFF: u64 = 0x000A_AAAA_AAAA_AAAB;
/// IEEE-754 binary64 significand mask (low 52 bits).
const F64_MANT_MASK: u64 = 0x000F_FFFF_FFFF_FFFF;
/// IEEE-754 binary64 bit pattern for `1.0_f64`.
const F64_ONE_BITS: u64 = 0x3FF0_0000_0000_0000;
/// IEEE-754 binary64 bit pattern for `2^52` (`4503599627370496.0`), used to
/// convert a 12-bit unsigned biased exponent to `f64` via OR + subtract.
const F64_MAGIC_EXP_BITS: u64 = 0x4330_0000_0000_0000;
/// `2^52 + 1023.0`: subtracted from `f64::from_bits(e_biased | F64_MAGIC_EXP_BITS)`
/// to yield the exact unbiased exponent `k = e_biased - 1023` as `f64`.
const F64_MAGIC_EXP_BIAS: f64 = f64::from_bits(0x4330_0000_0000_03FF);

/// `f64` lane abstraction for high-precision SDR and HDR transfer kernels.
///
/// `Scalar` evaluates `mul_add` as `a * b + acc` so baseline x86-64 (SSE2
/// without hardware FMA) avoids out-of-line `libm::fma` calls; SIMD levels
/// use hardware FMA. Because `linear_to_srgb_u16`, `linear_to_pq_u16`, and
/// `linear_to_hlg_u16` refine every lane inside `HALF_CODE_LIMIT` with the
/// exact `f64` OETF, those quantizers are bit-identical to the `f64` oracle at
/// every ISA level. `srgb_to_linear`, `pq_eotf_unit`, `pq_oetf_unit_f64`,
/// `hlg_inverse_oetf`, and `pow_positive_f64` are bit-identical across all
/// SIMD levels (`Neon`, `Avx2`, `Avx512`).
pub(crate) trait LanesF64 {
    /// `f64` elements per vector (`1` Scalar, `2` Neon, `4` Avx2, `8` Avx512).
    const WIDTH: usize;
    type V: Copy;
    fn splat(value: f64) -> Self::V;
    /// Load `WIDTH` `f32` samples from the front of `values` and widen to `f64`.
    fn load_f32(values: &[f32]) -> Self::V;
    /// Load `WIDTH` `f64` samples from the front of `values`.
    fn load_f64(values: &[f64]) -> Self::V;
    /// Store `WIDTH` `f64` samples to the front of `values`.
    fn store_f64(values: &mut [f64], vector: Self::V);
    /// Round `WIDTH` non-negative `f64` values in `[0, 65535]` half away from
    /// zero to `u16` and store to the front of `values`. Returns a per-lane
    /// refinement bitmask where bit `i` is set iff lane `i` satisfies
    /// `|vector[i] - round(vector[i])| > limit[i]` (`0` means all lanes are
    /// final).
    fn store_u16_round_checked(values: &mut [u16], vector: Self::V, limit: Self::V) -> u8;
    fn add(a: Self::V, b: Self::V) -> Self::V;
    fn sub(a: Self::V, b: Self::V) -> Self::V;
    fn mul(a: Self::V, b: Self::V) -> Self::V;
    fn div(a: Self::V, b: Self::V) -> Self::V;
    /// `a * b + acc` per lane (separate mul+add on `Scalar`, hardware FMA on SIMD).
    fn mul_add(acc: Self::V, a: Self::V, b: Self::V) -> Self::V;
    /// Scalar counterpart of [`Self::mul_add`] for tails and mixed-range vectors,
    /// matching the level's vector arithmetic bit for bit (separate mul+add on
    /// `Scalar`, hardware `f64::mul_add` inside SIMD `#[target_feature]` entries).
    fn scalar_mul_add(acc: f64, a: f64, b: f64) -> f64;
    fn sqrt(a: Self::V) -> Self::V;
    fn abs(a: Self::V) -> Self::V;
    /// Per-lane maximum (`b` returned if `a` is `NaN`).
    fn max(a: Self::V, b: Self::V) -> Self::V;
    /// Per-lane minimum (`b` returned if `a` is `NaN`).
    fn min(a: Self::V, b: Self::V) -> Self::V;
    /// Magnitude of `mag` with the sign bit of `sign`.
    fn copysign(mag: Self::V, sign: Self::V) -> Self::V;
    /// Clamp each lane to `[0.0, 1.0]`, mapping `NaN` to `0.0`.
    fn clamp01(a: Self::V) -> Self::V;
    /// Per lane: `if a <= b { if_le } else { if_gt }`.
    fn select_le(a: Self::V, b: Self::V, if_le: Self::V, if_gt: Self::V) -> Self::V;
    /// `true` iff every lane satisfies `a <= b` (`false` if any lane is `> b` or `NaN`).
    fn all_le(a: Self::V, b: Self::V) -> bool;
    /// Split each positive normal `f64` lane into `(k, m)` where `k` is an
    /// integer exponent as `f64`, `m in [sqrt(0.5), sqrt(2))`, and `x == m * 2^k`.
    fn frexp_log2(x: Self::V) -> (Self::V, Self::V);
    /// Given `t = x + 3 * 2^51` with `round(x) = k in [-1022, 1023]`, return
    /// `2^k` as an exact power-of-two `f64` lane.
    fn exp2_scale(t: Self::V) -> Self::V;
}

/// Exact IEEE-754 `f32` lane abstraction for RGB-to-YUV and YUV-to-RGB
/// conversion matching `libavif`'s `avifImageRGBToYUV` and `avifImageYUVToRGB`
/// (`AVIF_REFORMAT_MODE_YUV_COEFFICIENTS`) bit for bit at every ISA level (separate `mul`/`add`, exact IEEE-754 `div`,
/// exact `floor(x + 0.5)`).
#[allow(clippy::type_complexity)]
// Only SIMD levels use some of the operations, and not every target has one.
#[cfg_attr(
    not(any(target_arch = "aarch64", target_arch = "x86_64")),
    allow(dead_code)
)]
pub(crate) trait LanesF32 {
    /// `f32` elements per vector (`1` Scalar, `4` Neon, `8` Avx2).
    const WIDTH: usize;
    type V: Copy;
    fn splat(value: f32) -> Self::V;
    fn add(a: Self::V, b: Self::V) -> Self::V;
    fn sub(a: Self::V, b: Self::V) -> Self::V;
    fn mul(a: Self::V, b: Self::V) -> Self::V;
    fn div(a: Self::V, b: Self::V) -> Self::V;
    /// Floor each lane, clamp to `[0.0, max_f]`, and store `WIDTH` `u8` samples.
    fn store_floor_clamped_u8(dst: &mut [MaybeUninit<u8>], v: Self::V, max_f: Self::V);
    /// Floor and clamp two adjacent `WIDTH`-lane vectors and store `2 * WIDTH` `u8` samples.
    fn store_floor_clamped_u8_x2(
        dst: &mut [MaybeUninit<u8>],
        lo: Self::V,
        hi: Self::V,
        max_f: Self::V,
    );
    /// Floor each lane, clamp to `[0.0, max_f]`, and store `WIDTH` `u16` samples.
    fn store_floor_clamped_u16(dst: &mut [MaybeUninit<u16>], v: Self::V, max_f: Self::V);
    /// Floor and clamp two adjacent `WIDTH`-lane vectors and store `2 * WIDTH` `u16` samples.
    fn store_floor_clamped_u16_x2(
        dst: &mut [MaybeUninit<u16>],
        lo: Self::V,
        hi: Self::V,
        max_f: Self::V,
    );
    /// Load `2 * WIDTH` packed RGB8 pixels (`6 * WIDTH` bytes) as two `(r, g, b)` triples.
    fn load_rgb_u8_x2(src: &[u8]) -> ((Self::V, Self::V, Self::V), (Self::V, Self::V, Self::V));
    /// Load `2 * WIDTH` packed RGBA8 pixels (`8 * WIDTH` bytes) as two `(r, g, b)` triples.
    fn load_rgba_u8_x2(src: &[u8]) -> ((Self::V, Self::V, Self::V), (Self::V, Self::V, Self::V));
    /// Load `2 * WIDTH` packed RGB16 pixels (`6 * WIDTH` `u16`s) as two `(r, g, b)` triples.
    fn load_rgb_u16_x2(src: &[u16]) -> ((Self::V, Self::V, Self::V), (Self::V, Self::V, Self::V));
    /// Load `2 * WIDTH` packed RGBA16 pixels (`8 * WIDTH` `u16`s) as two `(r, g, b)` triples.
    fn load_rgba_u16_x2(src: &[u16]) -> ((Self::V, Self::V, Self::V), (Self::V, Self::V, Self::V));
    /// Deinterleave `2 * WIDTH` contiguous lanes `[0..2*W]` into `(even, odd)`
    /// vectors (`[0, 2, 4, ...]` and `[1, 3, 5, ...]`).
    fn unzip_even_odd(lo: Self::V, hi: Self::V) -> (Self::V, Self::V);
    /// Lane-wise minimum of values that are never `NaN`.
    fn min(a: Self::V, b: Self::V) -> Self::V;
    /// Load `2 * WIDTH` planar `u8` samples as two adjacent vectors.
    fn load_u8_x2(src: &[u8]) -> (Self::V, Self::V);
    /// Load `2 * WIDTH` planar `u16` samples as two adjacent vectors.
    fn load_u16_x2(src: &[u16]) -> (Self::V, Self::V);
    /// Repeat every lane twice: `[0, 0, 1, 1, ...]` split into two vectors.
    /// With `WIDTH == 1` both results are the only lane.
    fn dup_lanes(v: Self::V) -> (Self::V, Self::V);
    /// [`LanesF32::store_floor_clamped_u8_x2`] into initialized samples.
    fn floor_clamp_u8_x2(out: &mut [u8], lo: Self::V, hi: Self::V, max_f: Self::V);
    /// [`LanesF32::store_floor_clamped_u16_x2`] into initialized samples.
    fn floor_clamp_u16_x2(out: &mut [u16], lo: Self::V, hi: Self::V, max_f: Self::V);
    /// Load `WIDTH` values from the front of `src`.
    fn load(src: &[f32]) -> Self::V;
    /// Lane-wise square root; negative lanes become `NaN`.
    fn sqrt(v: Self::V) -> Self::V;
    /// `a * b + acc`, per lane. `Scalar` rounds twice, the SIMD levels once.
    fn mul_add(acc: Self::V, a: Self::V, b: Self::V) -> Self::V;
    /// Per lane: `if a >= b { if_ge } else { if_lt }` (`NaN` selects `if_lt`).
    fn select_ge(a: Self::V, b: Self::V, if_ge: Self::V, if_lt: Self::V) -> Self::V;
}

/// Portable reference: one pixel per "vector".
pub(crate) struct Scalar;

impl Lanes for Scalar {
    const SLOTS: usize = 1;
    const HORIZONTAL_PIXELS: usize = 1;
    const VERTICAL_UNROLL: usize = 4;
    type V = [f32; 4];
    #[inline(always)]
    fn zero() -> [f32; 4] {
        [0.0; 4]
    }
    #[inline(always)]
    fn load(values: &[f32]) -> [f32; 4] {
        *values
            .first_chunk::<4>()
            .expect("caller provides four values")
    }
    #[inline(always)]
    fn store(values: &mut [f32], vector: [f32; 4]) {
        *values
            .first_chunk_mut::<4>()
            .expect("caller provides four values") = vector;
    }
    #[inline(always)]
    fn splat(value: f32) -> [f32; 4] {
        [value; 4]
    }
    #[inline(always)]
    fn slot_weights(weights: &[f32]) -> [f32; 4] {
        [weights[0]; 4]
    }
    #[inline(always)]
    fn add(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
        [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
    }
    #[inline(always)]
    fn sub(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
    }
    #[inline(always)]
    fn mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
        [a[0] * b[0], a[1] * b[1], a[2] * b[2], a[3] * b[3]]
    }
    #[inline(always)]
    fn select_ge(a: [f32; 4], b: [f32; 4], if_ge: [f32; 4], if_lt: [f32; 4]) -> [f32; 4] {
        [
            if a[0] >= b[0] { if_ge[0] } else { if_lt[0] },
            if a[1] >= b[1] { if_ge[1] } else { if_lt[1] },
            if a[2] >= b[2] { if_ge[2] } else { if_lt[2] },
            if a[3] >= b[3] { if_ge[3] } else { if_lt[3] },
        ]
    }
    #[inline(always)]
    fn blend_alpha(rgb_from: [f32; 4], alpha_from: [f32; 4]) -> [f32; 4] {
        [rgb_from[0], rgb_from[1], rgb_from[2], alpha_from[3]]
    }
    #[inline(always)]
    fn fma(acc: [f32; 4], a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
        [
            a[0].mul_add(b[0], acc[0]),
            a[1].mul_add(b[1], acc[1]),
            a[2].mul_add(b[2], acc[2]),
            a[3].mul_add(b[3], acc[3]),
        ]
    }
    #[inline(always)]
    fn reduce_slots(vector: [f32; 4]) -> [f32; 4] {
        vector
    }
}

impl LanesF64 for Scalar {
    const WIDTH: usize = 1;
    type V = f64;
    #[inline(always)]
    fn splat(value: f64) -> f64 {
        value
    }
    #[inline(always)]
    fn load_f32(values: &[f32]) -> f64 {
        f64::from(values[0])
    }
    #[inline(always)]
    fn load_f64(values: &[f64]) -> f64 {
        values[0]
    }
    #[inline(always)]
    fn store_f64(values: &mut [f64], vector: f64) {
        values[0] = vector;
    }
    #[inline(always)]
    fn store_u16_round_checked(values: &mut [u16], vector: f64, limit: f64) -> u8 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let code = (vector + HALF_DOWN) as u16;
        values[0] = code;
        u8::from((vector - f64::from(code)).abs() > limit)
    }
    #[inline(always)]
    fn add(a: f64, b: f64) -> f64 {
        a + b
    }
    #[inline(always)]
    fn sub(a: f64, b: f64) -> f64 {
        a - b
    }
    #[inline(always)]
    fn mul(a: f64, b: f64) -> f64 {
        a * b
    }
    #[inline(always)]
    fn div(a: f64, b: f64) -> f64 {
        a / b
    }
    #[inline(always)]
    fn mul_add(acc: f64, a: f64, b: f64) -> f64 {
        a * b + acc
    }
    #[inline(always)]
    fn scalar_mul_add(acc: f64, a: f64, b: f64) -> f64 {
        a * b + acc
    }
    #[inline(always)]
    fn sqrt(a: f64) -> f64 {
        a.sqrt()
    }
    #[inline(always)]
    fn abs(a: f64) -> f64 {
        a.abs()
    }
    #[inline(always)]
    fn max(a: f64, b: f64) -> f64 {
        a.max(b)
    }
    #[inline(always)]
    fn min(a: f64, b: f64) -> f64 {
        a.min(b)
    }
    #[inline(always)]
    fn copysign(mag: f64, sign: f64) -> f64 {
        mag.copysign(sign)
    }
    #[inline(always)]
    fn clamp01(a: f64) -> f64 {
        // `f64::max` maps NaN to 0.0, matching NEON `vmaxnmq_f64` and x86 `maxpd(a, 0.0)`.
        #[allow(clippy::manual_clamp)]
        {
            a.max(0.0).min(1.0)
        }
    }
    #[inline(always)]
    fn select_le(a: f64, b: f64, if_le: f64, if_gt: f64) -> f64 {
        if a <= b { if_le } else { if_gt }
    }
    #[inline(always)]
    fn all_le(a: f64, b: f64) -> bool {
        a <= b
    }
    #[inline(always)]
    fn frexp_log2(x: f64) -> (f64, f64) {
        let u = x.to_bits().wrapping_add(LOG2_SPLIT_OFF);
        let e_biased = u >> 52;
        let k = f64::from_bits(e_biased | F64_MAGIC_EXP_BITS) - F64_MAGIC_EXP_BIAS;
        let m_bits = ((u & F64_MANT_MASK) | F64_ONE_BITS).wrapping_sub(LOG2_SPLIT_OFF);
        (k, f64::from_bits(m_bits))
    }
    #[inline(always)]
    fn exp2_scale(t: f64) -> f64 {
        f64::from_bits(t.to_bits().wrapping_add(1023) << 52)
    }
}

impl LanesF32 for Scalar {
    const WIDTH: usize = 1;
    type V = f32;
    #[inline(always)]
    fn splat(value: f32) -> f32 {
        value
    }
    #[inline(always)]
    fn add(a: f32, b: f32) -> f32 {
        a + b
    }
    #[inline(always)]
    fn sub(a: f32, b: f32) -> f32 {
        a - b
    }
    #[inline(always)]
    fn mul(a: f32, b: f32) -> f32 {
        a * b
    }
    #[inline(always)]
    fn div(a: f32, b: f32) -> f32 {
        a / b
    }
    #[inline(always)]
    fn store_floor_clamped_u8(dst: &mut [MaybeUninit<u8>], v: f32, max_f: f32) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            dst[0].write(v.floor().clamp(0.0, max_f) as u8);
        }
    }
    #[inline(always)]
    fn store_floor_clamped_u8_x2(dst: &mut [MaybeUninit<u8>], lo: f32, hi: f32, max_f: f32) {
        Self::store_floor_clamped_u8(&mut dst[..1], lo, max_f);
        Self::store_floor_clamped_u8(&mut dst[1..2], hi, max_f);
    }
    #[inline(always)]
    fn store_floor_clamped_u16(dst: &mut [MaybeUninit<u16>], v: f32, max_f: f32) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            dst[0].write(v.floor().clamp(0.0, max_f) as u16);
        }
    }
    #[inline(always)]
    fn store_floor_clamped_u16_x2(dst: &mut [MaybeUninit<u16>], lo: f32, hi: f32, max_f: f32) {
        Self::store_floor_clamped_u16(&mut dst[..1], lo, max_f);
        Self::store_floor_clamped_u16(&mut dst[1..2], hi, max_f);
    }
    #[inline(always)]
    fn load_rgb_u8_x2(src: &[u8]) -> ((f32, f32, f32), (f32, f32, f32)) {
        (
            (f32::from(src[0]), f32::from(src[1]), f32::from(src[2])),
            (f32::from(src[3]), f32::from(src[4]), f32::from(src[5])),
        )
    }
    #[inline(always)]
    fn load_rgba_u8_x2(src: &[u8]) -> ((f32, f32, f32), (f32, f32, f32)) {
        (
            (f32::from(src[0]), f32::from(src[1]), f32::from(src[2])),
            (f32::from(src[4]), f32::from(src[5]), f32::from(src[6])),
        )
    }
    #[inline(always)]
    fn load_rgb_u16_x2(src: &[u16]) -> ((f32, f32, f32), (f32, f32, f32)) {
        (
            (f32::from(src[0]), f32::from(src[1]), f32::from(src[2])),
            (f32::from(src[3]), f32::from(src[4]), f32::from(src[5])),
        )
    }
    #[inline(always)]
    fn load_rgba_u16_x2(src: &[u16]) -> ((f32, f32, f32), (f32, f32, f32)) {
        (
            (f32::from(src[0]), f32::from(src[1]), f32::from(src[2])),
            (f32::from(src[4]), f32::from(src[5]), f32::from(src[6])),
        )
    }
    #[inline(always)]
    fn unzip_even_odd(lo: f32, hi: f32) -> (f32, f32) {
        (lo, hi)
    }
    #[inline(always)]
    fn min(a: f32, b: f32) -> f32 {
        a.min(b)
    }
    #[inline(always)]
    fn load_u8_x2(src: &[u8]) -> (f32, f32) {
        (f32::from(src[0]), f32::from(src[1]))
    }
    #[inline(always)]
    fn load_u16_x2(src: &[u16]) -> (f32, f32) {
        (f32::from(src[0]), f32::from(src[1]))
    }
    #[inline(always)]
    fn dup_lanes(v: f32) -> (f32, f32) {
        (v, v)
    }
    #[inline(always)]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn floor_clamp_u8_x2(out: &mut [u8], lo: f32, hi: f32, max_f: f32) {
        out[0] = lo.floor().clamp(0.0, max_f) as u8;
        out[1] = hi.floor().clamp(0.0, max_f) as u8;
    }
    #[inline(always)]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn floor_clamp_u16_x2(out: &mut [u16], lo: f32, hi: f32, max_f: f32) {
        out[0] = lo.floor().clamp(0.0, max_f) as u16;
        out[1] = hi.floor().clamp(0.0, max_f) as u16;
    }
    #[inline(always)]
    fn load(src: &[f32]) -> f32 {
        src[0]
    }
    #[inline(always)]
    fn sqrt(v: f32) -> f32 {
        v.sqrt()
    }
    #[inline(always)]
    fn mul_add(acc: f32, a: f32, b: f32) -> f32 {
        a * b + acc
    }
    #[inline(always)]
    fn select_ge(a: f32, b: f32, if_ge: f32, if_lt: f32) -> f32 {
        if a >= b { if_ge } else { if_lt }
    }
}

#[cfg(target_arch = "aarch64")]
pub(crate) use neon::Neon;

#[cfg(target_arch = "aarch64")]
mod neon {
    use super::{
        F64_MAGIC_EXP_BIAS, F64_MAGIC_EXP_BITS, F64_MANT_MASK, F64_ONE_BITS, LOG2_SPLIT_OFF, Lanes,
        LanesF32, LanesF64, write_uninit_array,
    };
    use std::arch::aarch64::{
        float32x4_t, float64x2_t, uint8x8_t, uint16x4_t, uint16x8_t, vabsq_f64, vaddq_f32,
        vaddq_f64, vaddq_u64, vandq_u64, vbslq_f32, vbslq_f64, vcgeq_f32, vcgtq_f64, vcleq_f64,
        vcombine_u16, vcvt_f64_f32, vcvtq_f32_u32, vcvtq_u32_f32, vcvtq_u64_f64, vdivq_f32,
        vdivq_f64, vdupq_n_f32, vdupq_n_f64, vdupq_n_u64, vfmaq_f32, vfmaq_f64, vfmaq_laneq_f32,
        vget_high_u16, vget_lane_u32, vget_lane_u64, vget_low_u16, vgetq_lane_f32, vgetq_lane_u64,
        vmaxnmq_f64, vminnmq_f32, vminnmq_f64, vminvq_u32, vmovl_u8, vmovl_u16, vmovn_u16,
        vmovn_u32, vmovn_u64, vmulq_f32, vmulq_f64, vorrq_u64, vreinterpret_u8_u16,
        vreinterpret_u32_u8, vreinterpret_u64_u32, vreinterpretq_f64_u64, vreinterpretq_u32_u64,
        vreinterpretq_u64_f64, vrndaq_f64, vsetq_lane_f32, vshlq_n_u64, vshrq_n_u64, vsqrtq_f32,
        vsqrtq_f64, vsubq_f32, vsubq_f64, vsubq_u64, vuzp1q_f32, vuzp2q_f32, vzip1q_f32,
        vzip2q_f32,
    };
    use std::mem::MaybeUninit;

    /// 128-bit Advanced SIMD, one pixel per vector. `horizontal_rgba`
    /// pipelines four independent output pixels using `vfmaq_laneq_f32` while
    /// keeping exact sequential tap order per pixel, so `horizontal_rgba`,
    /// `axpy`, and `vertical_rgba` are all bit-identical to `Scalar`.
    pub(crate) struct Neon;

    impl Lanes for Neon {
        const SLOTS: usize = 1;
        const HORIZONTAL_PIXELS: usize = 4;
        const VERTICAL_UNROLL: usize = 8;
        type V = float32x4_t;
        #[inline(always)]
        fn zero() -> float32x4_t {
            // SAFETY: only reached inside a `neon` target-feature entry
            // after detection (module invariant).
            unsafe { vdupq_n_f32(0.0) }
        }
        #[inline(always)]
        fn load(values: &[f32]) -> float32x4_t {
            // SAFETY: NEON is available (module invariant); `ferrisma_simd`
            // enforces the 4-element slice bound.
            unsafe { ferrisma_simd::neon::vld1q_f32(values) }
        }
        #[inline(always)]
        fn store(values: &mut [f32], vector: float32x4_t) {
            // SAFETY: NEON is available (module invariant); `ferrisma_simd`
            // enforces the 4-element slice bound.
            unsafe { ferrisma_simd::neon::vst1q_f32(values, vector) }
        }
        #[inline(always)]
        fn splat(value: f32) -> float32x4_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vdupq_n_f32(value) }
        }
        #[inline(always)]
        fn slot_weights(weights: &[f32]) -> float32x4_t {
            <Self as Lanes>::splat(weights[0])
        }
        #[inline(always)]
        fn add(a: float32x4_t, b: float32x4_t) -> float32x4_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vaddq_f32(a, b) }
        }
        #[inline(always)]
        fn sub(a: float32x4_t, b: float32x4_t) -> float32x4_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vsubq_f32(a, b) }
        }
        #[inline(always)]
        fn mul(a: float32x4_t, b: float32x4_t) -> float32x4_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vmulq_f32(a, b) }
        }
        #[inline(always)]
        fn select_ge(
            a: float32x4_t,
            b: float32x4_t,
            if_ge: float32x4_t,
            if_lt: float32x4_t,
        ) -> float32x4_t {
            // SAFETY: NEON is available (module invariant).
            let mask = unsafe { vcgeq_f32(a, b) };
            // SAFETY: NEON is available (module invariant).
            unsafe { vbslq_f32(mask, if_ge, if_lt) }
        }
        #[inline(always)]
        fn blend_alpha(rgb_from: float32x4_t, alpha_from: float32x4_t) -> float32x4_t {
            // SAFETY: NEON is available (module invariant).
            let alpha = unsafe { vgetq_lane_f32::<3>(alpha_from) };
            // SAFETY: NEON is available (module invariant).
            unsafe { vsetq_lane_f32::<3>(alpha, rgb_from) }
        }
        #[inline(always)]
        fn fma(acc: float32x4_t, a: float32x4_t, b: float32x4_t) -> float32x4_t {
            // SAFETY: NEON is available. `vfmaq_f32(acc, a, b)` is
            // `acc + a * b` with a single rounding.
            unsafe { vfmaq_f32(acc, a, b) }
        }
        #[inline(always)]
        fn reduce_slots(vector: float32x4_t) -> [f32; 4] {
            let mut out = [0.0; 4];
            Self::store(&mut out, vector);
            out
        }
        #[inline(always)]
        fn fma_lane<const LANE: usize>(
            acc: float32x4_t,
            a: float32x4_t,
            weights: float32x4_t,
        ) -> float32x4_t {
            match LANE {
                0 => {
                    // SAFETY: NEON is available (module invariant).
                    unsafe { vfmaq_laneq_f32::<0>(acc, a, weights) }
                }
                1 => {
                    // SAFETY: NEON is available (module invariant).
                    unsafe { vfmaq_laneq_f32::<1>(acc, a, weights) }
                }
                2 => {
                    // SAFETY: NEON is available (module invariant).
                    unsafe { vfmaq_laneq_f32::<2>(acc, a, weights) }
                }
                _ => {
                    // SAFETY: NEON is available (module invariant).
                    unsafe { vfmaq_laneq_f32::<3>(acc, a, weights) }
                }
            }
        }
    }

    impl LanesF64 for Neon {
        const WIDTH: usize = 2;
        type V = float64x2_t;
        #[inline(always)]
        fn splat(value: f64) -> float64x2_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vdupq_n_f64(value) }
        }
        #[inline(always)]
        fn load_f32(values: &[f32]) -> float64x2_t {
            // SAFETY: NEON is available (module invariant); `ferrisma_simd`
            // enforces the 2-element slice bound.
            let pair = unsafe { ferrisma_simd::neon::vld1_f32(values) };
            // SAFETY: NEON is available (module invariant).
            unsafe { vcvt_f64_f32(pair) }
        }
        #[inline(always)]
        fn load_f64(values: &[f64]) -> float64x2_t {
            // SAFETY: NEON is available (module invariant); `ferrisma_simd`
            // enforces the 2-element slice bound.
            unsafe { ferrisma_simd::neon::vld1q_f64(values) }
        }
        #[inline(always)]
        fn store_f64(values: &mut [f64], vector: float64x2_t) {
            // SAFETY: NEON is available (module invariant); `ferrisma_simd`
            // enforces the 2-element slice bound.
            unsafe { ferrisma_simd::neon::vst1q_f64(values, vector) }
        }
        #[inline(always)]
        fn store_u16_round_checked(
            values: &mut [u16],
            vector: float64x2_t,
            limit: float64x2_t,
        ) -> u8 {
            let out = values
                .first_chunk_mut::<2>()
                .expect("caller provides two values");
            // SAFETY: NEON is available; `vrndaq_f64` rounds half away from zero.
            let rounded = unsafe { vrndaq_f64(vector) };
            // SAFETY: NEON is available; inputs are non-negative and <= 65535.
            let ints = unsafe { vcvtq_u64_f64(rounded) };
            // SAFETY: NEON is available.
            let lane0 = unsafe { vgetq_lane_u64::<0>(ints) };
            // SAFETY: NEON is available.
            let lane1 = unsafe { vgetq_lane_u64::<1>(ints) };
            #[allow(clippy::cast_possible_truncation)]
            {
                out[0] = lane0 as u16;
                out[1] = lane1 as u16;
            }
            // SAFETY: NEON is available (module invariant).
            let delta = unsafe { vsubq_f64(vector, rounded) };
            let abs_delta = <Self as LanesF64>::abs(delta);
            // SAFETY: NEON is available (module invariant).
            let gt = unsafe { vcgtq_f64(abs_delta, limit) };
            // SAFETY: NEON is available; narrows each 64-bit mask lane to 32 bits.
            let narrowed = unsafe { vmovn_u64(gt) };
            // SAFETY: NEON is available (module invariant).
            let packed = unsafe { vreinterpret_u64_u32(narrowed) };
            // SAFETY: NEON is available; extracts both 32-bit lane masks in one move.
            let bits = unsafe { vget_lane_u64::<0>(packed) };
            #[allow(clippy::cast_possible_truncation)]
            {
                ((bits & 1) as u8) | (((bits >> 31) & 2) as u8)
            }
        }
        #[inline(always)]
        fn add(a: float64x2_t, b: float64x2_t) -> float64x2_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vaddq_f64(a, b) }
        }
        #[inline(always)]
        fn sub(a: float64x2_t, b: float64x2_t) -> float64x2_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vsubq_f64(a, b) }
        }
        #[inline(always)]
        fn mul(a: float64x2_t, b: float64x2_t) -> float64x2_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vmulq_f64(a, b) }
        }
        #[inline(always)]
        fn div(a: float64x2_t, b: float64x2_t) -> float64x2_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vdivq_f64(a, b) }
        }
        #[inline(always)]
        fn mul_add(acc: float64x2_t, a: float64x2_t, b: float64x2_t) -> float64x2_t {
            // SAFETY: NEON is available; `vfmaq_f64(acc, a, b)` is `acc + a * b`.
            unsafe { vfmaq_f64(acc, a, b) }
        }
        #[inline(always)]
        fn scalar_mul_add(acc: f64, a: f64, b: f64) -> f64 {
            a.mul_add(b, acc)
        }
        #[inline(always)]
        fn sqrt(a: float64x2_t) -> float64x2_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vsqrtq_f64(a) }
        }
        #[inline(always)]
        fn abs(a: float64x2_t) -> float64x2_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vabsq_f64(a) }
        }
        #[inline(always)]
        fn max(a: float64x2_t, b: float64x2_t) -> float64x2_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vmaxnmq_f64(a, b) }
        }
        #[inline(always)]
        fn min(a: float64x2_t, b: float64x2_t) -> float64x2_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vminnmq_f64(a, b) }
        }
        #[inline(always)]
        fn copysign(mag: float64x2_t, sign: float64x2_t) -> float64x2_t {
            // SAFETY: NEON is available (module invariant).
            let sign_mask = unsafe { vdupq_n_u64(0x8000_0000_0000_0000) };
            // SAFETY: NEON is available; selects sign bit from `sign`, rest from `mag`.
            unsafe { vbslq_f64(sign_mask, sign, mag) }
        }
        #[inline(always)]
        fn clamp01(a: float64x2_t) -> float64x2_t {
            let zero = <Self as LanesF64>::splat(0.0);
            let one = <Self as LanesF64>::splat(1.0);
            // SAFETY: NEON is available; `vmaxnmq_f64` matches `f64::max` on NaN.
            let lo = unsafe { vmaxnmq_f64(a, zero) };
            // SAFETY: NEON is available; `vminnmq_f64` matches `f64::min`.
            unsafe { vminnmq_f64(lo, one) }
        }
        #[inline(always)]
        fn select_le(
            a: float64x2_t,
            b: float64x2_t,
            if_le: float64x2_t,
            if_gt: float64x2_t,
        ) -> float64x2_t {
            // SAFETY: NEON is available (module invariant).
            let mask = unsafe { vcleq_f64(a, b) };
            // SAFETY: NEON is available (module invariant).
            unsafe { vbslq_f64(mask, if_le, if_gt) }
        }
        #[inline(always)]
        fn all_le(a: float64x2_t, b: float64x2_t) -> bool {
            // SAFETY: NEON is available (module invariant).
            let mask = unsafe { vcleq_f64(a, b) };
            // SAFETY: NEON is available (module invariant).
            let words = unsafe { vreinterpretq_u32_u64(mask) };
            // SAFETY: NEON is available (module invariant).
            let min = unsafe { vminvq_u32(words) };
            min != 0
        }
        #[inline(always)]
        fn frexp_log2(x: float64x2_t) -> (float64x2_t, float64x2_t) {
            // SAFETY: NEON is available (module invariant).
            let bits = unsafe { vreinterpretq_u64_f64(x) };
            // SAFETY: NEON is available (module invariant).
            let off = unsafe { vdupq_n_u64(LOG2_SPLIT_OFF) };
            // SAFETY: NEON is available (module invariant).
            let u = unsafe { vaddq_u64(bits, off) };
            // SAFETY: NEON is available (module invariant).
            let e_biased = unsafe { vshrq_n_u64::<52>(u) };
            // SAFETY: NEON is available (module invariant).
            let magic = unsafe { vdupq_n_u64(F64_MAGIC_EXP_BITS) };
            // SAFETY: NEON is available (module invariant).
            let k_bits = unsafe { vorrq_u64(e_biased, magic) };
            // SAFETY: NEON is available (module invariant).
            let k_biased = unsafe { vreinterpretq_f64_u64(k_bits) };
            let k =
                <Self as LanesF64>::sub(k_biased, <Self as LanesF64>::splat(F64_MAGIC_EXP_BIAS));
            // SAFETY: NEON is available (module invariant).
            let mant_mask = unsafe { vdupq_n_u64(F64_MANT_MASK) };
            // SAFETY: NEON is available (module invariant).
            let one_bits = unsafe { vdupq_n_u64(F64_ONE_BITS) };
            // SAFETY: NEON is available (module invariant).
            let masked = unsafe { vandq_u64(u, mant_mask) };
            // SAFETY: NEON is available (module invariant).
            let unit_bits = unsafe { vorrq_u64(masked, one_bits) };
            // SAFETY: NEON is available (module invariant).
            let m_bits = unsafe { vsubq_u64(unit_bits, off) };
            // SAFETY: NEON is available (module invariant).
            let m = unsafe { vreinterpretq_f64_u64(m_bits) };
            (k, m)
        }
        #[inline(always)]
        fn exp2_scale(t: float64x2_t) -> float64x2_t {
            // SAFETY: NEON is available (module invariant).
            let raw = unsafe { vreinterpretq_u64_f64(t) };
            // SAFETY: NEON is available (module invariant).
            let exp_bias = unsafe { vdupq_n_u64(1023) };
            // SAFETY: NEON is available (module invariant).
            let biased = unsafe { vaddq_u64(raw, exp_bias) };
            // SAFETY: NEON is available (module invariant).
            let shifted = unsafe { vshlq_n_u64::<52>(biased) };
            // SAFETY: NEON is available (module invariant).
            unsafe { vreinterpretq_f64_u64(shifted) }
        }
    }

    #[inline(always)]
    fn neon_u16x8_to_f32x4_pair(v: uint16x8_t) -> (float32x4_t, float32x4_t) {
        // SAFETY: NEON is available (module invariant).
        let lo16 = unsafe { vget_low_u16(v) };
        // SAFETY: NEON is available (module invariant).
        let hi16 = unsafe { vget_high_u16(v) };
        // SAFETY: NEON is available (module invariant).
        let lo32 = unsafe { vmovl_u16(lo16) };
        // SAFETY: NEON is available (module invariant).
        let hi32 = unsafe { vmovl_u16(hi16) };
        // SAFETY: NEON is available (module invariant).
        let lo = unsafe { vcvtq_f32_u32(lo32) };
        // SAFETY: NEON is available (module invariant).
        let hi = unsafe { vcvtq_f32_u32(hi32) };
        (lo, hi)
    }

    #[inline(always)]
    fn neon_u8x8_to_f32x4_pair(v: uint8x8_t) -> (float32x4_t, float32x4_t) {
        // SAFETY: NEON is available (module invariant).
        let wide = unsafe { vmovl_u8(v) };
        neon_u16x8_to_f32x4_pair(wide)
    }

    #[inline(always)]
    fn neon_floor_clamp_u16x4(v: float32x4_t, max_f: float32x4_t) -> uint16x4_t {
        // SAFETY: NEON is available (module invariant).
        let clamped = unsafe { vminnmq_f32(v, max_f) };
        // `max_f` is an integer of at most 65535, so clamping before the
        // truncation equals flooring first. The conversion saturates negative
        // lanes to 0, which is the lower clamp.
        // SAFETY: NEON is available (module invariant).
        let u32s = unsafe { vcvtq_u32_f32(clamped) };
        // SAFETY: NEON is available (module invariant).
        unsafe { vmovn_u32(u32s) }
    }

    #[inline(always)]
    fn neon_floor_clamp_u8x8(lo: float32x4_t, hi: float32x4_t, max_f: float32x4_t) -> [u8; 8] {
        let lo16 = neon_floor_clamp_u16x4(lo, max_f);
        let hi16 = neon_floor_clamp_u16x4(hi, max_f);
        // SAFETY: NEON is available (module invariant).
        let combined = unsafe { vcombine_u16(lo16, hi16) };
        // SAFETY: NEON is available (module invariant).
        let u8s = unsafe { vmovn_u16(combined) };
        let mut out = [0_u8; 8];
        // SAFETY: NEON is available; `[u8; 8]` satisfies the 8-byte slice bound.
        unsafe { ferrisma_simd::neon::vst1_u8(&mut out, u8s) };
        out
    }

    #[inline(always)]
    fn neon_floor_clamp_u16x8(lo: float32x4_t, hi: float32x4_t, max_f: float32x4_t) -> [u16; 8] {
        let lo16 = neon_floor_clamp_u16x4(lo, max_f);
        let hi16 = neon_floor_clamp_u16x4(hi, max_f);
        // SAFETY: NEON is available (module invariant).
        let combined = unsafe { vcombine_u16(lo16, hi16) };
        let mut out = [0_u16; 8];
        // SAFETY: NEON is available; `[u16; 8]` satisfies the 8-element slice bound.
        unsafe { ferrisma_simd::neon::vst1q_u16(&mut out, combined) };
        out
    }

    impl LanesF32 for Neon {
        const WIDTH: usize = 4;
        type V = float32x4_t;
        #[inline(always)]
        fn splat(value: f32) -> float32x4_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vdupq_n_f32(value) }
        }
        #[inline(always)]
        fn add(a: float32x4_t, b: float32x4_t) -> float32x4_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vaddq_f32(a, b) }
        }
        #[inline(always)]
        fn sub(a: float32x4_t, b: float32x4_t) -> float32x4_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vsubq_f32(a, b) }
        }
        #[inline(always)]
        fn mul(a: float32x4_t, b: float32x4_t) -> float32x4_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vmulq_f32(a, b) }
        }
        #[inline(always)]
        fn div(a: float32x4_t, b: float32x4_t) -> float32x4_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vdivq_f32(a, b) }
        }
        #[inline(always)]
        fn store_floor_clamped_u8(dst: &mut [MaybeUninit<u8>], v: float32x4_t, max_f: float32x4_t) {
            let u16s = neon_floor_clamp_u16x4(v, max_f);
            // SAFETY: NEON is available (module invariant).
            let pair16 = unsafe { vcombine_u16(u16s, u16s) };
            // SAFETY: NEON is available (module invariant).
            let u8s = unsafe { vmovn_u16(pair16) };
            // SAFETY: NEON is available (module invariant).
            let as_u32 = unsafe { vreinterpret_u32_u8(u8s) };
            // SAFETY: NEON is available (module invariant).
            let word = unsafe { vget_lane_u32::<0>(as_u32) };
            write_uninit_array(dst, word.to_ne_bytes());
        }
        #[inline(always)]
        fn store_floor_clamped_u8_x2(
            dst: &mut [MaybeUninit<u8>],
            lo: float32x4_t,
            hi: float32x4_t,
            max_f: float32x4_t,
        ) {
            write_uninit_array(dst, neon_floor_clamp_u8x8(lo, hi, max_f));
        }
        #[inline(always)]
        fn store_floor_clamped_u16(
            dst: &mut [MaybeUninit<u16>],
            v: float32x4_t,
            max_f: float32x4_t,
        ) {
            let u16s = neon_floor_clamp_u16x4(v, max_f);
            // SAFETY: NEON is available (module invariant).
            let bytes = unsafe { vreinterpret_u8_u16(u16s) };
            let mut tmp = [0_u16; 4];
            // SAFETY: NEON is available; `[u16; 4]` satisfies the 8-byte slice bound.
            unsafe { ferrisma_simd::neon::vst1_u8_bytes(&mut tmp, bytes) };
            write_uninit_array(dst, tmp);
        }
        #[inline(always)]
        fn store_floor_clamped_u16_x2(
            dst: &mut [MaybeUninit<u16>],
            lo: float32x4_t,
            hi: float32x4_t,
            max_f: float32x4_t,
        ) {
            write_uninit_array(dst, neon_floor_clamp_u16x8(lo, hi, max_f));
        }
        #[inline(always)]
        fn load_rgb_u8_x2(
            src: &[u8],
        ) -> (
            (float32x4_t, float32x4_t, float32x4_t),
            (float32x4_t, float32x4_t, float32x4_t),
        ) {
            // SAFETY: NEON is available; `ferrisma_simd` enforces the 24-byte slice bound.
            let rgb = unsafe { ferrisma_simd::neon::vld3_u8(src) };
            let (r0, r1) = neon_u8x8_to_f32x4_pair(rgb.0);
            let (g0, g1) = neon_u8x8_to_f32x4_pair(rgb.1);
            let (b0, b1) = neon_u8x8_to_f32x4_pair(rgb.2);
            ((r0, g0, b0), (r1, g1, b1))
        }
        #[inline(always)]
        fn load_rgba_u8_x2(
            src: &[u8],
        ) -> (
            (float32x4_t, float32x4_t, float32x4_t),
            (float32x4_t, float32x4_t, float32x4_t),
        ) {
            // SAFETY: NEON is available; `ferrisma_simd` enforces the 32-byte slice bound.
            let rgba = unsafe { ferrisma_simd::neon::vld4_u8(src) };
            let (r0, r1) = neon_u8x8_to_f32x4_pair(rgba.0);
            let (g0, g1) = neon_u8x8_to_f32x4_pair(rgba.1);
            let (b0, b1) = neon_u8x8_to_f32x4_pair(rgba.2);
            ((r0, g0, b0), (r1, g1, b1))
        }
        #[inline(always)]
        fn load_rgb_u16_x2(
            src: &[u16],
        ) -> (
            (float32x4_t, float32x4_t, float32x4_t),
            (float32x4_t, float32x4_t, float32x4_t),
        ) {
            let chunk = src
                .first_chunk::<24>()
                .expect("caller provides 8 RGB16 pixels");
            let r = [
                chunk[0], chunk[3], chunk[6], chunk[9], chunk[12], chunk[15], chunk[18], chunk[21],
            ];
            let g = [
                chunk[1], chunk[4], chunk[7], chunk[10], chunk[13], chunk[16], chunk[19], chunk[22],
            ];
            let b = [
                chunk[2], chunk[5], chunk[8], chunk[11], chunk[14], chunk[17], chunk[20], chunk[23],
            ];
            // SAFETY: NEON is available; `[u16; 8]` satisfies the 8-element slice bound.
            let rv = unsafe { ferrisma_simd::neon::vld1q_u16(&r) };
            // SAFETY: NEON is available; `[u16; 8]` satisfies the 8-element slice bound.
            let gv = unsafe { ferrisma_simd::neon::vld1q_u16(&g) };
            // SAFETY: NEON is available; `[u16; 8]` satisfies the 8-element slice bound.
            let bv = unsafe { ferrisma_simd::neon::vld1q_u16(&b) };
            let (r0, r1) = neon_u16x8_to_f32x4_pair(rv);
            let (g0, g1) = neon_u16x8_to_f32x4_pair(gv);
            let (b0, b1) = neon_u16x8_to_f32x4_pair(bv);
            ((r0, g0, b0), (r1, g1, b1))
        }
        #[inline(always)]
        fn load_rgba_u16_x2(
            src: &[u16],
        ) -> (
            (float32x4_t, float32x4_t, float32x4_t),
            (float32x4_t, float32x4_t, float32x4_t),
        ) {
            // SAFETY: NEON is available; `ferrisma_simd` enforces the 32-element slice bound.
            let rgba = unsafe { ferrisma_simd::neon::vld4q_u16(src) };
            let (r0, r1) = neon_u16x8_to_f32x4_pair(rgba.0);
            let (g0, g1) = neon_u16x8_to_f32x4_pair(rgba.1);
            let (b0, b1) = neon_u16x8_to_f32x4_pair(rgba.2);
            ((r0, g0, b0), (r1, g1, b1))
        }
        #[inline(always)]
        fn unzip_even_odd(lo: float32x4_t, hi: float32x4_t) -> (float32x4_t, float32x4_t) {
            // SAFETY: NEON is available (module invariant).
            let even = unsafe { vuzp1q_f32(lo, hi) };
            // SAFETY: NEON is available (module invariant).
            let odd = unsafe { vuzp2q_f32(lo, hi) };
            (even, odd)
        }
        #[inline(always)]
        fn min(a: float32x4_t, b: float32x4_t) -> float32x4_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vminnmq_f32(a, b) }
        }
        #[inline(always)]
        fn load_u8_x2(src: &[u8]) -> (float32x4_t, float32x4_t) {
            // SAFETY: NEON is available; `ferrisma_simd` enforces the 8-byte slice bound.
            neon_u8x8_to_f32x4_pair(unsafe { ferrisma_simd::neon::vld1_u8(src) })
        }
        #[inline(always)]
        fn load_u16_x2(src: &[u16]) -> (float32x4_t, float32x4_t) {
            // SAFETY: NEON is available; `ferrisma_simd` enforces the 8-element slice bound.
            neon_u16x8_to_f32x4_pair(unsafe { ferrisma_simd::neon::vld1q_u16(src) })
        }
        #[inline(always)]
        fn dup_lanes(v: float32x4_t) -> (float32x4_t, float32x4_t) {
            // SAFETY: NEON is available (module invariant).
            let lo = unsafe { vzip1q_f32(v, v) };
            // SAFETY: NEON is available (module invariant).
            let hi = unsafe { vzip2q_f32(v, v) };
            (lo, hi)
        }
        #[inline(always)]
        fn floor_clamp_u8_x2(out: &mut [u8], lo: float32x4_t, hi: float32x4_t, max_f: float32x4_t) {
            out[..8].copy_from_slice(&neon_floor_clamp_u8x8(lo, hi, max_f));
        }
        #[inline(always)]
        fn floor_clamp_u16_x2(
            out: &mut [u16],
            lo: float32x4_t,
            hi: float32x4_t,
            max_f: float32x4_t,
        ) {
            out[..8].copy_from_slice(&neon_floor_clamp_u16x8(lo, hi, max_f));
        }
        #[inline(always)]
        fn load(src: &[f32]) -> float32x4_t {
            <Self as Lanes>::load(src)
        }
        #[inline(always)]
        fn sqrt(v: float32x4_t) -> float32x4_t {
            // SAFETY: NEON is available (module invariant).
            unsafe { vsqrtq_f32(v) }
        }
        #[inline(always)]
        fn mul_add(acc: float32x4_t, a: float32x4_t, b: float32x4_t) -> float32x4_t {
            <Self as Lanes>::fma(acc, a, b)
        }
        #[inline(always)]
        fn select_ge(
            a: float32x4_t,
            b: float32x4_t,
            if_ge: float32x4_t,
            if_lt: float32x4_t,
        ) -> float32x4_t {
            <Self as Lanes>::select_ge(a, b, if_ge, if_lt)
        }
    }
}

#[cfg(target_arch = "x86_64")]
pub(crate) use avx2::Avx2;

#[cfg(target_arch = "x86_64")]
mod avx2 {
    use super::{
        F64_MAGIC_EXP_BIAS, F64_MAGIC_EXP_BITS, F64_MANT_MASK, F64_ONE_BITS, HALF_DOWN,
        LOG2_SPLIT_OFF, Lanes, LanesF32, LanesF64, write_uninit_array,
    };
    use std::arch::x86_64::{
        __m128i, __m256, __m256d, __m256i, _CMP_GE_OQ, _CMP_GT_OQ, _CMP_LE_OQ, _mm_add_ps,
        _mm_cvtsi128_si64, _mm_packus_epi16, _mm_packus_epi32, _mm_set1_ps, _mm_setr_epi8,
        _mm_setzero_si128, _mm_shuffle_epi8, _mm_unpackhi_epi8, _mm_unpacklo_epi8,
        _mm256_add_epi64, _mm256_add_pd, _mm256_add_ps, _mm256_and_pd, _mm256_and_si256,
        _mm256_andnot_pd, _mm256_blend_ps, _mm256_blendv_pd, _mm256_blendv_ps, _mm256_castpd_si256,
        _mm256_castps_si256, _mm256_castps256_ps128, _mm256_castsi256_pd, _mm256_castsi256_ps,
        _mm256_castsi256_si128, _mm256_cmp_pd, _mm256_cmp_ps, _mm256_cvtepi32_pd,
        _mm256_cvtepi32_ps, _mm256_cvtepu16_epi32, _mm256_cvtps_pd, _mm256_cvttpd_epi32,
        _mm256_cvttps_epi32, _mm256_div_pd, _mm256_div_ps, _mm256_extractf128_ps, _mm256_fmadd_pd,
        _mm256_fmadd_ps, _mm256_max_pd, _mm256_max_ps, _mm256_min_pd, _mm256_min_ps,
        _mm256_movemask_pd, _mm256_mul_pd, _mm256_mul_ps, _mm256_or_pd, _mm256_or_si256,
        _mm256_packus_epi32, _mm256_permute2f128_ps, _mm256_permute4x64_epi64, _mm256_set_m128,
        _mm256_set_m128i, _mm256_set1_epi32, _mm256_set1_epi64x, _mm256_set1_pd, _mm256_set1_ps,
        _mm256_setzero_pd, _mm256_setzero_ps, _mm256_shuffle_ps, _mm256_slli_epi64, _mm256_sqrt_pd,
        _mm256_sqrt_ps, _mm256_srli_epi32, _mm256_srli_epi64, _mm256_sub_epi64, _mm256_sub_pd,
        _mm256_sub_ps, _mm256_unpackhi_ps, _mm256_unpacklo_ps,
    };
    use std::mem::MaybeUninit;

    /// 256-bit AVX2 with FMA, two pixels per vector: even taps accumulate in
    /// the low half and odd taps in the high half, then the two halves add.
    /// `horizontal_rgba` pipelines two independent output pixels while keeping
    /// the exact two-slot per-pixel accumulation order.
    pub(crate) struct Avx2;

    impl Lanes for Avx2 {
        const SLOTS: usize = 2;
        const HORIZONTAL_PIXELS: usize = 2;
        const VERTICAL_UNROLL: usize = 4;
        type V = __m256;
        #[inline(always)]
        fn zero() -> __m256 {
            // SAFETY: only reached inside an `avx2,fma` target-feature
            // entry after detection (module invariant).
            unsafe { _mm256_setzero_ps() }
        }
        #[inline(always)]
        fn load(values: &[f32]) -> __m256 {
            // SAFETY: AVX is available (module invariant); `ferrisma_simd`
            // enforces the 32-byte slice bound.
            unsafe { ferrisma_simd::x86::loadu_ps256(values) }
        }
        #[inline(always)]
        fn store(values: &mut [f32], vector: __m256) {
            // SAFETY: AVX is available (module invariant); `ferrisma_simd`
            // enforces the 32-byte slice bound.
            unsafe { ferrisma_simd::x86::storeu_ps256(values, vector) }
        }
        #[inline(always)]
        fn splat(value: f32) -> __m256 {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_set1_ps(value) }
        }
        #[inline(always)]
        fn slot_weights(weights: &[f32]) -> __m256 {
            let (low, high) = (weights[0], weights[1]);
            // SAFETY: AVX is available (module invariant).
            let low = unsafe { _mm_set1_ps(low) };
            // SAFETY: as above.
            let high = unsafe { _mm_set1_ps(high) };
            // SAFETY: as above; the first argument is the upper half.
            unsafe { _mm256_set_m128(high, low) }
        }
        #[inline(always)]
        fn add(a: __m256, b: __m256) -> __m256 {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_add_ps(a, b) }
        }
        #[inline(always)]
        fn sub(a: __m256, b: __m256) -> __m256 {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_sub_ps(a, b) }
        }
        #[inline(always)]
        fn mul(a: __m256, b: __m256) -> __m256 {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_mul_ps(a, b) }
        }
        #[inline(always)]
        fn select_ge(a: __m256, b: __m256, if_ge: __m256, if_lt: __m256) -> __m256 {
            // SAFETY: AVX is available (module invariant).
            let mask = unsafe { _mm256_cmp_ps::<_CMP_GE_OQ>(a, b) };
            // SAFETY: AVX is available; selects `if_ge` where mask sign bit is 1.
            unsafe { _mm256_blendv_ps(if_lt, if_ge, mask) }
        }
        #[inline(always)]
        fn blend_alpha(rgb_from: __m256, alpha_from: __m256) -> __m256 {
            // SAFETY: AVX is available; `0x88` selects lanes 3 and 7 from `alpha_from`.
            unsafe { _mm256_blend_ps::<0x88>(rgb_from, alpha_from) }
        }
        #[inline(always)]
        fn fma(acc: __m256, a: __m256, b: __m256) -> __m256 {
            // SAFETY: FMA is available (module invariant).
            unsafe { _mm256_fmadd_ps(a, b, acc) }
        }
        #[inline(always)]
        fn reduce_slots(vector: __m256) -> [f32; 4] {
            // SAFETY: AVX is available (module invariant).
            let low = unsafe { _mm256_castps256_ps128(vector) };
            // SAFETY: as above.
            let high = unsafe { _mm256_extractf128_ps::<1>(vector) };
            // SAFETY: as above.
            let sum = unsafe { _mm_add_ps(low, high) };
            let mut out = [0.0; 4];
            // SAFETY: SSE is available (module invariant); `[f32; 4]` is 16 writable bytes.
            unsafe { ferrisma_simd::x86::array::storeu_ps(&mut out, sum) };
            out
        }
    }

    impl LanesF64 for Avx2 {
        const WIDTH: usize = 4;
        type V = __m256d;
        #[inline(always)]
        fn splat(value: f64) -> __m256d {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_set1_pd(value) }
        }
        #[inline(always)]
        fn load_f32(values: &[f32]) -> __m256d {
            // SAFETY: SSE is available (module invariant); `ferrisma_simd`
            // enforces the 16-byte slice bound.
            let quad = unsafe { ferrisma_simd::x86::loadu_ps(values) };
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_cvtps_pd(quad) }
        }
        #[inline(always)]
        fn load_f64(values: &[f64]) -> __m256d {
            // SAFETY: AVX is available (module invariant); `ferrisma_simd`
            // enforces the 32-byte slice bound.
            unsafe { ferrisma_simd::x86::loadu_pd256(values) }
        }
        #[inline(always)]
        fn store_f64(values: &mut [f64], vector: __m256d) {
            // SAFETY: AVX is available (module invariant); `ferrisma_simd`
            // enforces the 32-byte slice bound.
            unsafe { ferrisma_simd::x86::storeu_pd256(values, vector) }
        }
        #[inline(always)]
        fn store_u16_round_checked(values: &mut [u16], vector: __m256d, limit: __m256d) -> u8 {
            let out = values
                .first_chunk_mut::<4>()
                .expect("caller provides four values");
            let half = <Self as LanesF64>::splat(HALF_DOWN);
            // SAFETY: AVX is available (module invariant).
            let shifted = unsafe { _mm256_add_pd(vector, half) };
            // SAFETY: AVX is available; values are in `[0, 65535.5]`.
            let ints = unsafe { _mm256_cvttpd_epi32(shifted) };
            // SAFETY: SSE4.1 is implied by AVX2 (module invariant).
            let packed = unsafe { _mm_packus_epi32(ints, ints) };
            // SAFETY: SSE2 is available (module invariant).
            let bits = unsafe { _mm_cvtsi128_si64(packed) }.cast_unsigned();
            #[allow(clippy::cast_possible_truncation)]
            {
                out[0] = bits as u16;
                out[1] = (bits >> 16) as u16;
                out[2] = (bits >> 32) as u16;
                out[3] = (bits >> 48) as u16;
            }
            // SAFETY: AVX is available (module invariant).
            let rounded = unsafe { _mm256_cvtepi32_pd(ints) };
            // SAFETY: AVX is available (module invariant).
            let delta = unsafe { _mm256_sub_pd(vector, rounded) };
            let abs_delta = <Self as LanesF64>::abs(delta);
            // SAFETY: AVX is available (module invariant).
            let gt = unsafe { _mm256_cmp_pd::<_CMP_GT_OQ>(abs_delta, limit) };
            // SAFETY: AVX is available; returns a 4-bit mask in `0..=15`.
            let mask = unsafe { _mm256_movemask_pd(gt) };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                mask as u8
            }
        }
        #[inline(always)]
        fn add(a: __m256d, b: __m256d) -> __m256d {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_add_pd(a, b) }
        }
        #[inline(always)]
        fn sub(a: __m256d, b: __m256d) -> __m256d {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_sub_pd(a, b) }
        }
        #[inline(always)]
        fn mul(a: __m256d, b: __m256d) -> __m256d {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_mul_pd(a, b) }
        }
        #[inline(always)]
        fn div(a: __m256d, b: __m256d) -> __m256d {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_div_pd(a, b) }
        }
        #[inline(always)]
        fn mul_add(acc: __m256d, a: __m256d, b: __m256d) -> __m256d {
            // SAFETY: FMA is available (module invariant).
            unsafe { _mm256_fmadd_pd(a, b, acc) }
        }
        #[inline(always)]
        fn scalar_mul_add(acc: f64, a: f64, b: f64) -> f64 {
            a.mul_add(b, acc)
        }
        #[inline(always)]
        fn sqrt(a: __m256d) -> __m256d {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_sqrt_pd(a) }
        }
        #[inline(always)]
        fn abs(a: __m256d) -> __m256d {
            let sign_mask = <Self as LanesF64>::splat(-0.0);
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_andnot_pd(sign_mask, a) }
        }
        #[inline(always)]
        fn max(a: __m256d, b: __m256d) -> __m256d {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_max_pd(a, b) }
        }
        #[inline(always)]
        fn min(a: __m256d, b: __m256d) -> __m256d {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_min_pd(a, b) }
        }
        #[inline(always)]
        fn copysign(mag: __m256d, sign: __m256d) -> __m256d {
            let sign_mask = <Self as LanesF64>::splat(-0.0);
            // SAFETY: AVX is available (module invariant).
            let sign_bit = unsafe { _mm256_and_pd(sign, sign_mask) };
            // SAFETY: AVX is available (module invariant).
            let cleared = unsafe { _mm256_andnot_pd(sign_mask, mag) };
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_or_pd(cleared, sign_bit) }
        }
        #[inline(always)]
        fn clamp01(a: __m256d) -> __m256d {
            // SAFETY: AVX is available (module invariant).
            let zero = unsafe { _mm256_setzero_pd() };
            let one = <Self as LanesF64>::splat(1.0);
            // SAFETY: AVX is available; `maxpd(a, 0.0)` returns `0.0` on NaN.
            let lo = unsafe { _mm256_max_pd(a, zero) };
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_min_pd(lo, one) }
        }
        #[inline(always)]
        fn select_le(a: __m256d, b: __m256d, if_le: __m256d, if_gt: __m256d) -> __m256d {
            // SAFETY: AVX is available (module invariant).
            let mask = unsafe { _mm256_cmp_pd::<_CMP_LE_OQ>(a, b) };
            // SAFETY: AVX is available; selects `if_le` where mask sign bit is 1.
            unsafe { _mm256_blendv_pd(if_gt, if_le, mask) }
        }
        #[inline(always)]
        fn all_le(a: __m256d, b: __m256d) -> bool {
            // SAFETY: AVX is available (module invariant).
            let mask = unsafe { _mm256_cmp_pd::<_CMP_LE_OQ>(a, b) };
            // SAFETY: AVX is available (module invariant).
            let bits = unsafe { _mm256_movemask_pd(mask) };
            bits == 0b1111
        }
        #[inline(always)]
        fn frexp_log2(x: __m256d) -> (__m256d, __m256d) {
            // SAFETY: AVX is available (module invariant).
            let bits = unsafe { _mm256_castpd_si256(x) };
            // SAFETY: AVX is available (module invariant).
            let off = unsafe { _mm256_set1_epi64x(LOG2_SPLIT_OFF.cast_signed()) };
            // SAFETY: AVX2 is available (module invariant).
            let u = unsafe { _mm256_add_epi64(bits, off) };
            // SAFETY: AVX2 is available (module invariant).
            let e_biased = unsafe { _mm256_srli_epi64::<52>(u) };
            // SAFETY: AVX is available (module invariant).
            let magic = unsafe { _mm256_set1_epi64x(F64_MAGIC_EXP_BITS.cast_signed()) };
            // SAFETY: AVX2 is available (module invariant).
            let k_bits = unsafe { _mm256_or_si256(e_biased, magic) };
            // SAFETY: AVX is available (module invariant).
            let k_biased = unsafe { _mm256_castsi256_pd(k_bits) };
            let k =
                <Self as LanesF64>::sub(k_biased, <Self as LanesF64>::splat(F64_MAGIC_EXP_BIAS));
            // SAFETY: AVX is available (module invariant).
            let mant_mask = unsafe { _mm256_set1_epi64x(F64_MANT_MASK.cast_signed()) };
            // SAFETY: AVX is available (module invariant).
            let one_bits = unsafe { _mm256_set1_epi64x(F64_ONE_BITS.cast_signed()) };
            // SAFETY: AVX2 is available (module invariant).
            let masked = unsafe { _mm256_and_si256(u, mant_mask) };
            // SAFETY: AVX2 is available (module invariant).
            let unit_bits = unsafe { _mm256_or_si256(masked, one_bits) };
            // SAFETY: AVX2 is available (module invariant).
            let m_bits = unsafe { _mm256_sub_epi64(unit_bits, off) };
            // SAFETY: AVX is available (module invariant).
            let m = unsafe { _mm256_castsi256_pd(m_bits) };
            (k, m)
        }
        #[inline(always)]
        fn exp2_scale(t: __m256d) -> __m256d {
            // SAFETY: AVX is available (module invariant).
            let raw = unsafe { _mm256_castpd_si256(t) };
            // SAFETY: AVX is available (module invariant).
            let exp_bias = unsafe { _mm256_set1_epi64x(1023) };
            // SAFETY: AVX2 is available (module invariant).
            let biased = unsafe { _mm256_add_epi64(raw, exp_bias) };
            // SAFETY: AVX2 is available (module invariant).
            let shifted = unsafe { _mm256_slli_epi64::<52>(biased) };
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_castsi256_pd(shifted) }
        }
    }

    #[inline(always)]
    fn avx2_floor_clamp_u16x8(v: __m256, max_f: __m256) -> __m128i {
        // SAFETY: AVX is available (module invariant).
        let zero = unsafe { _mm256_setzero_ps() };
        // SAFETY: AVX is available (module invariant).
        let lo = unsafe { _mm256_max_ps(v, zero) };
        // SAFETY: AVX is available (module invariant).
        let clamped = unsafe { _mm256_min_ps(lo, max_f) };
        // `max_f` is an integer, so truncating the clamped non-negative lanes
        // equals flooring first.
        // SAFETY: AVX is available; lanes are in `[0, 65535]`.
        let ints = unsafe { _mm256_cvttps_epi32(clamped) };
        // SAFETY: AVX2 is available (module invariant).
        let packed = unsafe { _mm256_packus_epi32(ints, ints) };
        // SAFETY: AVX2 is available; gathers lanes 0..4 and 4..8 into the low 128 bits.
        let ordered = unsafe { _mm256_permute4x64_epi64::<0xD8>(packed) };
        // SAFETY: AVX is available (module invariant).
        unsafe { _mm256_castsi256_si128(ordered) }
    }

    #[inline(always)]
    #[allow(clippy::similar_names)]
    fn avx2_load_rgb_u8_8px(src: &[u8]) -> (__m256, __m256, __m256) {
        // SAFETY: SSE2 is available; `ferrisma_simd` enforces the 16-byte slice bound.
        let lo16 = unsafe { ferrisma_simd::x86::loadu_si128(&src[..16]) };
        // SAFETY: SSE2 is available; `ferrisma_simd` enforces the 16-byte slice bound (`8..24`).
        let hi16 = unsafe { ferrisma_simd::x86::loadu_si128(&src[8..24]) };
        // SAFETY: SSE2 is available (module invariant).
        let shuf_r_lo =
            unsafe { _mm_setr_epi8(0, -1, -1, -1, 3, -1, -1, -1, 6, -1, -1, -1, 9, -1, -1, -1) };
        // SAFETY: SSE2 is available (module invariant).
        let shuf_g_lo =
            unsafe { _mm_setr_epi8(1, -1, -1, -1, 4, -1, -1, -1, 7, -1, -1, -1, 10, -1, -1, -1) };
        // SAFETY: SSE2 is available (module invariant).
        let shuf_b_lo =
            unsafe { _mm_setr_epi8(2, -1, -1, -1, 5, -1, -1, -1, 8, -1, -1, -1, 11, -1, -1, -1) };
        // SAFETY: SSE2 is available (module invariant).
        let shuf_r_hi =
            unsafe { _mm_setr_epi8(4, -1, -1, -1, 7, -1, -1, -1, 10, -1, -1, -1, 13, -1, -1, -1) };
        // SAFETY: SSE2 is available (module invariant).
        let shuf_g_hi =
            unsafe { _mm_setr_epi8(5, -1, -1, -1, 8, -1, -1, -1, 11, -1, -1, -1, 14, -1, -1, -1) };
        // SAFETY: SSE2 is available (module invariant).
        let shuf_b_hi =
            unsafe { _mm_setr_epi8(6, -1, -1, -1, 9, -1, -1, -1, 12, -1, -1, -1, 15, -1, -1, -1) };
        // SAFETY: SSSE3 is implied by AVX2 (module invariant).
        let r_lo = unsafe { _mm_shuffle_epi8(lo16, shuf_r_lo) };
        // SAFETY: SSSE3 is implied by AVX2 (module invariant).
        let r_hi = unsafe { _mm_shuffle_epi8(hi16, shuf_r_hi) };
        // SAFETY: SSSE3 is implied by AVX2 (module invariant).
        let g_lo = unsafe { _mm_shuffle_epi8(lo16, shuf_g_lo) };
        // SAFETY: SSSE3 is implied by AVX2 (module invariant).
        let g_hi = unsafe { _mm_shuffle_epi8(hi16, shuf_g_hi) };
        // SAFETY: SSSE3 is implied by AVX2 (module invariant).
        let b_lo = unsafe { _mm_shuffle_epi8(lo16, shuf_b_lo) };
        // SAFETY: SSSE3 is implied by AVX2 (module invariant).
        let b_hi = unsafe { _mm_shuffle_epi8(hi16, shuf_b_hi) };
        // SAFETY: AVX is available (module invariant).
        let r_i = unsafe { _mm256_set_m128i(r_hi, r_lo) };
        // SAFETY: AVX is available (module invariant).
        let g_i = unsafe { _mm256_set_m128i(g_hi, g_lo) };
        // SAFETY: AVX is available (module invariant).
        let b_i = unsafe { _mm256_set_m128i(b_hi, b_lo) };
        // SAFETY: AVX is available (module invariant).
        let r = unsafe { _mm256_cvtepi32_ps(r_i) };
        // SAFETY: AVX is available (module invariant).
        let g = unsafe { _mm256_cvtepi32_ps(g_i) };
        // SAFETY: AVX is available (module invariant).
        let b = unsafe { _mm256_cvtepi32_ps(b_i) };
        (r, g, b)
    }

    #[inline(always)]
    fn avx2_load_rgba_u8_8px(src: &[u8]) -> (__m256, __m256, __m256) {
        // SAFETY: AVX is available; `ferrisma_simd` enforces the 32-byte slice bound.
        let raw = unsafe { ferrisma_simd::x86::loadu_si256(src) };
        // SAFETY: AVX is available (module invariant).
        let mask = unsafe { _mm256_set1_epi32(0xFF) };
        // SAFETY: AVX2 is available (module invariant).
        let r_i = unsafe { _mm256_and_si256(raw, mask) };
        // SAFETY: AVX2 is available (module invariant).
        let g_shift = unsafe { _mm256_srli_epi32::<8>(raw) };
        // SAFETY: AVX2 is available (module invariant).
        let g_i = unsafe { _mm256_and_si256(g_shift, mask) };
        // SAFETY: AVX2 is available (module invariant).
        let b_shift = unsafe { _mm256_srli_epi32::<16>(raw) };
        // SAFETY: AVX2 is available (module invariant).
        let b_i = unsafe { _mm256_and_si256(b_shift, mask) };
        // SAFETY: AVX is available (module invariant).
        let r = unsafe { _mm256_cvtepi32_ps(r_i) };
        // SAFETY: AVX is available (module invariant).
        let g = unsafe { _mm256_cvtepi32_ps(g_i) };
        // SAFETY: AVX is available (module invariant).
        let b = unsafe { _mm256_cvtepi32_ps(b_i) };
        (r, g, b)
    }

    #[inline(always)]
    fn avx2_load_rgb_u16_8px(src: &[u16]) -> (__m256, __m256, __m256) {
        let chunk = src
            .first_chunk::<24>()
            .expect("caller provides 8 RGB16 pixels");
        let r_arr = [
            i32::from(chunk[0]),
            i32::from(chunk[3]),
            i32::from(chunk[6]),
            i32::from(chunk[9]),
            i32::from(chunk[12]),
            i32::from(chunk[15]),
            i32::from(chunk[18]),
            i32::from(chunk[21]),
        ];
        let g_arr = [
            i32::from(chunk[1]),
            i32::from(chunk[4]),
            i32::from(chunk[7]),
            i32::from(chunk[10]),
            i32::from(chunk[13]),
            i32::from(chunk[16]),
            i32::from(chunk[19]),
            i32::from(chunk[22]),
        ];
        let b_arr = [
            i32::from(chunk[2]),
            i32::from(chunk[5]),
            i32::from(chunk[8]),
            i32::from(chunk[11]),
            i32::from(chunk[14]),
            i32::from(chunk[17]),
            i32::from(chunk[20]),
            i32::from(chunk[23]),
        ];
        // SAFETY: AVX is available; `[i32; 8]` is 32 readable bytes.
        let r_i: __m256i = unsafe { ferrisma_simd::x86::array::loadu_si256(&r_arr) };
        // SAFETY: AVX is available; `[i32; 8]` is 32 readable bytes.
        let g_i: __m256i = unsafe { ferrisma_simd::x86::array::loadu_si256(&g_arr) };
        // SAFETY: AVX is available; `[i32; 8]` is 32 readable bytes.
        let b_i: __m256i = unsafe { ferrisma_simd::x86::array::loadu_si256(&b_arr) };
        // SAFETY: AVX is available (module invariant).
        let r = unsafe { _mm256_cvtepi32_ps(r_i) };
        // SAFETY: AVX is available (module invariant).
        let g = unsafe { _mm256_cvtepi32_ps(g_i) };
        // SAFETY: AVX is available (module invariant).
        let b = unsafe { _mm256_cvtepi32_ps(b_i) };
        (r, g, b)
    }

    #[inline(always)]
    #[allow(clippy::similar_names)]
    fn avx2_load_rgba_u16_8px(src: &[u16]) -> (__m256, __m256, __m256) {
        // SAFETY: AVX is available; `ferrisma_simd` enforces the 32-byte (16 `u16`) slice bound.
        let raw0 = unsafe { ferrisma_simd::x86::loadu_si256(&src[..16]) };
        // SAFETY: AVX is available; `ferrisma_simd` enforces the 32-byte (16 `u16`) slice bound.
        let raw1 = unsafe { ferrisma_simd::x86::loadu_si256(&src[16..32]) };
        // SAFETY: AVX is available (module invariant).
        let p0 = unsafe { _mm256_castsi256_ps(raw0) };
        // SAFETY: AVX is available (module invariant).
        let p1 = unsafe { _mm256_castsi256_ps(raw1) };
        // SAFETY: AVX is available; selects `[RG0, RG1, RG4, RG5 | RG2, RG3, RG6, RG7]`.
        let rg_shuf = unsafe { _mm256_shuffle_ps::<0x88>(p0, p1) };
        // SAFETY: AVX is available; selects `[BA0, BA1, BA4, BA5 | BA2, BA3, BA6, BA7]`.
        let ba_shuf = unsafe { _mm256_shuffle_ps::<0xDD>(p0, p1) };
        // SAFETY: AVX is available (module invariant).
        let rg_i = unsafe { _mm256_castps_si256(rg_shuf) };
        // SAFETY: AVX is available (module invariant).
        let ba_i = unsafe { _mm256_castps_si256(ba_shuf) };
        // SAFETY: AVX2 is available; orders lanes `0..8` sequentially.
        let rg = unsafe { _mm256_permute4x64_epi64::<0xD8>(rg_i) };
        // SAFETY: AVX2 is available; orders lanes `0..8` sequentially.
        let ba = unsafe { _mm256_permute4x64_epi64::<0xD8>(ba_i) };
        // SAFETY: AVX is available (module invariant).
        let mask = unsafe { _mm256_set1_epi32(0xFFFF) };
        // SAFETY: AVX2 is available (module invariant).
        let r_i = unsafe { _mm256_and_si256(rg, mask) };
        // SAFETY: AVX2 is available (module invariant).
        let g_i = unsafe { _mm256_srli_epi32::<16>(rg) };
        // SAFETY: AVX2 is available (module invariant).
        let b_i = unsafe { _mm256_and_si256(ba, mask) };
        // SAFETY: AVX is available (module invariant).
        let r = unsafe { _mm256_cvtepi32_ps(r_i) };
        // SAFETY: AVX is available (module invariant).
        let g = unsafe { _mm256_cvtepi32_ps(g_i) };
        // SAFETY: AVX is available (module invariant).
        let b = unsafe { _mm256_cvtepi32_ps(b_i) };
        (r, g, b)
    }

    #[inline(always)]
    fn avx2_floor_clamp_u8x16(lo: __m256, hi: __m256, max_f: __m256) -> [u8; 16] {
        let lo16 = avx2_floor_clamp_u16x8(lo, max_f);
        let hi16 = avx2_floor_clamp_u16x8(hi, max_f);
        // SAFETY: SSE2 is available (module invariant).
        let u8s = unsafe { _mm_packus_epi16(lo16, hi16) };
        let mut out = [0_u8; 16];
        // SAFETY: SSE2 is available; `[u8; 16]` satisfies the 16-byte slice bound.
        unsafe { ferrisma_simd::x86::storeu_si128(&mut out, u8s) };
        out
    }

    #[inline(always)]
    fn avx2_floor_clamp_u16_array(v: __m256, max_f: __m256) -> [u16; 8] {
        let u16s = avx2_floor_clamp_u16x8(v, max_f);
        let mut out = [0_u16; 8];
        // SAFETY: SSE2 is available; `[u16; 8]` satisfies the 16-byte slice bound.
        unsafe { ferrisma_simd::x86::storeu_si128(&mut out, u16s) };
        out
    }

    #[inline(always)]
    fn avx2_u16x8_to_f32x8(v: __m128i) -> __m256 {
        // SAFETY: AVX2 is available (module invariant).
        let wide = unsafe { _mm256_cvtepu16_epi32(v) };
        // SAFETY: AVX is available (module invariant).
        unsafe { _mm256_cvtepi32_ps(wide) }
    }

    impl LanesF32 for Avx2 {
        const WIDTH: usize = 8;
        type V = __m256;
        #[inline(always)]
        fn splat(value: f32) -> __m256 {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_set1_ps(value) }
        }
        #[inline(always)]
        fn add(a: __m256, b: __m256) -> __m256 {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_add_ps(a, b) }
        }
        #[inline(always)]
        fn sub(a: __m256, b: __m256) -> __m256 {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_sub_ps(a, b) }
        }
        #[inline(always)]
        fn mul(a: __m256, b: __m256) -> __m256 {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_mul_ps(a, b) }
        }
        #[inline(always)]
        fn div(a: __m256, b: __m256) -> __m256 {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_div_ps(a, b) }
        }
        #[inline(always)]
        fn store_floor_clamped_u8(dst: &mut [MaybeUninit<u8>], v: __m256, max_f: __m256) {
            let u16s = avx2_floor_clamp_u16x8(v, max_f);
            // SAFETY: SSE2 is available (module invariant).
            let u8s = unsafe { _mm_packus_epi16(u16s, u16s) };
            let mut tmp = [0_u8; 8];
            // SAFETY: SSE2 is available; `[u8; 8]` satisfies the 8-byte slice bound.
            unsafe { ferrisma_simd::x86::storel_epi64(&mut tmp, u8s) };
            write_uninit_array(dst, tmp);
        }
        #[inline(always)]
        fn store_floor_clamped_u8_x2(
            dst: &mut [MaybeUninit<u8>],
            lo: __m256,
            hi: __m256,
            max_f: __m256,
        ) {
            write_uninit_array(dst, avx2_floor_clamp_u8x16(lo, hi, max_f));
        }
        #[inline(always)]
        fn store_floor_clamped_u16(dst: &mut [MaybeUninit<u16>], v: __m256, max_f: __m256) {
            write_uninit_array(dst, avx2_floor_clamp_u16_array(v, max_f));
        }
        #[inline(always)]
        fn store_floor_clamped_u16_x2(
            dst: &mut [MaybeUninit<u16>],
            lo: __m256,
            hi: __m256,
            max_f: __m256,
        ) {
            write_uninit_array(&mut dst[..8], avx2_floor_clamp_u16_array(lo, max_f));
            write_uninit_array(&mut dst[8..16], avx2_floor_clamp_u16_array(hi, max_f));
        }
        #[inline(always)]
        fn load_rgb_u8_x2(src: &[u8]) -> ((__m256, __m256, __m256), (__m256, __m256, __m256)) {
            (
                avx2_load_rgb_u8_8px(&src[..24]),
                avx2_load_rgb_u8_8px(&src[24..48]),
            )
        }
        #[inline(always)]
        fn load_rgba_u8_x2(src: &[u8]) -> ((__m256, __m256, __m256), (__m256, __m256, __m256)) {
            (
                avx2_load_rgba_u8_8px(&src[..32]),
                avx2_load_rgba_u8_8px(&src[32..64]),
            )
        }
        #[inline(always)]
        fn load_rgb_u16_x2(src: &[u16]) -> ((__m256, __m256, __m256), (__m256, __m256, __m256)) {
            (
                avx2_load_rgb_u16_8px(&src[..24]),
                avx2_load_rgb_u16_8px(&src[24..48]),
            )
        }
        #[inline(always)]
        fn load_rgba_u16_x2(src: &[u16]) -> ((__m256, __m256, __m256), (__m256, __m256, __m256)) {
            (
                avx2_load_rgba_u16_8px(&src[..32]),
                avx2_load_rgba_u16_8px(&src[32..64]),
            )
        }
        #[inline(always)]
        fn unzip_even_odd(lo: __m256, hi: __m256) -> (__m256, __m256) {
            // SAFETY: AVX is available; selects `[0, 2, 8, 10 | 4, 6, 12, 14]`.
            let even_shuf = unsafe { _mm256_shuffle_ps::<0x88>(lo, hi) };
            // SAFETY: AVX is available; selects `[1, 3, 9, 11 | 5, 7, 13, 15]`.
            let odd_shuf = unsafe { _mm256_shuffle_ps::<0xDD>(lo, hi) };
            // SAFETY: AVX is available (module invariant).
            let even_i = unsafe { _mm256_castps_si256(even_shuf) };
            // SAFETY: AVX is available (module invariant).
            let odd_i = unsafe { _mm256_castps_si256(odd_shuf) };
            // SAFETY: AVX2 is available; reorders 64-bit halves to `[0, 2, 4, 6, 8, 10, 12, 14]`.
            let even_ord = unsafe { _mm256_permute4x64_epi64::<0xD8>(even_i) };
            // SAFETY: AVX2 is available; reorders 64-bit halves to `[1, 3, 5, 7, 9, 11, 13, 15]`.
            let odd_ord = unsafe { _mm256_permute4x64_epi64::<0xD8>(odd_i) };
            // SAFETY: AVX is available (module invariant).
            let even = unsafe { _mm256_castsi256_ps(even_ord) };
            // SAFETY: AVX is available (module invariant).
            let odd = unsafe { _mm256_castsi256_ps(odd_ord) };
            (even, odd)
        }
        #[inline(always)]
        fn min(a: __m256, b: __m256) -> __m256 {
            // SAFETY: AVX is available (module invariant).
            unsafe { _mm256_min_ps(a, b) }
        }
        #[inline(always)]
        fn load_u8_x2(src: &[u8]) -> (__m256, __m256) {
            // SAFETY: SSE2 is available; `ferrisma_simd` enforces the 16-byte slice bound.
            let raw = unsafe { ferrisma_simd::x86::loadu_si128(src) };
            // SAFETY: SSE2 is available (module invariant).
            let zero = unsafe { _mm_setzero_si128() };
            // SAFETY: SSE2 is available; zero-extends bytes 0..8.
            let lo = unsafe { _mm_unpacklo_epi8(raw, zero) };
            // SAFETY: SSE2 is available; zero-extends bytes 8..16.
            let hi = unsafe { _mm_unpackhi_epi8(raw, zero) };
            (avx2_u16x8_to_f32x8(lo), avx2_u16x8_to_f32x8(hi))
        }
        #[inline(always)]
        fn load_u16_x2(src: &[u16]) -> (__m256, __m256) {
            // SAFETY: SSE2 is available; `ferrisma_simd` enforces the 16-byte slice bound.
            let lo = unsafe { ferrisma_simd::x86::loadu_si128(&src[..8]) };
            // SAFETY: SSE2 is available; `ferrisma_simd` enforces the 16-byte slice bound.
            let hi = unsafe { ferrisma_simd::x86::loadu_si128(&src[8..16]) };
            (avx2_u16x8_to_f32x8(lo), avx2_u16x8_to_f32x8(hi))
        }
        #[inline(always)]
        fn dup_lanes(v: __m256) -> (__m256, __m256) {
            // SAFETY: AVX is available; yields `[0, 0, 1, 1 | 4, 4, 5, 5]`.
            let lo = unsafe { _mm256_unpacklo_ps(v, v) };
            // SAFETY: AVX is available; yields `[2, 2, 3, 3 | 6, 6, 7, 7]`.
            let hi = unsafe { _mm256_unpackhi_ps(v, v) };
            // SAFETY: AVX is available; joins the low halves to `[0, 0, 1, 1, 2, 2, 3, 3]`.
            let first = unsafe { _mm256_permute2f128_ps::<0x20>(lo, hi) };
            // SAFETY: AVX is available; joins the high halves to `[4, 4, 5, 5, 6, 6, 7, 7]`.
            let second = unsafe { _mm256_permute2f128_ps::<0x31>(lo, hi) };
            (first, second)
        }
        #[inline(always)]
        fn floor_clamp_u8_x2(out: &mut [u8], lo: __m256, hi: __m256, max_f: __m256) {
            out[..16].copy_from_slice(&avx2_floor_clamp_u8x16(lo, hi, max_f));
        }
        #[inline(always)]
        fn floor_clamp_u16_x2(out: &mut [u16], lo: __m256, hi: __m256, max_f: __m256) {
            out[..8].copy_from_slice(&avx2_floor_clamp_u16_array(lo, max_f));
            out[8..16].copy_from_slice(&avx2_floor_clamp_u16_array(hi, max_f));
        }
        #[inline(always)]
        fn load(src: &[f32]) -> __m256 {
            <Self as Lanes>::load(src)
        }
        #[inline(always)]
        fn sqrt(v: __m256) -> __m256 {
            // SAFETY: AVX2 is available (module invariant).
            unsafe { _mm256_sqrt_ps(v) }
        }
        #[inline(always)]
        fn mul_add(acc: __m256, a: __m256, b: __m256) -> __m256 {
            <Self as Lanes>::fma(acc, a, b)
        }
        #[inline(always)]
        fn select_ge(a: __m256, b: __m256, if_ge: __m256, if_lt: __m256) -> __m256 {
            <Self as Lanes>::select_ge(a, b, if_ge, if_lt)
        }
    }
}

#[cfg(target_arch = "x86_64")]
pub(crate) use avx512::Avx512;

#[cfg(target_arch = "x86_64")]
mod avx512 {
    use super::{
        F64_MAGIC_EXP_BIAS, F64_MAGIC_EXP_BITS, F64_MANT_MASK, F64_ONE_BITS, HALF_DOWN,
        LOG2_SPLIT_OFF, Lanes, LanesF64,
    };
    use std::arch::x86_64::{
        __m512, __m512d, _CMP_GE_OQ, _CMP_GT_OQ, _CMP_LE_OQ, _mm_add_ps, _mm256_cvtepi32_epi16,
        _mm512_add_epi64, _mm512_add_pd, _mm512_add_ps, _mm512_and_si512, _mm512_andnot_si512,
        _mm512_broadcast_f32x4, _mm512_castpd_si512, _mm512_castps512_ps128, _mm512_castsi512_pd,
        _mm512_cmp_pd_mask, _mm512_cmp_ps_mask, _mm512_cvtepi32_pd, _mm512_cvtps_pd,
        _mm512_cvttpd_epi32, _mm512_div_pd, _mm512_extractf32x4_ps, _mm512_fmadd_pd,
        _mm512_fmadd_ps, _mm512_mask_blend_pd, _mm512_mask_blend_ps, _mm512_max_pd, _mm512_min_pd,
        _mm512_mul_pd, _mm512_mul_ps, _mm512_or_si512, _mm512_permutexvar_ps, _mm512_set1_epi64,
        _mm512_set1_pd, _mm512_set1_ps, _mm512_setr_epi32, _mm512_setzero_pd, _mm512_setzero_ps,
        _mm512_slli_epi64, _mm512_sqrt_pd, _mm512_srli_epi64, _mm512_sub_epi64, _mm512_sub_pd,
        _mm512_sub_ps,
    };

    /// 512-bit AVX-512, four pixels per vector: slot `s` accumulates taps
    /// `s, s + 4, s + 8, ...`, so sums are reassociated in four partials.
    /// `horizontal_rgba` pipelines two independent output pixels while keeping
    /// the exact four-slot per-pixel accumulation order.
    pub(crate) struct Avx512;

    impl Lanes for Avx512 {
        const SLOTS: usize = 4;
        const HORIZONTAL_PIXELS: usize = 2;
        const VERTICAL_UNROLL: usize = 2;
        type V = __m512;
        #[inline(always)]
        fn zero() -> __m512 {
            // SAFETY: only reached inside an AVX-512 target-feature entry
            // after detection (module invariant).
            unsafe { _mm512_setzero_ps() }
        }
        #[inline(always)]
        fn load(values: &[f32]) -> __m512 {
            // SAFETY: AVX-512F is available (module invariant); `ferrisma_simd`
            // enforces the 64-byte slice bound.
            unsafe { ferrisma_simd::x86::loadu_ps512(values) }
        }
        #[inline(always)]
        fn store(values: &mut [f32], vector: __m512) {
            // SAFETY: AVX-512F is available (module invariant); `ferrisma_simd`
            // enforces the 64-byte slice bound.
            unsafe { ferrisma_simd::x86::storeu_ps512(values, vector) }
        }
        #[inline(always)]
        fn splat(value: f32) -> __m512 {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_set1_ps(value) }
        }
        #[inline(always)]
        fn slot_weights(weights: &[f32]) -> __m512 {
            // SAFETY: SSE is part of the AVX-512 feature set (module invariant);
            // `ferrisma_simd` enforces the 16-byte slice bound.
            let quad = unsafe { ferrisma_simd::x86::loadu_ps(weights) };
            // SAFETY: AVX-512F is available.
            let repeated = unsafe { _mm512_broadcast_f32x4(quad) };
            // SAFETY: AVX-512F is available.
            let index =
                unsafe { _mm512_setr_epi32(0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3) };
            // SAFETY: AVX-512F is available; lane `i` takes element
            // `index[i]`, so slot `s` holds `weights[s]` four times.
            unsafe { _mm512_permutexvar_ps(index, repeated) }
        }
        #[inline(always)]
        fn add(a: __m512, b: __m512) -> __m512 {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_add_ps(a, b) }
        }
        #[inline(always)]
        fn sub(a: __m512, b: __m512) -> __m512 {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_sub_ps(a, b) }
        }
        #[inline(always)]
        fn mul(a: __m512, b: __m512) -> __m512 {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_mul_ps(a, b) }
        }
        #[inline(always)]
        fn select_ge(a: __m512, b: __m512, if_ge: __m512, if_lt: __m512) -> __m512 {
            // SAFETY: AVX-512F is available (module invariant).
            let mask = unsafe { _mm512_cmp_ps_mask::<_CMP_GE_OQ>(a, b) };
            // SAFETY: AVX-512F is available; selects `if_ge` where mask bit is 1.
            unsafe { _mm512_mask_blend_ps(mask, if_lt, if_ge) }
        }
        #[inline(always)]
        fn blend_alpha(rgb_from: __m512, alpha_from: __m512) -> __m512 {
            // SAFETY: AVX-512F is available; `0x8888` selects lane 3 of all 4 pixels from `alpha_from`.
            unsafe { _mm512_mask_blend_ps(0x8888, rgb_from, alpha_from) }
        }
        #[inline(always)]
        fn fma(acc: __m512, a: __m512, b: __m512) -> __m512 {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_fmadd_ps(a, b, acc) }
        }
        #[inline(always)]
        fn reduce_slots(vector: __m512) -> [f32; 4] {
            // SAFETY: AVX-512F is available (module invariant).
            let first = unsafe { _mm512_castps512_ps128(vector) };
            // SAFETY: as above.
            let second = unsafe { _mm512_extractf32x4_ps::<1>(vector) };
            // SAFETY: as above.
            let third = unsafe { _mm512_extractf32x4_ps::<2>(vector) };
            // SAFETY: as above.
            let fourth = unsafe { _mm512_extractf32x4_ps::<3>(vector) };
            // SAFETY: as above; slots are summed in order 0, 1, 2, 3.
            let low = unsafe { _mm_add_ps(first, second) };
            // SAFETY: as above.
            let high = unsafe { _mm_add_ps(low, third) };
            // SAFETY: as above.
            let sum = unsafe { _mm_add_ps(high, fourth) };
            let mut out = [0.0; 4];
            // SAFETY: SSE is available (module invariant); `[f32; 4]` is 16 writable bytes.
            unsafe { ferrisma_simd::x86::array::storeu_ps(&mut out, sum) };
            out
        }
    }

    impl LanesF64 for Avx512 {
        const WIDTH: usize = 8;
        type V = __m512d;
        #[inline(always)]
        fn splat(value: f64) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_set1_pd(value) }
        }
        #[inline(always)]
        fn load_f32(values: &[f32]) -> __m512d {
            // SAFETY: AVX is implied by AVX-512 (module invariant);
            // `ferrisma_simd` enforces the 32-byte slice bound.
            let oct = unsafe { ferrisma_simd::x86::loadu_ps256(values) };
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_cvtps_pd(oct) }
        }
        #[inline(always)]
        fn load_f64(values: &[f64]) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant); `ferrisma_simd`
            // enforces the 64-byte slice bound.
            unsafe { ferrisma_simd::x86::loadu_pd512(values) }
        }
        #[inline(always)]
        fn store_f64(values: &mut [f64], vector: __m512d) {
            // SAFETY: AVX-512F is available (module invariant); `ferrisma_simd`
            // enforces the 64-byte slice bound.
            unsafe { ferrisma_simd::x86::storeu_pd512(values, vector) }
        }
        #[inline(always)]
        fn store_u16_round_checked(values: &mut [u16], vector: __m512d, limit: __m512d) -> u8 {
            let out = values
                .first_chunk_mut::<8>()
                .expect("caller provides eight values");
            let half = <Self as LanesF64>::splat(HALF_DOWN);
            // SAFETY: AVX-512F is available (module invariant).
            let shifted = unsafe { _mm512_add_pd(vector, half) };
            // SAFETY: AVX-512F is available; values are in `[0, 65535.5]`.
            let ints = unsafe { _mm512_cvttpd_epi32(shifted) };
            // SAFETY: AVX-512VL is available (module invariant).
            let packed = unsafe { _mm256_cvtepi32_epi16(ints) };
            // SAFETY: SSE2 is available (module invariant); `[u16; 8]` is 16 writable bytes.
            unsafe { ferrisma_simd::x86::array::storeu_si128(out, packed) };
            // SAFETY: AVX-512F is available (module invariant).
            let rounded = unsafe { _mm512_cvtepi32_pd(ints) };
            // SAFETY: AVX-512F is available (module invariant).
            let delta = unsafe { _mm512_sub_pd(vector, rounded) };
            let abs_delta = <Self as LanesF64>::abs(delta);
            // SAFETY: AVX-512F is available; returns an 8-bit mask.
            unsafe { _mm512_cmp_pd_mask::<_CMP_GT_OQ>(abs_delta, limit) }
        }
        #[inline(always)]
        fn add(a: __m512d, b: __m512d) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_add_pd(a, b) }
        }
        #[inline(always)]
        fn sub(a: __m512d, b: __m512d) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_sub_pd(a, b) }
        }
        #[inline(always)]
        fn mul(a: __m512d, b: __m512d) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_mul_pd(a, b) }
        }
        #[inline(always)]
        fn div(a: __m512d, b: __m512d) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_div_pd(a, b) }
        }
        #[inline(always)]
        fn mul_add(acc: __m512d, a: __m512d, b: __m512d) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_fmadd_pd(a, b, acc) }
        }
        #[inline(always)]
        fn scalar_mul_add(acc: f64, a: f64, b: f64) -> f64 {
            a.mul_add(b, acc)
        }
        #[inline(always)]
        fn sqrt(a: __m512d) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_sqrt_pd(a) }
        }
        #[inline(always)]
        fn abs(a: __m512d) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            let sign_mask = unsafe { _mm512_set1_epi64(i64::MIN) };
            // SAFETY: AVX-512F is available (module invariant).
            let bits = unsafe { _mm512_castpd_si512(a) };
            // SAFETY: AVX-512F is available (module invariant).
            let cleared = unsafe { _mm512_andnot_si512(sign_mask, bits) };
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_castsi512_pd(cleared) }
        }
        #[inline(always)]
        fn max(a: __m512d, b: __m512d) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_max_pd(a, b) }
        }
        #[inline(always)]
        fn min(a: __m512d, b: __m512d) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_min_pd(a, b) }
        }
        #[inline(always)]
        fn copysign(mag: __m512d, sign: __m512d) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            let sign_mask = unsafe { _mm512_set1_epi64(i64::MIN) };
            // SAFETY: AVX-512F is available (module invariant).
            let mag_bits = unsafe { _mm512_castpd_si512(mag) };
            // SAFETY: AVX-512F is available (module invariant).
            let sign_bits = unsafe { _mm512_castpd_si512(sign) };
            // SAFETY: AVX-512F is available (module invariant).
            let cleared = unsafe { _mm512_andnot_si512(sign_mask, mag_bits) };
            // SAFETY: AVX-512F is available (module invariant).
            let kept_sign = unsafe { _mm512_and_si512(sign_mask, sign_bits) };
            // SAFETY: AVX-512F is available (module invariant).
            let combined = unsafe { _mm512_or_si512(cleared, kept_sign) };
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_castsi512_pd(combined) }
        }
        #[inline(always)]
        fn clamp01(a: __m512d) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            let zero = unsafe { _mm512_setzero_pd() };
            let one = <Self as LanesF64>::splat(1.0);
            // SAFETY: AVX-512F is available; `maxpd(a, 0.0)` returns `0.0` on NaN.
            let lo = unsafe { _mm512_max_pd(a, zero) };
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_min_pd(lo, one) }
        }
        #[inline(always)]
        fn select_le(a: __m512d, b: __m512d, if_le: __m512d, if_gt: __m512d) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            let mask = unsafe { _mm512_cmp_pd_mask::<_CMP_LE_OQ>(a, b) };
            // SAFETY: AVX-512F is available; selects `if_le` where mask bit is 1.
            unsafe { _mm512_mask_blend_pd(mask, if_gt, if_le) }
        }
        #[inline(always)]
        fn all_le(a: __m512d, b: __m512d) -> bool {
            // SAFETY: AVX-512F is available (module invariant).
            let mask = unsafe { _mm512_cmp_pd_mask::<_CMP_LE_OQ>(a, b) };
            mask == 0xFF
        }
        #[inline(always)]
        fn frexp_log2(x: __m512d) -> (__m512d, __m512d) {
            // SAFETY: AVX-512F is available (module invariant).
            let bits = unsafe { _mm512_castpd_si512(x) };
            // SAFETY: AVX-512F is available (module invariant).
            let off = unsafe { _mm512_set1_epi64(LOG2_SPLIT_OFF.cast_signed()) };
            // SAFETY: AVX-512F is available (module invariant).
            let u = unsafe { _mm512_add_epi64(bits, off) };
            // SAFETY: AVX-512F is available (module invariant).
            let e_biased = unsafe { _mm512_srli_epi64::<52>(u) };
            // SAFETY: AVX-512F is available (module invariant).
            let magic = unsafe { _mm512_set1_epi64(F64_MAGIC_EXP_BITS.cast_signed()) };
            // SAFETY: AVX-512F is available (module invariant).
            let k_bits = unsafe { _mm512_or_si512(e_biased, magic) };
            // SAFETY: AVX-512F is available (module invariant).
            let k_biased = unsafe { _mm512_castsi512_pd(k_bits) };
            let k =
                <Self as LanesF64>::sub(k_biased, <Self as LanesF64>::splat(F64_MAGIC_EXP_BIAS));
            // SAFETY: AVX-512F is available (module invariant).
            let mant_mask = unsafe { _mm512_set1_epi64(F64_MANT_MASK.cast_signed()) };
            // SAFETY: AVX-512F is available (module invariant).
            let one_bits = unsafe { _mm512_set1_epi64(F64_ONE_BITS.cast_signed()) };
            // SAFETY: AVX-512F is available (module invariant).
            let masked = unsafe { _mm512_and_si512(u, mant_mask) };
            // SAFETY: AVX-512F is available (module invariant).
            let unit_bits = unsafe { _mm512_or_si512(masked, one_bits) };
            // SAFETY: AVX-512F is available (module invariant).
            let m_bits = unsafe { _mm512_sub_epi64(unit_bits, off) };
            // SAFETY: AVX-512F is available (module invariant).
            let m = unsafe { _mm512_castsi512_pd(m_bits) };
            (k, m)
        }
        #[inline(always)]
        fn exp2_scale(t: __m512d) -> __m512d {
            // SAFETY: AVX-512F is available (module invariant).
            let raw = unsafe { _mm512_castpd_si512(t) };
            // SAFETY: AVX-512F is available (module invariant).
            let exp_bias = unsafe { _mm512_set1_epi64(1023) };
            // SAFETY: AVX-512F is available (module invariant).
            let biased = unsafe { _mm512_add_epi64(raw, exp_bias) };
            // SAFETY: AVX-512F is available (module invariant).
            let shifted = unsafe { _mm512_slli_epi64::<52>(biased) };
            // SAFETY: AVX-512F is available (module invariant).
            unsafe { _mm512_castsi512_pd(shifted) }
        }
    }
}
