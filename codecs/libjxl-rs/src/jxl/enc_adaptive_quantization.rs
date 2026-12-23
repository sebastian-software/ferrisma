// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Adaptive quantization heuristics from lib/jxl/enc_adaptive_quantization.{h,cc}:
//! InitialQuantDC, InitialQuantField with AdaptiveQuantizationMap and
//! Blur1x1Masking, AdjustQuantField, TileDistMap, RoundtripImage,
//! FindBestQuantization, FindBestQuantizationMaxError, and FindBestQuantizer.
//! NEON/AVX2 SIMD dispatch lives in `enc_adaptive_quantization_simd.rs`
//! (AVX-512/SVE tracked in #245). Debug heat-map dumps (`WantDebugOutput`)
//! are available in `enc_debug_image.rs`; public debug-callback wiring is
//! tracked in #106.
//!
//! Highway's scalar Mul is a double product narrowed to binary32, which is the
//! correctly rounded binary32 product; MulAdd, Add, Div and Sqrt are separate
//! binary32 operations, and Min/Max return the other operand for a NaN. Plain
//! binary32 expressions keep the source's operand order. The original objects
//! contract five of them (PerBlockModulations' final scale, FuzzyErosion's
//! weights and its four-product sum, AdjustQuantField's mixer and mix):
//! fused on AArch64 and separate on x86-64 through `mul_add_f32`, as recorded
//! in tools/encoder_heuristics_contraction.json. `std::log1p(float)` and
//! `std::pow(float, float)` call the host's `log1pf`/`powf`, as Rust's
//! `ln_1p`/`powf` do. The source tiles run through RunOnPool with one
//! scratch slot per thread; their order and thread slots are preserved.
use super::ac_strategy::AcStrategyImage;
use super::base::data_parallel::{ThreadPool, ThreadSlots, run_on_pool_parts};
use super::base::fast_math::{fast_log2f, fast_pow2f};
use super::base::float::{max_f32, min_f32, mul_add_f32};
use super::base::hwy_scalar::{max, min, zero_if_negative};
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode, StatusOr};
use super::convolve::WeightsSymmetric5;
use super::convolve_symmetric5::symmetric5;
use super::enc_params::ENC_TILE_DIM;
use super::frame_dimensions::BLOCK_DIM;
use super::image::{Image3F, ImageF, PlaneWindow};
use super::memory_manager_internal::MemoryManagerPtr;

pub(super) const ENC_TILE_DIM_IN_BLOCKS: usize = ENC_TILE_DIM / BLOCK_DIM;
// base/common.h: constexpr float kInvLog2e = 0.6931471805599453;
#[expect(clippy::approx_constant, reason = "the source's literal")]
pub(super) const INV_LOG2E: f32 = 0.6931471805599453f64 as f32;

// Hack for mask estimation. Eventually replace this code with butteraugli's
// masking.
pub(super) fn compute_mask_for_ac_strategy_use(out_val: f32) -> f32 {
    const MUL: f32 = 1.0;
    const OFFSET: f32 = 0.001;
    MUL / (out_val + OFFSET)
}

#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
fn compute_mask(out_val: f32) -> f32 {
    let base = -0.7647f32;
    let mul4 = 9.4708735624378946f32;
    let mul2 = 17.35036561631863f32;
    let offset2 = 302.59587815579727f32;
    let mul3 = 6.7943250517376494f32;
    let offset3 = 3.7179635626140772f32;
    let offset4 = 0.25f32 * offset3;
    let mul0 = 0.80061762862741759f32;
    let k1 = 1.0f32;

    // Avoid division by zero.
    let v1 = max(out_val * mul0, 1e-3f32);
    let v2 = k1 / (v1 + offset2);
    let v3 = k1 / (v1 * v1 + offset3);
    let v4 = k1 / (v1 * v1 + offset4);
    // TODO(jyrki):
    // A log or two here could make sense. In butteraugli we have effectively
    // log(log(x + C)) for this kind of use, as a single log is used in
    // saturating visual masking and here the modulation values are exponential,
    // another log would counter that.
    base + (mul4 * v4 + (mul2 * v2 + mul3 * v3))
}

// mul and mul2 represent a scaling difference between jxl and butteraugli.
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
pub(super) const SG_MUL: f32 = 226.77216153508914f32;
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
const SG_MUL2: f32 = 1.0f32 / 73.377132366608819f32;
// Includes correction factor for std::log -> log2.
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
pub(super) const SG_RET_MUL: f32 = SG_MUL2 * 18.6580932135f32 * INV_LOG2E;
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
pub(super) const SG_V_OFFSET: f32 = 7.7825991679894591f32;

fn ratio_of_derivatives_of_cubic_root_to_simple_gamma(invert: bool, v: f32) -> f32 {
    // The opsin space in jxl is the cubic root of photons, i.e., v * v * v
    // is related to the number of photons.
    //
    // SimpleGamma(v * v * v) is the psychovisual space in butteraugli.
    // This ratio allows quantization to move from jxl's opsin space to
    // butteraugli's log-gamma space.
    let epsilon = 1e-2f64 as f32;
    let v = zero_if_negative(v);
    let num_mul = SG_RET_MUL * 3.0 * SG_MUL;
    let v_offset = SG_V_OFFSET * INV_LOG2E + epsilon;
    let den_mul = INV_LOG2E * SG_MUL;

    let v2 = v * v;

    let num = num_mul * v2 + epsilon;
    let den = (den_mul * v) * v2 + v_offset;
    if invert { num / den } else { den / num }
}

#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
fn gamma_modulation(
    x: usize,
    y: usize,
    xyb_x: &ImageF,
    xyb_y: &ImageF,
    rect: Rect,
    out_val: f32,
) -> f32 {
    let bias = 0.16f32;
    let mut overall_ratio = 0.0f32;
    for dy in 0..8 {
        let row_in_x = &xyb_x.row(rect.y0() + y + dy)[rect.x0()..];
        let row_in_y = &xyb_y.row(rect.y0() + y + dy)[rect.x0()..];
        for dx in 0..8 {
            let iny = row_in_y[x + dx] + bias;
            let inx = row_in_x[x + dx];

            let r = iny - inx;
            let ratio_r = ratio_of_derivatives_of_cubic_root_to_simple_gamma(true, r);
            overall_ratio += ratio_r;

            let g = iny + inx;
            let ratio_g = ratio_of_derivatives_of_cubic_root_to_simple_gamma(true, g);
            overall_ratio += ratio_g;
        }
    }
    overall_ratio *= 0.5f32 / 64.0;
    // ideally -1.0, but likely optimal correction adds some entropy, so slightly
    // less than that.
    let gamma = 0.1005613337192697f32;
    gamma * fast_log2f(overall_ratio) + out_val
}

// Change precision in 8x8 blocks that have significant amounts of blue
// content (but are not close to solid blue).
// This is based on the idea that M and L cone activations saturate the
// S (blue) receptors, and the S reception becomes more important when
// both M and L levels are low. In that case M and L receptors may be
// observing S-spectra instead and viewing them with higher spatial
// accuracy, justifying spending more bits here.
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
fn blue_modulation(
    x: usize,
    y: usize,
    planex: &ImageF,
    planey: &ImageF,
    planeb: &ImageF,
    rect: Rect,
    out_val: f32,
) -> f32 {
    let mut sum = 0.0f32;
    let limit = 0.010474084867598155f64 as f32;
    let offset = 0.0031994768654636393f64 as f32;
    for dy in 0..8 {
        let row_in_x = &planex.row(rect.y0() + y + dy)[rect.x0() + x..];
        let row_in_y = &planey.row(rect.y0() + y + dy)[rect.x0() + x..];
        let row_in_b = &planeb.row(rect.y0() + y + dy)[rect.x0() + x..];
        for dx in 0..8 {
            let p_x = row_in_x[dx];
            let p_b = row_in_b[dx];
            let p_y_raw = row_in_y[dx] + offset;
            let p_y_effective = p_y_raw + p_x.abs();
            sum += if p_b > p_y_effective {
                min(p_b - p_y_effective, limit)
            } else {
                0.0
            };
        }
    }
    let mul = 0.90590804735610064f64 as f32;
    let mut scalar_sum = sum;
    // If it is all blue, don't boost the quantization.
    // All blue likely means low frequency blue. Let's not make the most
    // perfect sky ever.
    if scalar_sum >= 32.0 * limit {
        scalar_sum = 64.0 * limit - scalar_sum;
    }
    let max_limit = 15.463398341612438f64 as f32;
    if scalar_sum >= max_limit * limit {
        scalar_sum = max_limit * limit;
    }
    scalar_sum *= mul;
    scalar_sum + out_val
}

// Change precision in 8x8 blocks that have high frequency content.
fn hf_modulation(x: usize, y: usize, xyb_y: &ImageF, rect: Rect, out_val: f32) -> f32 {
    // Sums of deltas of y and x components between (approximate)
    // 4-connected pixels.
    let mut sum_y = 0.0f32;
    let valmin_y = 0.0206f64 as f32;
    for dy in 0..8 {
        let row_in_y = &xyb_y.row(rect.y0() + y + dy)[rect.x0() + x..];
        let row_in_y_next = if dy == 7 {
            row_in_y
        } else {
            &xyb_y.row(rect.y0() + y + dy + 1)[rect.x0() + x..]
        };

        // In SCALAR, there is no guarantee of having extra row padding.
        // Hence, we need to ensure we don't access pixels outside the row
        // itself. The kMaskRight lanes of the first seven columns are all set.
        for dx in 0..7 {
            let p_y = row_in_y[dx];
            let pr_y = row_in_y[dx + 1];
            sum_y += min(valmin_y, (p_y - pr_y).abs());
            let pd_y = row_in_y_next[dx];
            sum_y += min(valmin_y, (p_y - pd_y).abs());
        }
        let p_y = row_in_y[7];
        let pd_y = row_in_y_next[7];
        sum_y += min(valmin_y, (p_y - pd_y).abs());
    }
    let mul_y = -0.38f64 as f32;
    let mut scalar_sum_y = sum_y;
    scalar_sum_y *= mul_y;

    // higher value -> more bpp
    let offset = 0.42f64 as f32;
    scalar_sum_y += offset;

    scalar_sum_y + out_val
}

#[expect(clippy::too_many_arguments, reason = "mirrors the source signature")]
#[expect(
    clippy::approx_constant,
    clippy::excessive_precision,
    reason = "the source's literal"
)]
fn per_block_modulations(
    butteraugli_target: f32,
    xyb_x: &ImageF,
    xyb_y: &ImageF,
    xyb_b: &ImageF,
    rect_in: Rect,
    scale: f32,
    rect_out: Rect,
    out: &mut PlaneWindow<'_, f32>,
) {
    let base_level = 0.48f32 * scale;
    let dampen_ramp_start = 2.0f32;
    let dampen_ramp_end = 14.0f32;
    let mut dampen = 1.0f32;
    if butteraugli_target >= dampen_ramp_start {
        dampen = 1.0
            - ((butteraugli_target - dampen_ramp_start) / (dampen_ramp_end - dampen_ramp_start));
        if dampen < 0.0 {
            dampen = 0.0;
        }
    }
    let mul = scale * dampen;
    let add = (1.0f32 - dampen) * base_level;
    for iy in rect_out.y0()..rect_out.y1() {
        let y = iy * 8;
        for ix in rect_out.x0()..rect_out.x1() {
            let x = ix * 8;
            let mut mask_val = compute_mask(out.row_from(ix, iy)[0]);
            mask_val = gamma_modulation(x, y, xyb_x, xyb_y, rect_in, mask_val);
            let mut out_val = hf_modulation(x, y, xyb_y, rect_in, mask_val);
            out_val = min(
                out_val,
                blue_modulation(x, y, xyb_x, xyb_y, xyb_b, rect_in, mask_val),
            );
            // We want multiplicative quantization field, so everything
            // until this point has been modulating the exponent.
            out.row_from_mut(ix, iy)[0] =
                mul_add_f32(fast_pow2f(out_val * 1.442695041f32), mul, add);
        }
    }
}

#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
fn masking_sqrt(v: f32) -> f32 {
    let log_offset = 27.505837037000106f32;
    let mul = 211.66567973503678f32;
    let mul_v = (f64::from(mul) * 1e8) as f32;
    let offset_v = log_offset;
    0.25f32 * (v * mul_v.sqrt() + offset_v).sqrt()
}

pub(super) fn store_min4(v: f32, min: &mut [f32; 4]) {
    if v < min[3] {
        if v < min[0] {
            min[3] = min[2];
            min[2] = min[1];
            min[1] = min[0];
            min[0] = v;
        } else if v < min[1] {
            min[3] = min[2];
            min[2] = min[1];
            min[1] = v;
        } else if v < min[2] {
            min[3] = min[2];
            min[2] = v;
        } else {
            min[3] = v;
        }
    }
}

// Look for smooth areas near the area of degradation.
// If the areas are generally smooth, don't do masking.
// Output is downsampled 2x.
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
fn fuzzy_erosion(
    butteraugli_target: f32,
    from_rect: Rect,
    from: &ImageF,
    to_rect: Rect,
    to: &mut PlaneWindow<'_, f32>,
) -> Status {
    let xsize = from.xsize();
    let ysize = from.ysize();
    const STEP: usize = 1;
    if to_rect.xsize() * 2 != from_rect.xsize() || to_rect.ysize() * 2 != from_rect.ysize() {
        return Err(StatusCode::GenericError);
    }
    const MUL_BASE: [f32; 4] = [
        0.125f64 as f32,
        0.1f64 as f32,
        0.09f64 as f32,
        0.06f64 as f32,
    ];
    const MUL_ADD: [f32; 4] = [
        0.0f64 as f32,
        -0.1f64 as f32,
        -0.09f64 as f32,
        -0.06f64 as f32,
    ];
    let mut mul = 0.0f32;
    if butteraugli_target < 2.0 {
        mul = (2.0 - butteraugli_target) * (1.0f32 / 2.0);
    }
    let mut k_mul = [0.0f32; 4];
    let mut norm_sum = 0.0f32;
    for ii in 0..4 {
        k_mul[ii] = mul_add_f32(mul, MUL_ADD[ii], MUL_BASE[ii]);
        norm_sum += k_mul[ii];
    }
    let total = 0.29959705784054957f64 as f32;
    for k in &mut k_mul {
        *k *= total / norm_sum;
    }
    for fy in 0..from_rect.ysize() {
        let y = fy + from_rect.y0();
        let ym1 = if y >= STEP { y - STEP } else { y };
        let yp1 = if y + STEP < ysize { y + STEP } else { y };
        let rowt = from.row(ym1);
        let row = from.row(y);
        let rowb = from.row(yp1);
        for fx in 0..from_rect.xsize() {
            let x = fx + from_rect.x0();
            let xm1 = if x >= STEP { x - STEP } else { x };
            let xp1 = if x + STEP < xsize { x + STEP } else { x };
            let mut min = [row[x], row[xm1], row[xp1], rowt[xm1]];
            // Sort the first four values.
            if min[0] > min[1] {
                min.swap(0, 1);
            }
            if min[0] > min[2] {
                min.swap(0, 2);
            }
            if min[0] > min[3] {
                min.swap(0, 3);
            }
            if min[1] > min[2] {
                min.swap(1, 2);
            }
            if min[1] > min[3] {
                min.swap(1, 3);
            }
            if min[2] > min[3] {
                min.swap(2, 3);
            }
            // The remaining five values of a 3x3 neighbourhood.
            store_min4(rowt[x], &mut min);
            store_min4(rowt[xp1], &mut min);
            store_min4(rowb[xm1], &mut min);
            store_min4(rowb[x], &mut min);
            store_min4(rowb[xp1], &mut min);

            // The original object fuses the first product and adds each later
            // product in a fused operation.
            let v = mul_add_f32(
                k_mul[3],
                min[3],
                mul_add_f32(
                    k_mul[2],
                    min[2],
                    mul_add_f32(k_mul[0], min[0], k_mul[1] * min[1]),
                ),
            );
            let row_out = to.row_from_mut(to_rect.x0(), to_rect.y0() + fy / 2);
            if fx % 2 == 0 && fy % 2 == 0 {
                row_out[fx / 2] = v;
            } else {
                row_out[fx / 2] += v;
            }
        }
    }
    Ok(())
}

/// `AdaptiveQuantizationImpl`: the block map and one scratch slot per thread
/// (a row of the source's `diff_buffer` and an image of its `pre_erosion`).
#[derive(Default)]
struct AdaptiveQuantizationImpl {
    // Reverse of C++ member order (`pre_erosion`, `aq_map`, `diff_buffer`) so
    // Rust's forward field drop matches C++'s reverse destructor order.
    diff_buffer: super::base::libcpp_vector::Vector<ImageF>,
    aq_map: ImageF,
    pre_erosion: super::base::libcpp_vector::Vector<ImageF>,
}

/// The scratch of one thread. The source keeps every thread's difference row
/// in one image; separate rows let the tiles run without a lock.
pub(super) struct TileScratch {
    pub(super) diff_buffer: ImageF,
    pub(super) pre_erosion: ImageF,
}

impl TileScratch {
    fn new(memory_manager: MemoryManagerPtr) -> StatusOr<Self> {
        Ok(Self {
            diff_buffer: ImageF::create_in(ENC_TILE_DIM + 8, 1, 0, memory_manager)?,
            pre_erosion: ImageF::create_in(
                ENC_TILE_DIM_IN_BLOCKS * 2 + 2,
                ENC_TILE_DIM_IN_BLOCKS * 2 + 2,
                0,
                memory_manager,
            )?,
        })
    }
}

/// One `ComputeTile` call: its thread's scratch, the windows of the three
/// output planes that only this tile writes, and the shared inputs.
pub(super) struct Tile<'a> {
    pub(super) scratch: &'a mut TileScratch,
    pub(super) butteraugli_target: f32,
    pub(super) scale: f32,
    pub(super) xyb: &'a Image3F,
    pub(super) rect_in: Rect,
    pub(super) rect_out: Rect,
    pub(super) aq_map: PlaneWindow<'a, f32>,
    pub(super) mask: PlaneWindow<'a, f32>,
    pub(super) mask1x1: PlaneWindow<'a, f32>,
}

impl Tile<'_> {
    fn compute(self) -> Status {
        let Self {
            scratch,
            butteraugli_target,
            scale,
            xyb,
            rect_in,
            rect_out,
            mut aq_map,
            mut mask,
            mut mask1x1,
        } = self;
        if rect_in.x0() % BLOCK_DIM != 0 || rect_in.y0() % BLOCK_DIM != 0 {
            return Err(StatusCode::GenericError);
        }
        let xsize = xyb.xsize();
        let ysize = xyb.ysize();

        // The XYB gamma is 3.0 to be able to decode faster with two muls.
        // Butteraugli's gamma is matching the gamma of human eye, around 2.6.
        // We approximate the gamma difference by adding one cubic root into
        // the adaptive quantization. This gives us a total gamma of 2.6666
        // for quantization uses.
        let match_gamma_offset = 0.019f64 as f32;

        let mut y_start_1x1 = rect_in.y0() + rect_out.y0() * 8;
        let mut y_end_1x1 = y_start_1x1 + rect_out.ysize() * 8;

        let mut x_start_1x1 = rect_in.x0() + rect_out.x0() * 8;
        let mut x_end_1x1 = x_start_1x1 + rect_out.xsize() * 8;

        if rect_in.x0() != 0 && rect_out.x0() == 0 {
            x_start_1x1 -= 2;
        }
        if rect_in.x1() < xsize && rect_out.x1() * 8 == rect_in.xsize() {
            x_end_1x1 += 2;
        }
        if rect_in.y0() != 0 && rect_out.y0() == 0 {
            y_start_1x1 -= 2;
        }
        if rect_in.y1() < ysize && rect_out.y1() * 8 == rect_in.ysize() {
            y_end_1x1 += 2;
        }

        // Computes image (padded to multiple of 8x8) of local pixel differences.
        // Subsample both directions by 4.
        // 1x1 Laplacian of intensity.
        for y in y_start_1x1..y_end_1x1 {
            let y2 = if y + 1 < ysize { y + 1 } else { y };
            let y1 = if y > 0 { y - 1 } else { y };
            let row_in = xyb.plane_row(1, y);
            let row_in1 = xyb.plane_row(1, y1);
            let row_in2 = xyb.plane_row(1, y2);
            let mask1x1_out = mask1x1.row_from_mut(x_start_1x1, y);
            for x in x_start_1x1..x_end_1x1 {
                let x2 = if x + 1 < xsize { x + 1 } else { x };
                let x1 = if x > 0 { x - 1 } else { x };
                let base = 0.25f32 * (row_in2[x] + row_in1[x] + row_in[x1] + row_in[x2]);
                let gammac = ratio_of_derivatives_of_cubic_root_to_simple_gamma(
                    false,
                    row_in[x] + match_gamma_offset,
                );
                let mut diff = (gammac * (row_in[x] - base)).abs();
                const SCALER: f64 = 1.0;
                diff = (f64::from(diff) * SCALER) as f32;
                diff = diff.ln_1p();
                const MUL: f32 = 1.0;
                const OFFSET: f32 = 0.01f64 as f32;
                mask1x1_out[x - x_start_1x1] = MUL / (diff + OFFSET);
            }
        }

        let mut y_start = rect_in.y0() + rect_out.y0() * 8;
        let mut y_end = y_start + rect_out.ysize() * 8;

        let mut x_start = rect_in.x0() + rect_out.x0() * 8;
        let mut x_end = x_start + rect_out.xsize() * 8;

        if x_start != 0 {
            x_start -= 4;
        }
        if x_end != xsize {
            x_end += 4;
        }
        if y_start != 0 {
            y_start -= 4;
        }
        if y_end != ysize {
            y_end += 4;
        }
        scratch
            .pre_erosion
            .shrink_to((x_end - x_start) / 4, (y_end - y_start) / 4)?;

        let limit = 0.2f32;
        for y in y_start..y_end {
            let y2 = if y + 1 < ysize { y + 1 } else { y };
            let y1 = if y > 0 { y - 1 } else { y };

            let row_in = xyb.plane_row(1, y);
            let row_in1 = xyb.plane_row(1, y1);
            let row_in2 = xyb.plane_row(1, y2);
            let row_out = scratch.diff_buffer.row_mut(0);

            let scalar_pixel = |row_out: &mut [f32], x: usize| {
                let x2 = if x + 1 < xsize { x + 1 } else { x };
                let x1 = if x > 0 { x - 1 } else { x };
                let base = 0.25f32 * (row_in2[x] + row_in1[x] + row_in[x1] + row_in[x2]);
                let gammac = ratio_of_derivatives_of_cubic_root_to_simple_gamma(
                    false,
                    row_in[x] + match_gamma_offset,
                );
                let mut diff = gammac * (row_in[x] - base);
                diff *= diff;
                if diff >= limit {
                    diff = limit;
                }
                diff = masking_sqrt(diff);
                if (y % 4) != 0 {
                    row_out[x - x_start] += diff;
                } else {
                    row_out[x - x_start] = diff;
                }
            };

            let mut x = x_start;
            // First pixel of the row.
            if x_start == 0 {
                scalar_pixel(row_out, x_start);
                x += 1;
            }
            // The one-lane "SIMD" loop, with its own operation order.
            let quarter = 0.25f32;
            while x + 1 + 1 < x_end {
                let input = row_in[x];
                let in_r = row_in[x + 1];
                let in_l = row_in[x - 1];
                let in_t = row_in2[x];
                let in_b = row_in1[x];
                let base = quarter * ((in_r + in_l) + (in_t + in_b));
                let gammacv = ratio_of_derivatives_of_cubic_root_to_simple_gamma(
                    false,
                    input + match_gamma_offset,
                );
                let mut diff = gammacv * (input - base);
                diff = diff * diff;
                diff = min(diff, limit);
                diff = masking_sqrt(diff);
                if (y & 3) != 0 {
                    diff += row_out[x - x_start];
                }
                row_out[x - x_start] = diff;
                x += 1;
            }
            // Scalar
            while x < x_end {
                scalar_pixel(row_out, x);
                x += 1;
            }
            if y % 4 == 3 {
                let row_d_out = scratch.pre_erosion.row_mut((y - y_start) / 4);
                let row_out = scratch.diff_buffer.row(0);
                for qx in 0..(x_end - x_start) / 4 {
                    row_d_out[qx] = (row_out[qx * 4]
                        + row_out[qx * 4 + 1]
                        + row_out[qx * 4 + 2]
                        + row_out[qx * 4 + 3])
                        * 0.25f32;
                }
            }
        }
        if x_start % (BLOCK_DIM / 2) != 0 || y_start % (BLOCK_DIM / 2) != 0 {
            return Err(StatusCode::GenericError);
        }
        let from_rect = Rect::new(
            if x_start % 8 == 0 { 0 } else { 1 },
            if y_start % 8 == 0 { 0 } else { 1 },
            rect_out.xsize() * 2,
            rect_out.ysize() * 2,
        );
        fuzzy_erosion(
            butteraugli_target,
            from_rect,
            &scratch.pre_erosion,
            rect_out,
            &mut aq_map,
        )?;
        for y in 0..rect_out.ysize() {
            let aq_map_row = aq_map.row_from(rect_out.x0(), rect_out.y0() + y);
            let mask_row = mask.row_from_mut(rect_out.x0(), rect_out.y0() + y);
            for x in 0..rect_out.xsize() {
                mask_row[x] = compute_mask_for_ac_strategy_use(aq_map_row[x]);
            }
        }
        per_block_modulations(
            butteraugli_target,
            xyb.plane(0),
            xyb.plane(1),
            xyb.plane(2),
            rect_in,
            scale,
            rect_out,
            &mut aq_map,
        );
        Ok(())
    }
}

pub(super) fn blur1x1_masking(
    memory_manager: MemoryManagerPtr,
    pool: Option<&ThreadPool>,
    mask1x1: &mut ImageF,
    rect: Rect,
) -> Status {
    // Blur the mask1x1 to obtain the masking image.
    // Before blurring it contains an image of absolute value of the
    // Laplacian of the intensity channel.
    const FILTER_MASK1X1: [f32; 5] = [
        0.364911248f64 as f32,
        0.05f64 as f32,
        0.1688888021f64 as f32,
        0.221069183f64 as f32,
        0.306563504f64 as f32,
    ];
    // The front end folds the binary32 constant sum; only 1.0 + ... is double.
    let mut sum = 1.0
        + f64::from(
            4.0 * (FILTER_MASK1X1[0]
                + FILTER_MASK1X1[1]
                + FILTER_MASK1X1[2]
                + FILTER_MASK1X1[4]
                + 2.0 * FILTER_MASK1X1[3]),
        );
    if sum < 1e-5 {
        sum = 1e-5;
    }
    let normalize = (1.0 / sum) as f32;
    let weights = WeightsSymmetric5 {
        c: [normalize; 4],
        r: [normalize * FILTER_MASK1X1[0]; 4],
        R: [normalize * FILTER_MASK1X1[2]; 4],
        d: [normalize * FILTER_MASK1X1[1]; 4],
        D: [normalize * FILTER_MASK1X1[4]; 4],
        L: [normalize * FILTER_MASK1X1[3]; 4],
    };
    let mut temp = ImageF::create_in(rect.xsize(), rect.ysize(), 0, memory_manager)?;
    let temp_rect = Rect::new(0, 0, temp.xsize(), temp.ysize());
    symmetric5(mask1x1, rect, &weights, pool, &mut temp, temp_rect)?;
    *mask1x1 = temp;
    Ok(())
}

fn adaptive_quantization_map(
    butteraugli_target: f32,
    xyb: &Image3F,
    rect: Rect,
    scale: f32,
    pool: Option<&ThreadPool>,
    mask: &mut ImageF,
    mask1x1: &mut ImageF,
) -> StatusOr<ImageF> {
    map_tiles(
        butteraugli_target,
        xyb,
        rect,
        scale,
        pool,
        mask,
        mask1x1,
        |tile| tile.compute(),
    )
}

/// `AdaptiveQuantizationMap`: the tiles of the source's RunOnPool, each run
/// by `run_tile`, then Blur1x1Masking. The tiles write disjoint windows of
/// the three output planes, so they run concurrently under a runner.
#[expect(clippy::too_many_arguments, reason = "mirrors the source signature")]
#[expect(clippy::manual_is_multiple_of, reason = "keeps the source's % tests")]
pub(super) fn map_tiles(
    butteraugli_target: f32,
    xyb: &Image3F,
    rect: Rect,
    scale: f32,
    pool: Option<&ThreadPool>,
    mask: &mut ImageF,
    mask1x1: &mut ImageF,
    run_tile: impl Fn(Tile<'_>) -> Status + Sync,
) -> StatusOr<ImageF> {
    if rect.xsize() % BLOCK_DIM != 0 || rect.ysize() % BLOCK_DIM != 0 {
        return Err(StatusCode::GenericError);
    }
    let mut imp = AdaptiveQuantizationImpl::default();
    let xsize_blocks = rect.xsize() / BLOCK_DIM;
    let ysize_blocks = rect.ysize() / BLOCK_DIM;
    let memory_manager = xyb.memory_manager();
    imp.aq_map = ImageF::create_in(xsize_blocks, ysize_blocks, 0, memory_manager)?;
    *mask = ImageF::create_in(xsize_blocks, ysize_blocks, 0, memory_manager)?;
    *mask1x1 = ImageF::create_in(xyb.xsize(), xyb.ysize(), 0, memory_manager)?;

    let n_enc_tiles = xsize_blocks.div_ceil(ENC_TILE_DIM_IN_BLOCKS);
    let block_cuts = |blocks: usize| -> Vec<usize> {
        (0..=blocks.div_ceil(ENC_TILE_DIM_IN_BLOCKS))
            .map(|tile| (tile * ENC_TILE_DIM_IN_BLOCKS).min(blocks))
            .collect()
    };
    // The tiles at the rectangle's borders also fill the two pixels around it
    // that Blur1x1Masking reads, where the image has them.
    let pixel_cuts = |cuts: &[usize], begin: usize, end: usize, size: usize| -> Vec<usize> {
        let mut cuts: Vec<usize> = cuts.iter().map(|cut| begin + cut * BLOCK_DIM).collect();
        if let Some(first) = cuts.first_mut().filter(|_| begin != 0) {
            *first -= 2;
        }
        if let Some(last) = cuts.last_mut().filter(|_| end < size) {
            *last += 2;
        }
        cuts
    };
    let x_cuts = block_cuts(xsize_blocks);
    let y_cuts = block_cuts(ysize_blocks);
    let x_cuts_1x1 = pixel_cuts(&x_cuts, rect.x0(), rect.x1(), xyb.xsize());
    let y_cuts_1x1 = pixel_cuts(&y_cuts, rect.y0(), rect.y1(), xyb.ysize());
    let tiles = imp
        .aq_map
        .split_windows_mut(&x_cuts, &y_cuts)
        .into_iter()
        .zip(mask.split_windows_mut(&x_cuts, &y_cuts))
        .zip(mask1x1.split_windows_mut(&x_cuts_1x1, &y_cuts_1x1))
        .collect();

    let scratch = ThreadSlots::default();
    let prepare = |num_threads: usize| -> Status {
        scratch.init(
            (0..num_threads)
                .map(|_| TileScratch::new(memory_manager))
                .collect::<StatusOr<_>>()?,
        )
    };
    type Windows<'a> = PlaneWindow<'a, f32>;
    let process_tile = |((aq_map, mask), mask1x1): ((Windows<'_>, Windows<'_>), Windows<'_>),
                        tid: u32,
                        thread: usize|
     -> Status {
        let tx = tid as usize % n_enc_tiles;
        let ty = tid as usize / n_enc_tiles;
        let (bx0, bx1) = (x_cuts[tx], x_cuts[tx + 1]);
        let (by0, by1) = (y_cuts[ty], y_cuts[ty + 1]);
        scratch.with(thread, |scratch| {
            run_tile(Tile {
                scratch,
                butteraugli_target,
                scale,
                xyb,
                rect_in: rect,
                rect_out: Rect::new(bx0, by0, bx1 - bx0, by1 - by0),
                aq_map,
                mask,
                mask1x1,
            })
        })
    };
    let status = run_on_pool_parts(pool, tiles, &prepare, &process_tile);
    // The scratch lives as long as the source's implementation object.
    for slot in scratch.into_inner() {
        imp.diff_buffer.push(slot.diff_buffer);
        imp.pre_erosion.push(slot.pre_erosion);
    }
    status?;

    blur1x1_masking(memory_manager, pool, mask1x1, rect)?;
    Ok(std::mem::take(&mut imp.aq_map))
}

/// AdjustQuantField: replace the whole quant_field in non-8x8 blocks with
/// the maximum of each 8x8 block, mixed with the mean at larger distances.
pub fn adjust_quant_field(
    ac_strategy: &AcStrategyImage,
    rect: Rect,
    butteraugli_target: f32,
    quant_field: &mut ImageF,
) -> Status {
    // Replace the whole quant_field in non-8x8 blocks with the maximum of each
    // 8x8 block.
    let stride = quant_field.pixels_per_row() as usize;

    // At low distances it is great to use max, but mean works better
    // at high distances. We interpolate between them for a distance
    // range.
    let mut mean_max_mixer = 1.0f32;
    {
        let limit = 1.54138f32;
        let mul = 0.56391f32;
        let min = 0.0f32;
        if butteraugli_target > limit {
            mean_max_mixer = mul_add_f32(-(butteraugli_target - limit), mul, mean_max_mixer);
            if mean_max_mixer < min {
                mean_max_mixer = min;
            }
        }
    }
    let xsize = quant_field.xsize();
    let ysize = quant_field.ysize();
    for y in 0..rect.ysize() {
        let ac_strategy_row = ac_strategy.const_rect_row(rect, y);
        let row_offset = (rect.y0() + y) * stride + rect.x0();
        let pixels = quant_field
            .pixels_mut()
            .expect("an allocated quant field has storage");
        let quant_row = &mut pixels[row_offset..];
        for x in 0..rect.xsize() {
            let acs = ac_strategy_row.get(x);
            if !acs.is_first_block() {
                continue;
            }
            if x + acs.covered_blocks_x() > xsize || y + acs.covered_blocks_y() > ysize {
                return Err(StatusCode::GenericError);
            }
            let mut max = quant_row[x];
            let mut mean = 0.0f32;
            for iy in 0..acs.covered_blocks_y() {
                for ix in 0..acs.covered_blocks_x() {
                    mean += quant_row[x + ix + iy * stride];
                    max = max_f32(quant_row[x + ix + iy * stride], max);
                }
            }
            mean /= (acs.covered_blocks_y() * acs.covered_blocks_x()) as f32;
            if acs.covered_blocks_y() * acs.covered_blocks_x() >= 4 {
                max *= mean_max_mixer;
                max = mul_add_f32(1.0 - mean_max_mixer, mean, max);
            }
            for iy in 0..acs.covered_blocks_y() {
                for ix in 0..acs.covered_blocks_x() {
                    quant_row[x + ix + iy * stride] = max;
                }
            }
        }
    }
    Ok(())
}

const DC_QUANT_POW: f32 = 0.83;
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
const DC_QUANT: f32 = 1.095924047623553;
const AC_QUANT: f32 = 0.765;

pub fn initial_quant_dc(butteraugli_target: f32) -> f32 {
    // Butteraugli target where non-linearity kicks in.
    let dc_mul = 0.3f64 as f32;
    let butteraugli_target_dc = max_f32(
        0.5f32 * butteraugli_target,
        min_f32(
            butteraugli_target,
            dc_mul * ((1.0f32 / dc_mul) * butteraugli_target).powf(DC_QUANT_POW),
        ),
    );
    // We want the maximum DC value to be at most 2**15 * kInvDCQuant / quant_dc.
    // The maximum DC value might not be in the kXybRange because of inverse
    // gaborish, so we add some slack to the maximum theoretical quant obtained
    // this way (64).
    min_f32(DC_QUANT / butteraugli_target_dc, 50.0)
}

/// InitialQuantField: the adaptive quantization map with its block masking
/// field `mask` and pixel masking field `mask1x1`.
pub fn initial_quant_field(
    butteraugli_target: f32,
    opsin: &Image3F,
    rect: Rect,
    pool: Option<&ThreadPool>,
    rescale: f32,
    mask: &mut ImageF,
    mask1x1: &mut ImageF,
) -> StatusOr<ImageF> {
    let quant_ac = AC_QUANT / butteraugli_target;
    // HWY_DYNAMIC_DISPATCH(AdaptiveQuantizationMap): the encoder's own
    // selection, off by default (port ADR 0004, "Encoder path").
    if let Some(target) = super::hwy::encoder_target() {
        return super::enc_adaptive_quantization_simd::adaptive_quantization_map_simd(
            target,
            butteraugli_target,
            opsin,
            rect,
            quant_ac * rescale,
            pool,
            mask,
            mask1x1,
        );
    }
    adaptive_quantization_map(
        butteraugli_target,
        opsin,
        rect,
        quant_ac * rescale,
        pool,
        mask,
        mask1x1,
    )
}

fn tile_dist_map(
    distmap: &ImageF,
    tile_size: i32,
    margin: i32,
    ac_strategy: &AcStrategyImage,
) -> StatusOr<ImageF> {
    let tile_xsize = (distmap.xsize() as i32 + tile_size - 1) / tile_size;
    let tile_ysize = (distmap.ysize() as i32 + tile_size - 1) / tile_size;
    let mm = distmap.memory_manager();
    let mut tile_distmap = ImageF::create_in(tile_xsize as usize, tile_ysize as usize, 0, mm)?;
    let distmap_stride = tile_distmap.pixels_per_row() as usize;
    for tile_y in 0..tile_ysize {
        let ac_strategy_row = ac_strategy.const_row(tile_y as usize, 0);
        let row_offset = tile_y as usize * distmap_stride;
        let pixels = tile_distmap
            .pixels_mut()
            .expect("allocated tile_distmap has storage");
        let dist_row = &mut pixels[row_offset..];
        for tile_x in 0..tile_xsize {
            let acs = ac_strategy_row.get(tile_x as usize);
            if !acs.is_first_block() {
                continue;
            }
            let this_tile_xsize = acs.covered_blocks_x() as i32 * tile_size;
            let this_tile_ysize = acs.covered_blocks_y() as i32 * tile_size;
            let y_begin = (tile_size * tile_y - margin).max(0);
            let y_end = (tile_size * tile_y + this_tile_ysize + margin).min(distmap.ysize() as i32);
            let x_begin = (tile_size * tile_x - margin).max(0);
            let x_end = (tile_size * tile_x + this_tile_xsize + margin).min(distmap.xsize() as i32);
            let mut dist_norm = 0.0f32;
            let mut pixels_sum = 0.0f64;
            for y in y_begin..y_end {
                let mut ymul = 1.0f32;
                const BORDER_MUL: f32 = 0.98;
                const CORNER_MUL: f32 = 0.7;
                if margin != 0 && (y == y_begin || y == y_end - 1) {
                    ymul = BORDER_MUL;
                }
                let row = distmap.row(y as usize);
                for x in x_begin..x_end {
                    let mut xmul = ymul;
                    if margin != 0 && (x == x_begin || x == x_end - 1) {
                        if xmul == 1.0 {
                            xmul = BORDER_MUL;
                        } else {
                            xmul = CORNER_MUL;
                        }
                    }
                    let mut v = row[x as usize];
                    v *= v;
                    v *= v;
                    v *= v;
                    v *= v;
                    dist_norm = mul_add_f32(xmul, v, dist_norm);
                    pixels_sum += f64::from(xmul);
                }
            }
            if pixels_sum == 0.0 {
                pixels_sum = 1.0;
            }
            const TILE_NORM: f32 = 1.2;
            // C++: kTileNorm * std::pow(dist_norm / pixels, 1.0f / 16.0f) promotes to f64.
            let tile_dist = (f64::from(TILE_NORM)
                * (f64::from(dist_norm) / pixels_sum).powf(f64::from(1.0f32 / 16.0f32)))
                as f32;
            let tx = tile_x as usize;
            dist_row[tx] = tile_dist;
            for iy in 0..acs.covered_blocks_y() {
                for ix in 0..acs.covered_blocks_x() {
                    dist_row[tx + distmap_stride * iy + ix] = tile_dist;
                }
            }
        }
    }
    Ok(tile_distmap)
}

/// # Safety
/// `cms` must satisfy the `cms_interface.h` contract.
unsafe fn roundtrip_image<'a>(
    frame_header: &super::frame_header::FrameHeader<'_>,
    opsin: &Image3F,
    enc_state: &mut super::enc_cache::PassesEncoderState<'a>,
    cms: &super::cms_interface::JxlCmsInterface,
    pool: Option<&ThreadPool>,
) -> StatusOr<super::image_bundle::ImageBundle<'a>> {
    use super::base::sync_cell::SyncRefCell;
    use super::dec_cache::PassesDecoderState;
    use super::enc_cache::initialize_passes_encoder_with_cms;
    use super::enc_modular::ModularFrameEncoder;
    use super::frame_dimensions::GROUP_DIM;
    use super::image_bundle::ImageBundle;

    let memory_manager = enc_state.shared.memory_manager();
    let shared_metadata = enc_state
        .shared
        .metadata
        .expect("source requires shared metadata");
    if !opsin.ysize().is_multiple_of(BLOCK_DIM) {
        return Err(StatusCode::GenericError);
    }

    let xsize_groups = opsin.xsize().div_ceil(GROUP_DIM);
    let ysize_groups = opsin.ysize().div_ceil(GROUP_DIM);
    let num_groups = xsize_groups * ysize_groups;

    let num_special_frames = enc_state.special_frames.len();
    let num_passes = enc_state.progressive_splitter.get_num_passes();
    let mut modular_frame_encoder =
        ModularFrameEncoder::create_in(memory_manager, frame_header, &enc_state.cparams, false)?;
    // SAFETY: Caller guarantees `cms` satisfies `cms_interface.h`.
    unsafe {
        initialize_passes_encoder_with_cms(
            frame_header,
            opsin,
            Rect::new(0, 0, opsin.xsize(), opsin.ysize()),
            cms,
            pool,
            enc_state,
            &mut modular_frame_encoder,
            None,
        )
    }?;

    let decoded = SyncRefCell::new(ImageBundle::new_in(
        memory_manager,
        Some(&shared_metadata.m),
    ));
    let mut dec_state: PassesDecoderState<'a, '_> = PassesDecoderState::new_in(memory_manager);
    dec_state
        .output_encoding_info
        .set_from_metadata(shared_metadata)?;
    // Preserve `coeff_order_size` and `dc_frames`: in the source `dec_state->shared`
    // borrows `enc_state->shared`, while `InitForAC` and DC-frame output mutate
    // `dec_state->shared_storage` without affecting `enc_state->shared`.
    let saved_coeff_order_size = enc_state.shared.coeff_order_size;
    let saved_dc_frames = std::mem::replace(
        &mut enc_state.shared.dc_frames,
        dec_state.shared_storage.dc_frames.clone(),
    );
    std::mem::swap(&mut dec_state.shared_storage, &mut enc_state.shared);

    let result = roundtrip_with_state(
        frame_header,
        shared_metadata,
        opsin.xsize(),
        opsin.ysize(),
        num_passes,
        num_groups,
        &decoded,
        &mut dec_state,
        &enc_state.coeffs,
        pool,
    );
    dec_state.render_pipeline = None;
    std::mem::swap(&mut dec_state.shared_storage, &mut enc_state.shared);
    enc_state.shared.coeff_order_size = saved_coeff_order_size;
    enc_state.shared.dc_frames = saved_dc_frames;
    drop(dec_state);
    result?;

    enc_state.special_frames.truncate(num_special_frames);
    Ok(decoded.into_inner())
}

#[allow(
    clippy::too_many_arguments,
    reason = "Internal borrow-splitting helper."
)]
fn roundtrip_with_state<'a, 'p>(
    frame_header: &'p super::frame_header::FrameHeader<'_>,
    shared_metadata: &'a super::image_metadata::CodecMetadata,
    opsin_xsize: usize,
    opsin_ysize: usize,
    num_passes: usize,
    num_groups: usize,
    decoded: &'p super::base::sync_cell::SyncRefCell<super::image_bundle::ImageBundle<'a>>,
    dec_state: &mut super::dec_cache::PassesDecoderState<'a, 'p>,
    coeffs: &[Option<Box<super::dct_util::AcImage>>],
    pool: Option<&ThreadPool>,
) -> Status
where
    'a: 'p,
{
    use super::dec_cache::PipelineOptions;
    use super::image_ops::fill_plane;
    use super::render_pipeline::simple_render_pipeline::RenderPipelineInput;

    dec_state.init(frame_header)?;
    dec_state.init_for_ac(num_passes)?;
    let memory_manager = dec_state.memory_manager();
    let num_extra_channels = shared_metadata.m.num_extra_channels as usize;
    {
        let mut decoded = decoded.borrow_mut();
        decoded.origin = frame_header.frame_origin;
        let mut tmp = Some(Image3F::create_in(
            opsin_xsize,
            opsin_ysize,
            memory_manager,
        )?);
        decoded.set_from_image(&mut tmp, &dec_state.output_encoding_info.color_encoding)?;
    }

    let options = PipelineOptions {
        use_slow_render_pipeline: false,
        coalescing: false,
        render_spotcolors: false,
        render_noise: false,
    };
    // SAFETY: Init cleared the main and extra outputs and SetFromMetadata
    // leaves cms_set false, matching ReconstructImage.
    unsafe { dec_state.prepare_pipeline(frame_header, &shared_metadata.m, decoded, options) }?;

    let fill_extra_channels = |_group: usize, input: &mut RenderPipelineInput<'_, '_>| {
        for c in 0..num_extra_channels {
            let (plane, rect) = input.get_buffer_mut(3 + c);
            fill_plane(0.0f32, plane, rect);
        }
    };
    super::enc_heuristics_ar::run_roundtrip_groups(
        frame_header,
        coeffs,
        dec_state,
        num_groups,
        pool,
        &fill_extra_channels,
    )
}

const DEFAULT_BUTTERAUGLI_ITERS: i32 = 2;
const MAX_BUTTERAUGLI_ITERS: i32 = 4;

/// # Safety
/// `cms` must satisfy the `cms_interface.h` contract.
#[allow(clippy::too_many_arguments, reason = "Matches C++ signature.")]
unsafe fn find_best_quantization(
    frame_header: &super::frame_header::FrameHeader<'_>,
    linear: &Image3F,
    opsin: &Image3F,
    quant_field: &mut ImageF,
    enc_state: &mut super::enc_cache::PassesEncoderState<'_>,
    cms: &super::cms_interface::JxlCmsInterface,
    pool: Option<&ThreadPool>,
    mut aux_out: Option<&mut super::enc_aux_out::AuxOut>,
) -> Status {
    use super::base::float::mul_add_f64;
    use super::butteraugli::ButteraugliParams;
    use super::common::SpeedTier;
    use super::enc_butteraugli_comparator::JxlButteraugliComparator;
    use super::enc_comparator::Comparator;
    use super::image_ops::{copy_image_to, image_min_max_f32, scale_image_f32};

    let resampling = enc_state.cparams.resampling;
    let butteraugli_target = enc_state.cparams.butteraugli_distance;
    let original_butteraugli = enc_state.cparams.original_butteraugli_distance;
    let speed_tier = enc_state.cparams.speed_tier;
    if resampling > 1 && f64::from(original_butteraugli) <= 4.0 * resampling as f64 {
        return Ok(());
    }
    let mm = enc_state.shared.memory_manager();
    let mut params = ButteraugliParams::default();
    let meta = frame_header
        .nonserialized_metadata
        .expect("frame_header metadata");
    let tf = meta.m.color_encoding.tf();
    params.intensity_target = if tf.is_pq() || tf.is_hlg() {
        meta.m.intensity_target()
    } else {
        80.0
    };
    let mut comparator = JxlButteraugliComparator::new(params, cms);
    comparator.set_linear_reference_image(linear)?;
    let lower_is_better = comparator.good_quality_score() < comparator.bad_quality_score();
    let initial_quant_dc = initial_quant_dc(butteraugli_target);
    let qf_rect = Rect::new(0, 0, quant_field.xsize(), quant_field.ysize());
    adjust_quant_field(
        &enc_state.shared.ac_strategy,
        qf_rect,
        original_butteraugli,
        quant_field,
    )?;

    let mut tile_distmap;
    let mut initial_quant_field =
        ImageF::create_in(quant_field.xsize(), quant_field.ysize(), 0, mm)?;
    copy_image_to(quant_field, &mut initial_quant_field)?;

    let (initial_qf_min, initial_qf_max) = image_min_max_f32(&initial_quant_field);
    let initial_qf_ratio = initial_qf_max / initial_qf_min;
    let qf_max_deviation_low = (250.0f32 / initial_qf_ratio).sqrt();
    let mut asymmetry = 2.0f32;
    if qf_max_deviation_low < asymmetry {
        asymmetry = qf_max_deviation_low;
    }
    let qf_lower = initial_qf_min / (asymmetry * qf_max_deviation_low);
    let qf_higher = initial_qf_max * (qf_max_deviation_low / asymmetry);

    if qf_higher / qf_lower >= 253.0 {
        return Err(StatusCode::GenericError);
    }

    const ORIGINAL_COMPARISON_ROUND: i32 = 1;
    let iters = if speed_tier <= SpeedTier::Tortoise {
        MAX_BUTTERAUGLI_ITERS
    } else {
        DEFAULT_BUTTERAUGLI_ITERS
    };

    for i in 0..=iters {
        enc_state.shared.quantizer.set_quant_field(
            &enc_state.shared.matrices,
            initial_quant_dc,
            quant_field,
            Some(&mut enc_state.shared.raw_quant_field),
        )?;
        // SAFETY: Caller guarantees cms contract.
        let dec_linear = unsafe { roundtrip_image(frame_header, opsin, enc_state, cms, pool)? };
        let mut score = 0.0f32;
        let mut diffmap = ImageF::default();
        // SAFETY: Caller guarantees cms contract.
        unsafe {
            comparator.compare_with(&dec_linear, Some(&mut diffmap), Some(&mut score))?;
        }
        if !lower_is_better {
            score = -score;
            scale_image_f32(-1.0, &mut diffmap);
        }
        let _ = score;
        tile_distmap = tile_dist_map(&diffmap, 8 * resampling, 0, &enc_state.shared.ac_strategy)?;
        if let Some(aux) = aux_out.as_deref_mut() {
            aux.num_butteraugli_iters += 1;
        }
        if i == iters {
            break;
        }

        const K_POW: [f64; 8] = [0.2, 0.2, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        const K_POW_MOD: [f64; 8] = [0.0; 8];
        let qf_xsize = quant_field.xsize();
        let qf_ysize = quant_field.ysize();
        if i == ORIGINAL_COMPARISON_ROUND {
            let k_init_mul = 0.6f64;
            let k_one_minus_init_mul = 1.0 - k_init_mul;
            for y in 0..qf_ysize {
                let row_q = quant_field.row_mut(y);
                let row_init = initial_quant_field.row(y);
                for x in 0..qf_xsize {
                    let clamp = mul_add_f64(
                        k_one_minus_init_mul,
                        f64::from(row_q[x]),
                        k_init_mul * f64::from(row_init[x]),
                    );
                    if f64::from(row_q[x]) < clamp {
                        row_q[x] = clamp as f32;
                        if row_q[x] > qf_higher {
                            row_q[x] = qf_higher;
                        }
                        if row_q[x] < qf_lower {
                            row_q[x] = qf_lower;
                        }
                    }
                }
            }
        }

        let mut cur_pow = 0.0f64;
        if i < 7 {
            cur_pow =
                K_POW[i as usize] + (f64::from(original_butteraugli) - 1.0) * K_POW_MOD[i as usize];
            if cur_pow < 0.0 {
                cur_pow = 0.0;
            }
        }
        let inv_global_scale = enc_state.shared.quantizer.inv_global_scale();
        let quant_scale = enc_state.shared.quantizer.scale();
        if cur_pow == 0.0 {
            for y in 0..qf_ysize {
                let row_dist = tile_distmap.row(y);
                let row_q = quant_field.row_mut(y);
                for x in 0..qf_xsize {
                    let diff = row_dist[x] / original_butteraugli;
                    if diff > 1.0 {
                        let old = row_q[x];
                        row_q[x] *= diff;
                        let qf_old = (old * inv_global_scale).round() as i32;
                        let qf_new = (row_q[x] * inv_global_scale).round() as i32;
                        if qf_old == qf_new {
                            row_q[x] = old + quant_scale;
                        }
                    }
                    if row_q[x] > qf_higher {
                        row_q[x] = qf_higher;
                    }
                    if row_q[x] < qf_lower {
                        row_q[x] = qf_lower;
                    }
                }
            }
        } else {
            for y in 0..qf_ysize {
                let row_dist = tile_distmap.row(y);
                let row_q = quant_field.row_mut(y);
                for x in 0..qf_xsize {
                    let diff = row_dist[x] / original_butteraugli;
                    if diff <= 1.0 {
                        row_q[x] = (f64::from(row_q[x]) * f64::from(diff).powf(cur_pow)) as f32;
                    } else {
                        let old = row_q[x];
                        row_q[x] *= diff;
                        let qf_old = (old * inv_global_scale).round() as i32;
                        let qf_new = (row_q[x] * inv_global_scale).round() as i32;
                        if qf_old == qf_new {
                            row_q[x] = old + quant_scale;
                        }
                    }
                    if row_q[x] > qf_higher {
                        row_q[x] = qf_higher;
                    }
                    if row_q[x] < qf_lower {
                        row_q[x] = qf_lower;
                    }
                }
            }
        }
    }

    enc_state.shared.quantizer.set_quant_field(
        &enc_state.shared.matrices,
        initial_quant_dc,
        quant_field,
        Some(&mut enc_state.shared.raw_quant_field),
    )?;
    Ok(())
}

/// # Safety
/// `cms` must satisfy the `cms_interface.h` contract.
unsafe fn find_best_quantization_max_error(
    frame_header: &super::frame_header::FrameHeader<'_>,
    opsin: &Image3F,
    quant_field: &mut ImageF,
    enc_state: &mut super::enc_cache::PassesEncoderState<'_>,
    cms: &super::cms_interface::JxlCmsInterface,
    pool: Option<&ThreadPool>,
) -> Status {
    let initial_quant_dc = 16.0f32 * (0.1f32 / enc_state.cparams.butteraugli_distance).sqrt();
    let qf_rect = Rect::new(0, 0, quant_field.xsize(), quant_field.ysize());
    adjust_quant_field(
        &enc_state.shared.ac_strategy,
        qf_rect,
        enc_state.cparams.original_butteraugli_distance,
        quant_field,
    )?;

    let inv_max_err = [
        1.0f32 / enc_state.cparams.max_error[0],
        1.0f32 / enc_state.cparams.max_error[1],
        1.0f32 / enc_state.cparams.max_error[2],
    ];

    for _ in 0..=MAX_BUTTERAUGLI_ITERS {
        enc_state.shared.quantizer.set_quant_field(
            &enc_state.shared.matrices,
            initial_quant_dc,
            quant_field,
            Some(&mut enc_state.shared.raw_quant_field),
        )?;
        // SAFETY: Caller guarantees cms contract.
        let decoded = unsafe { roundtrip_image(frame_header, opsin, enc_state, cms, pool)? };
        let xsize_blocks = enc_state.shared.frame_dim.xsize_blocks;
        let ysize_blocks = enc_state.shared.frame_dim.ysize_blocks;
        for by in 0..ysize_blocks {
            let ac_strategy_row = enc_state.shared.ac_strategy.const_row(by, 0);
            for bx in 0..xsize_blocks {
                let acs = ac_strategy_row.get(bx);
                if !acs.is_first_block() {
                    continue;
                }
                let mut max_error = 0.0f32;
                for (c, &inv_err) in inv_max_err.iter().enumerate() {
                    for y in (by * BLOCK_DIM)..((by + acs.covered_blocks_y()) * BLOCK_DIM) {
                        if y >= decoded.ysize() {
                            continue;
                        }
                        let in_row = opsin.plane_row(c, y);
                        let dec_row = decoded.color().plane_row(c, y);
                        for x in (bx * BLOCK_DIM)..((bx + acs.covered_blocks_x()) * BLOCK_DIM) {
                            if x >= decoded.xsize() {
                                continue;
                            }
                            max_error =
                                max_f32((in_row[x] - dec_row[x]).abs() * inv_err, max_error);
                        }
                    }
                }
                let qf_mul = if max_error < 0.5 {
                    max_error * 2.0
                } else if max_error > 1.0 {
                    max_error
                } else {
                    1.0
                };
                for qy in by..(by + acs.covered_blocks_y()) {
                    let quant_field_row = quant_field.row_mut(qy);
                    for qv in &mut quant_field_row[bx..(bx + acs.covered_blocks_x())] {
                        *qv *= qf_mul;
                    }
                }
            }
        }
    }

    enc_state.shared.quantizer.set_quant_field(
        &enc_state.shared.matrices,
        initial_quant_dc,
        quant_field,
        Some(&mut enc_state.shared.raw_quant_field),
    )?;
    Ok(())
}

/// `FindBestQuantizer` from `lib/jxl/enc_adaptive_quantization.cc`.
///
/// # Safety
/// `cms` must satisfy the `cms_interface.h` contract.
#[allow(clippy::too_many_arguments, reason = "Matches C++ signature.")]
pub unsafe fn find_best_quantizer(
    frame_header: &super::frame_header::FrameHeader<'_>,
    linear: Option<&Image3F>,
    opsin: &Image3F,
    quant_field: &mut ImageF,
    enc_state: &mut super::enc_cache::PassesEncoderState<'_>,
    cms: &super::cms_interface::JxlCmsInterface,
    pool: Option<&ThreadPool>,
    aux_out: Option<&mut super::enc_aux_out::AuxOut>,
    _rescale: f64,
) -> Status {
    if enc_state.cparams.max_error_mode {
        // SAFETY: Caller guarantees cms contract.
        unsafe {
            find_best_quantization_max_error(
                frame_header,
                opsin,
                quant_field,
                enc_state,
                cms,
                pool,
            )?;
        }
    } else if let Some(linear) = linear
        && enc_state.cparams.speed_tier <= super::common::SpeedTier::Kitten
    {
        // SAFETY: Caller guarantees cms contract.
        unsafe {
            find_best_quantization(
                frame_header,
                linear,
                opsin,
                quant_field,
                enc_state,
                cms,
                pool,
                aux_out,
            )?;
        }
    }
    Ok(())
}
