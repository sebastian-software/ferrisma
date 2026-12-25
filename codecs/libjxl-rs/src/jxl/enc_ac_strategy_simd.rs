// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
//! The `HWY_NAMESPACE` part of lib/jxl/enc_ac_strategy.cc (the
//! `ProcessRectACS` export) for the NEON and AVX2 targets (port ADR 0004,
//! "Encoder path"), written once against [`SimdF32`]: EstimateEntropy,
//! FindBest8x8Transform, TryMergeAcs, FindBestFirstLevelDivisionForSquare
//! and ProcessRectACS. MultiBlockTransformCrossesHorizontalBoundary,
//! MultiBlockTransformCrossesVerticalBoundary, SetEntropyForTransform and
//! AcsSquare/AcsVerticalSplit/AcsHorizontalSplit have no floating-point or
//! vector code; they are the scalar translation's (`enc_ac_strategy`).
//! Inside `HWY_NAMESPACE` the transforms are the in-namespace SIMD
//! TransformFromPixels (`enc_transforms_simd`) and TransformToPixels
//! (`dec_transforms_simd`), and FastPowf is fast_math-inl.h's one-lane
//! vector form (`simd_transfer`). Compare these functions only with the
//! original's SIMD build at the same target; the scalar (HWY_SCALAR)
//! translation stays in `enc_ac_strategy`.
//!
//! `HWY_FULL(float)` and `HWY_CAPPED(float, 8)` are the same descriptor on
//! both targets (four NEON, eight AVX2 lanes), so EstimateEntropy's masking
//! loop uses `D` as well; its bound `x + ix * 8 + dx + Lanes(df8) <=
//! mask1x1_xsize` and the vector accumulators with their `SumOfLanes`
//! follow the lane count, so NEON and AVX2 give different words by design.
//!
//! The scalar statements inside `HWY_NAMESPACE` carry FMA on both targets
//! (the target attributes include it), so the contraction sites that the
//! scalar translation fuses only on AArch64 (`mul_add_f32`) are fused here
//! on x86-64 too: EstimateEntropy's `quant_norm16 += qval * qval` and its
//! three `entropy += a * b` statements, FindBest8x8Transform's two
//! `entropy_mul` adjustments, and the inlined `YtoXRatio`/`YtoBRatio` of
//! ProcessRectACS (`y_to_x_ratio_simd`, as in the SIMD ComputeCoefficients).
//! `pow(float, float)` is the host `powf` and the static `pow(double,
//! double)` channel weights the host `pow`, as in the scalar translation.
use super::ac_strategy::{AcStrategy, AcStrategyImage, AcStrategyType, MAX_COEFF_AREA};
use super::base::bits::ceil_log2_nonzero;
use super::base::float::max_f32;
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode};
use super::chroma_from_luma::{COLOR_TILE_DIM_IN_BLOCKS, ColorCorrelationMap};
use super::common::SpeedTier;
use super::dec_transforms_simd::transform_to_pixels_d;
use super::enc_ac_strategy::{
    AcsConfig, acs_horizontal_split, acs_square, acs_vertical_split, min_cpp,
    multi_block_transform_crosses_horizontal_boundary,
    multi_block_transform_crosses_vertical_boundary, set_entropy_for_transform,
};
use super::enc_params::CompressParams;
use super::enc_transforms_simd::{
    SubBlockDcts, transform_from_pixels_d, transform_from_pixels_sharing_d,
};
use super::frame_dimensions::{BLOCK_DIM, DCT_BLOCK_SIZE};
use super::hwy::{Kernel, SimdF32, Target, dispatch};
use super::render_pipeline::simd_transfer::fast_powf;

/// `quant_norm16` of EstimateEntropy: the block's quantization, from the quant
/// field of the 8x8 blocks it covers.
#[inline(always)]
fn quant_norm16_d<D: SimdF32>(
    d: D,
    acs: &AcStrategy,
    x: usize,
    y: usize,
    config: &AcsConfig<'_>,
) -> f32 {
    let num_blocks = acs.covered_blocks_x() * acs.covered_blocks_y();
    // avoid large blocks when there is a lot going on in red-green.
    if num_blocks == 1 {
        // When it is only one 8x8, we don't need aggregation of values.
        config.quant(x / 8, y / 8)
    } else if num_blocks == 2 {
        // Taking max instead of 8th norm seems to work
        // better for smallest blocks up to 16x8. Jyrki couldn't get
        // improvements in trying the same for 16x16 blocks.
        if acs.covered_blocks_y() == 2 {
            max_f32(config.quant(x / 8, y / 8), config.quant(x / 8, y / 8 + 1))
        } else {
            max_f32(config.quant(x / 8, y / 8), config.quant(x / 8 + 1, y / 8))
        }
    } else {
        // Load QF value, calculate empirical heuristic on masking field
        // for weighting the information loss. Information loss manifests
        // itself as ringing, and masking could hide it.
        let mut quant_norm16 = 0.0f32;
        for iy in 0..acs.covered_blocks_y() {
            for ix in 0..acs.covered_blocks_x() {
                let mut qval = config.quant(x / 8 + ix, y / 8 + iy);
                qval *= qval;
                qval *= qval;
                qval *= qval;
                // `quant_norm16 += qval * qval`, contracted on both targets.
                quant_norm16 = qval.mul_add(qval, quant_norm16);
            }
        }
        quant_norm16 /= num_blocks as f32;
        // The in-namespace FastPowf(float, float): HWY_CAPPED(float, 1).
        d.get_lane(fast_powf(d, d.set(quant_norm16), d.set(1.0f32 / 16.0f32)))
    }
}

/// The vector accumulators of EstimateEntropy's coefficient loop.
struct CoefficientSums<D: SimdF32> {
    d: D,
    entropy_v: D::V,
    nzeros_v: D::V,
}
impl<D: SimdF32> CoefficientSums<D> {
    #[inline(always)]
    fn new(d: D) -> Self {
        Self {
            d,
            entropy_v: d.zero(),
            nzeros_v: d.zero(),
        }
    }
    /// One vector of the loop; returns the weighted quantization error.
    #[inline(always)]
    fn add(&mut self, input: D::V, in_y: D::V, im: D::V, m: D::V, quant: D::V) -> D::V {
        let d = self.d;
        let val = d.mul(d.sub(input, in_y), d.mul(im, quant));
        let rval = d.round(val);
        let diff = d.sub(val, rval);
        let q = d.abs(rval);
        let q_is_zero = d.eq(q, d.zero());
        // We used to have q * C here, but that cost model seems to
        // be punishing large values more than necessary. Sqrt tries
        // to avoid large values less aggressively.
        self.entropy_v = d.add(d.sqrt(q), self.entropy_v);
        self.nzeros_v = d.add(self.nzeros_v, d.if_then_zero_else(q_is_zero, d.set(1.0)));
        d.mul(m, diff)
    }
    #[inline(always)]
    fn bits(self) -> ChannelBits {
        let d = self.d;
        ChannelBits {
            root_sum: d.get_lane(d.sum_of_lanes(self.entropy_v)),
            num_nzeros: d.get_lane(d.sum_of_lanes(self.nzeros_v)) as usize,
        }
    }
}

/// What one channel's coefficients add to the entropy.
#[derive(Clone, Copy)]
struct ChannelBits {
    root_sum: f32,
    num_nzeros: usize,
}
impl ChannelBits {
    /// The cheapest channel: every coefficient quantizes to zero.
    const NONE: Self = Self {
        root_sum: 0.0,
        num_nzeros: 0,
    };
    #[inline(always)]
    fn add_to(self, entropy: f32, config: &AcsConfig<'_>) -> f32 {
        // `entropy += config.cost_delta * GetLane(...)`, contracted.
        let entropy = config.cost_delta.mul_add(self.root_sum, entropy);
        // Add #bit of num_nonzeros, as an estimate of the cost for encoding the
        // number of non-zeros of the block.
        let nbits = ceil_log2_nonzero(self.num_nzeros + 1) + 1;
        // Also add #bit of #bit of num_nonzeros, to estimate the ANS cost, with a
        // bias.
        config
            .zeros_mul
            .mul_add((ceil_log2_nonzero(nbits + 17) + nbits) as f32, entropy)
    }
}

/// The factor on the X channel (red-green) of a multiblock transform: we
/// often see ringing in the large blocks. Let's punish that more here.
#[inline(always)]
fn red_green_weight(num_blocks: usize) -> f32 {
    (1.0 + 3.0f64.min(num_blocks as f64 / 8.0)) as f32
}

/// Channel `c`'s part of the information loss: `pixels` is the transformed
/// quantization error of the block at (`x`, `y`).
#[inline(always)]
fn channel_loss_d<D: SimdF32>(
    d: D,
    acs: &AcStrategy,
    c: usize,
    x: usize,
    y: usize,
    config: &AcsConfig<'_>,
    pixels: &[f32],
) -> D::V {
    let masku_lut = [12.0f32, 0.0, 4.0];
    let masku_off = d.set(masku_lut[c]);
    let mut lossc = d.zero();
    let stride = acs.covered_blocks_x() * BLOCK_DIM;
    for iy in 0..acs.covered_blocks_y() {
        for ix in 0..acs.covered_blocks_x() {
            for dy in 0..BLOCK_DIM {
                let (mask_x, mask_y) = (x + ix * BLOCK_DIM, y + iy * BLOCK_DIM + dy);
                if mask_y >= config.mask1x1_ysize || mask_x + D::LANES > config.mask1x1_xsize {
                    continue;
                }
                // The vectors that lie entirely within the masking field.
                let width = (config.mask1x1_xsize - mask_x).min(BLOCK_DIM) / D::LANES * D::LANES;
                let row = &pixels[(iy * BLOCK_DIM + dy) * stride + ix * BLOCK_DIM..][..width];
                let mask = &config.masking_ptr1x1(mask_x, mask_y)[..width];
                for (input, mask) in row.chunks_exact(D::LANES).zip(mask.chunks_exact(D::LANES)) {
                    let masku = d.add(d.load(mask), masku_off);
                    let mut input = d.mul(masku, d.load(input));
                    input = d.mul(input, input);
                    input = d.mul(input, input);
                    input = d.mul(input, input);
                    lossc = d.add(lossc, input);
                }
            }
        }
    }
    // `static const double kChannelMul[3]` in the source: the same
    // `pow` calls, made once rather than on every call.
    static CHANNEL_MUL: std::sync::OnceLock<[f64; 3]> = std::sync::OnceLock::new();
    let channel_mul =
        CHANNEL_MUL.get_or_init(|| [8.2f64.powf(8.0), 1.0f64.powf(8.0), 1.03f64.powf(8.0)]);
    d.mul(d.set(channel_mul[c] as f32), lossc)
}

/// The end of EstimateEntropy: the weighted entropy plus the summed loss.
#[inline(always)]
fn total_cost(
    config: &AcsConfig<'_>,
    entropy: f32,
    loss: f32,
    num_coeffs: usize,
    quant_norm16: f32,
) -> f32 {
    let loss_scalar =
        (loss / num_coeffs as f32).powf(1.0f32 / 8.0) * num_coeffs as f32 / quant_norm16;
    config.info_loss_multiplier.mul_add(loss_scalar, entropy)
}

/// EstimateEntropy; the contract of
/// [`super::enc_ac_strategy::estimate_entropy`].
#[expect(clippy::too_many_arguments, reason = "mirrors the source signature")]
#[inline(always)]
pub fn estimate_entropy_d<D: SimdF32>(
    d: D,
    acs: &AcStrategy,
    entropy_mul: f32,
    x: usize,
    y: usize,
    config: &AcsConfig<'_>,
    cmap_factors: &[f32; 3],
    block: &mut [f32],
    full_scratch_space: &mut [f32],
    _quantized: &mut [u32],
    entropy: &mut f32,
) -> Status {
    *entropy = 0.0;
    let (mem, scratch_space) = full_scratch_space.split_at_mut(MAX_COEFF_AREA);
    let size = (1usize << acs.log2_covered_blocks()) * DCT_BLOCK_SIZE;

    // Apply transform.
    for c in 0..3 {
        let block_c = &mut block[size * c..];
        transform_from_pixels_d(
            d,
            acs.strategy(),
            config.pixel(c, x, y),
            config.src_stride,
            block_c,
            scratch_space,
        );
    }

    let num_blocks = acs.covered_blocks_x() * acs.covered_blocks_y();
    let quant_norm16 = quant_norm16_d(d, acs, x, y, config);
    let quant = d.set(quant_norm16);

    // Compute entropy.
    // HWY_CAPPED(float, 8) is `d` on both targets (see the module comment).
    let mut loss = d.zero();
    for c in 0..3 {
        let inv_matrix = config.dequant.inv_matrix(acs.strategy(), c);
        let matrix = config.dequant.matrix(acs.strategy(), c);
        let cmap_factor = d.set(cmap_factors[c]);

        let mut sums = CoefficientSums::new(d);
        // The channel's coefficients, the Y channel's, both matrices and
        // `mem`, sliced once to `num_blocks * kDCTBlockSize` (a whole number
        // of vectors), so that the loop's loads and stores need no
        // per-vector bounds checks; the same lanes in the original's order.
        let n = num_blocks * DCT_BLOCK_SIZE;
        let lanes = block[c * size..][..n]
            .chunks_exact(D::LANES)
            .zip(block[size..][..n].chunks_exact(D::LANES))
            .zip(inv_matrix[..n].chunks_exact(D::LANES))
            .zip(matrix[..n].chunks_exact(D::LANES))
            .zip(mem[..n].chunks_exact_mut(D::LANES));
        for ((((in_c, in_yc), im_v), m_v), mem_v) in lanes {
            let in_y = d.mul(d.load(in_yc), cmap_factor);
            let error = sums.add(d.load(in_c), in_y, d.load(im_v), d.load(m_v), quant);
            d.store(error, mem_v);
        }

        transform_to_pixels_d(
            d,
            acs.strategy(),
            mem,
            block,
            acs.covered_blocks_x() * 8,
            scratch_space,
        );
        loss = d.add(loss, channel_loss_d(d, acs, c, x, y, config, block));
        *entropy = sums.bits().add_to(*entropy, config);
        if c == 0 && num_blocks >= 2 {
            let w = red_green_weight(num_blocks);
            *entropy *= w;
            loss = d.mul(loss, d.set(w));
        }
    }
    *entropy = total_cost(
        config,
        *entropy * entropy_mul,
        d.get_lane(d.sum_of_lanes(loss)),
        num_blocks * DCT_BLOCK_SIZE,
        quant_norm16,
    );
    Ok(())
}

/// What ProcessRectACS knows about a candidate's cost: all of it, or only
/// that it is at least `value`.
#[derive(Clone, Copy)]
struct Cost {
    value: f32,
    exact: bool,
}
impl Cost {
    const UNKNOWN: Self = Self {
        value: f32::NEG_INFINITY,
        exact: false,
    };
    fn at_least(value: f32) -> Self {
        Self {
            value,
            exact: false,
        }
    }
}

/// ProcessRectACS's shortcuts for one rect. They leave every decision and
/// every stored entropy estimate as in the original's exhaustive search and
/// change only what the block and scratch memory holds afterwards:
///
/// - The floating merges ask for the halves of a square that an earlier,
///   overlapping square has already evaluated. A cost depends only on the
///   strategy, the position within the rect and the strategy's multiplier,
///   which is the same for all of them, so it is kept.
/// - A candidate only matters if it costs less than what it would replace.
///   Every term of the cost is non-negative and every rounded operation that
///   sums them is monotone, so a partial sum that reaches that limit settles
///   the comparison.
struct Shortcuts {
    /// Whether the second argument holds: it needs ordinary numbers, since a
    /// NaN that a skipped term would have contributed changes comparisons.
    bounded: bool,
    halves: [[Cost; 64]; 4],
    /// The multiplier behind each of the `halves`, NaN before the first cost.
    half_muls: [f32; 4],
    /// The channels' DCTs that the 8x8 transforms of one block share.
    sub_blocks: [SubBlockDcts; 3],
}
impl Shortcuts {
    fn new(config: &AcsConfig<'_>, rect: Rect) -> Self {
        Self {
            bounded: rect_is_ordinary(config, rect),
            halves: [[Cost::UNKNOWN; 64]; 4],
            half_muls: [f32::NAN; 4],
            sub_blocks: [const { SubBlockDcts::UNKNOWN }; 3],
        }
    }
}

/// Where [`Shortcuts::halves`] keeps a strategy's costs: the ones that
/// FindBestFirstLevelDivisionForSquare splits its floating squares into.
fn half_index(strategy: AcStrategyType) -> Option<usize> {
    match strategy {
        AcStrategyType::DCT16X8 => Some(0),
        AcStrategyType::DCT8X16 => Some(1),
        AcStrategyType::DCT32X16 => Some(2),
        AcStrategyType::DCT16X32 => Some(3),
        _ => None,
    }
}

/// Whether all samples, quant field values and masks of the rect are finite
/// and of a magnitude that keeps [`estimate_entropy_below_d`] clear of NaN.
fn rect_is_ordinary(config: &AcsConfig<'_>, rect: Rect) -> bool {
    // Without the sign, the order of the words is that of the numbers, with
    // infinity and NaN behind them.
    let word = |v: &f32| v.abs().to_bits() as i32;
    let ordinary = |row: &[f32]| row.iter().fold(0, |max, v| word(v).max(max)) <= word(&1e9);
    let (x0, xsize) = (rect.x0() * BLOCK_DIM, rect.xsize() * BLOCK_DIM);
    let mask_xsize = config.mask1x1_xsize.saturating_sub(x0).min(xsize);
    let positive = |v: f32| v > 0.0 && v <= 1e9;
    positive(config.cost_delta)
        && positive(config.zeros_mul)
        && positive(config.info_loss_multiplier)
        && (rect.y0()..rect.y0() + rect.ysize()).all(|by| {
            (rect.x0()..rect.x0() + rect.xsize())
                // The 16th power of these values stays a normal number.
                .all(|bx| (1e-2..=1e2).contains(&config.quant(bx, by)))
                && (by * BLOCK_DIM..(by + 1) * BLOCK_DIM).all(|y| {
                    (0..3).all(|c| ordinary(&config.pixel(c, x0, y)[..xsize]))
                        && (mask_xsize == 0
                            || y >= config.mask1x1_ysize
                            || ordinary(&config.masking_ptr1x1(x0, y)[..mask_xsize]))
                })
        })
}

/// Whether `entropy` (already weighted by the strategy's multiplier) and
/// `loss`, both possibly partial sums, make EstimateEntropy's result at least
/// `limit`. May answer `false` when they do; a NaN `limit` is never reached.
///
/// Solves the last statements of EstimateEntropy for the loss, in binary64 and
/// with a margin far above the rounding errors of `powf` and the products.
#[inline(always)]
fn reaches(
    limit: f32,
    entropy: f32,
    loss: f32,
    config: &AcsConfig<'_>,
    num_coeffs: usize,
    quant_norm16: f32,
) -> bool {
    if entropy >= limit {
        return true;
    }
    let n = num_coeffs as f64;
    let root = (f64::from(limit) - f64::from(entropy)) * f64::from(quant_norm16)
        / (f64::from(config.info_loss_multiplier) * n);
    let square = root * root;
    let fourth = square * square;
    // A loss below the normal numbers has no bounded relative error.
    loss > 1e-30 && f64::from(loss) >= fourth * fourth * n * 1.001
}

/// The sum of the channels' losses and lanes, in the original's order.
#[inline(always)]
fn weighted_loss_d<D: SimdF32>(d: D, losses: &[D::V; 3], x_weight: f32) -> f32 {
    let loss = d.mul(losses[0], d.set(x_weight));
    d.get_lane(d.sum_of_lanes(d.add(d.add(loss, losses[1]), losses[2])))
}

/// EstimateEntropy for a caller that only acts on a cost below `limit`: the
/// exact cost, or a lower bound that is not below `limit` as soon as one is
/// known. A NaN `limit` always gives the exact cost.
///
/// The channels go from the one that settles most comparisons to the one that
/// settles fewest: Y, whose coefficients the others need anyway, B, X.
#[expect(clippy::too_many_arguments, reason = "EstimateEntropy's arguments")]
#[inline(always)]
fn estimate_entropy_below_d<D: SimdF32>(
    d: D,
    acs: &AcStrategy,
    entropy_mul: f32,
    x: usize,
    y: usize,
    config: &AcsConfig<'_>,
    cmap_factors: &[f32; 3],
    limit: f32,
    sub_blocks: &mut [SubBlockDcts; 3],
    block: &mut [f32],
    full_scratch_space: &mut [f32],
) -> Cost {
    let strategy = acs.strategy();
    let num_blocks = acs.covered_blocks_x() * acs.covered_blocks_y();
    let stride = acs.covered_blocks_x() * BLOCK_DIM;
    let n = num_blocks * DCT_BLOCK_SIZE;
    let x_weight = if num_blocks >= 2 {
        red_green_weight(num_blocks)
    } else {
        1.0
    };
    let (mem, scratch_space) = full_scratch_space.split_at_mut(MAX_COEFF_AREA);
    let mem = &mut mem[..n];
    let (block_x, block) = block.split_at_mut(n);
    let (block_y, block) = block.split_at_mut(n);
    let block_b = &mut block[..n];
    let quant_norm16 = quant_norm16_d(d, acs, x, y, config);
    let quant = d.set(quant_norm16);

    let mut bits = [ChannelBits::NONE; 3];
    let mut losses = [d.zero(); 3];
    // The sums over the channels, in the original's order: X, Y, B. A
    // channel that is still missing counts as free.
    let entropy_of = |bits: &[ChannelBits; 3]| {
        let entropy = bits[0].add_to(0.0, config) * x_weight;
        bits[2].add_to(bits[1].add_to(entropy, config), config) * entropy_mul
    };
    let matrices = |c: usize| {
        let inv_matrix = &config.dequant.inv_matrix(strategy, c)[..n];
        let matrix = &config.dequant.matrix(strategy, c)[..n];
        inv_matrix
            .chunks_exact(D::LANES)
            .zip(matrix.chunks_exact(D::LANES))
    };

    let pixels = config.pixel(1, x, y);
    transform_from_pixels_sharing_d(
        d,
        strategy,
        pixels,
        config.src_stride,
        block_y,
        scratch_space,
        &mut sub_blocks[1],
    );
    let cmap_factor = d.set(cmap_factors[1]);
    let mut sums = CoefficientSums::new(d);
    let lanes = block_y
        .chunks_exact(D::LANES)
        .zip(mem.chunks_exact_mut(D::LANES));
    for ((in_yc, mem_v), (im_v, m_v)) in lanes.zip(matrices(1)) {
        let input = d.load(in_yc);
        let in_y = d.mul(input, cmap_factor);
        d.store(
            sums.add(input, in_y, d.load(im_v), d.load(m_v), quant),
            mem_v,
        );
    }
    bits[1] = sums.bits();
    let mut entropy = entropy_of(&bits);
    if entropy >= limit {
        return Cost::at_least(limit);
    }
    // X's words are still free and receive the pixels.
    transform_to_pixels_d(d, strategy, mem, block_x, stride, scratch_space);
    losses[1] = channel_loss_d(d, acs, 1, x, y, config, block_x);
    let mut loss = weighted_loss_d(d, &losses, x_weight);
    if reaches(limit, entropy, loss, config, n, quant_norm16) {
        return Cost::at_least(limit);
    }

    for (c, block_c) in [(2, &mut *block_b), (0, &mut *block_x)] {
        let pixels = config.pixel(c, x, y);
        transform_from_pixels_sharing_d(
            d,
            strategy,
            pixels,
            config.src_stride,
            block_c,
            scratch_space,
            &mut sub_blocks[c],
        );
        let cmap_factor = d.set(cmap_factors[c]);
        let mut sums = CoefficientSums::new(d);
        // The error replaces the coefficients, which nothing else reads.
        let lanes = block_c
            .chunks_exact_mut(D::LANES)
            .zip(block_y.chunks_exact(D::LANES));
        for ((in_c, in_yc), (im_v, m_v)) in lanes.zip(matrices(c)) {
            let in_y = d.mul(d.load(in_yc), cmap_factor);
            let error = sums.add(d.load(in_c), in_y, d.load(im_v), d.load(m_v), quant);
            d.store(error, in_c);
        }
        bits[c] = sums.bits();
        entropy = entropy_of(&bits);
        if reaches(limit, entropy, loss, config, n, quant_norm16) {
            return Cost::at_least(limit);
        }
    }
    // Y's coefficients are done; their words receive the pixels.
    for (c, error) in [(2, block_b), (0, block_x)] {
        transform_to_pixels_d(d, strategy, error, block_y, stride, scratch_space);
        losses[c] = channel_loss_d(d, acs, c, x, y, config, block_y);
        loss = weighted_loss_d(d, &losses, x_weight);
        if c == 2 && reaches(limit, entropy, loss, config, n, quant_norm16) {
            return Cost::at_least(limit);
        }
    }
    Cost {
        value: total_cost(config, entropy, loss, n, quant_norm16),
        exact: true,
    }
}

/// The arguments of EstimateEntropy after the strategy.
pub struct EntropyArgs<'a, 'c> {
    pub entropy_mul: f32,
    pub x: usize,
    pub y: usize,
    pub config: &'a AcsConfig<'c>,
    pub cmap_factors: &'a [f32; 3],
    pub block: &'a mut [f32],
    pub full_scratch_space: &'a mut [f32],
    pub quantized: &'a mut [u32],
    pub entropy: &'a mut f32,
}
struct Entropy<'a, 'c> {
    acs: &'a AcStrategy,
    args: EntropyArgs<'a, 'c>,
}
impl Kernel for Entropy<'_, '_> {
    type Output = Status;
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) -> Status {
        let a = self.args;
        estimate_entropy_d(
            d,
            self.acs,
            a.entropy_mul,
            a.x,
            a.y,
            a.config,
            a.cmap_factors,
            a.block,
            a.full_scratch_space,
            a.quantized,
            a.entropy,
        )
    }
}

/// `EstimateEntropy` of the target namespace (external linkage in the
/// original, not an export) instantiated for one SIMD target.
pub fn estimate_entropy_simd(
    target: Target,
    acs: &AcStrategy,
    args: EntropyArgs<'_, '_>,
) -> Status {
    dispatch(target, Entropy { acs, args })
}

/// [`estimate_entropy_below_d`] as a function of its own: ProcessRectACS
/// calls it from many places.
struct EntropyBelow<'a, 'c> {
    acs: &'a AcStrategy,
    entropy_mul: f32,
    x: usize,
    y: usize,
    config: &'a AcsConfig<'c>,
    cmap_factors: &'a [f32; 3],
    limit: f32,
    sub_blocks: &'a mut [SubBlockDcts; 3],
    block: &'a mut [f32],
    scratch_space: &'a mut [f32],
}
impl Kernel for EntropyBelow<'_, '_> {
    type Output = Cost;
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) -> Cost {
        estimate_entropy_below_d(
            d,
            self.acs,
            self.entropy_mul,
            self.x,
            self.y,
            self.config,
            self.cmap_factors,
            self.limit,
            self.sub_blocks,
            self.block,
            self.scratch_space,
        )
    }
}
#[inline(never)]
fn entropy_below<D: SimdF32>(d: D, args: EntropyBelow<'_, '_>) -> Cost {
    d.run_in_target(args)
}

/// The cost of the candidate `acs` at block (`cx`, `cy`) of the rect at
/// (`bx`, `by`): EstimateEntropy's, or with `shortcuts` possibly a lower
/// bound that is not below `limit`.
#[expect(clippy::too_many_arguments, reason = "EstimateEntropy's arguments")]
#[inline(always)]
fn candidate_entropy_d<D: SimdF32>(
    d: D,
    acs: &AcStrategy,
    entropy_mul: f32,
    [bx, by, cx, cy]: [usize; 4],
    config: &AcsConfig<'_>,
    cmap_factors: &[f32; 3],
    limit: f32,
    shortcuts: Option<&mut Shortcuts>,
    block: &mut [f32],
    scratch_space: &mut [f32],
    quantized: &mut [u32],
    entropy: &mut f32,
) -> Status {
    let (x, y) = ((bx + cx) * 8, (by + cy) * 8);
    let Some(shortcuts) = shortcuts else {
        return estimate_entropy_d(
            d,
            acs,
            entropy_mul,
            x,
            y,
            config,
            cmap_factors,
            block,
            scratch_space,
            quantized,
            entropy,
        );
    };
    let limit = if shortcuts.bounded { limit } else { f32::NAN };
    let mut unshared = Cost::UNKNOWN;
    let cost = match half_index(acs.strategy()) {
        Some(half) => {
            let mul = &mut shortcuts.half_muls[half];
            debug_assert!(
                mul.is_nan() || *mul == entropy_mul,
                "a kept cost holds for one multiplier"
            );
            *mul = entropy_mul;
            &mut shortcuts.halves[half][cy * 8 + cx]
        }
        None => &mut unshared,
    };
    // A NaN limit accepts exact costs only.
    let settled = cost.exact || cost.value >= limit;
    if !settled {
        *cost = entropy_below(
            d,
            EntropyBelow {
                acs,
                entropy_mul,
                x,
                y,
                config,
                cmap_factors,
                limit,
                sub_blocks: &mut shortcuts.sub_blocks,
                block,
                scratch_space,
            },
        );
    }
    *entropy = cost.value;
    Ok(())
}

struct TransformTry8x8 {
    kind: AcStrategyType,
    encoding_speed_tier_max_limit: i32,
    entropy_mul: f64,
}

#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
const TRANSFORMS_8X8: [TransformTry8x8; 10] = [
    TransformTry8x8 {
        kind: AcStrategyType::DCT,
        encoding_speed_tier_max_limit: 9,
        entropy_mul: 0.8,
    },
    TransformTry8x8 {
        kind: AcStrategyType::DCT4X4,
        encoding_speed_tier_max_limit: 5,
        entropy_mul: 1.08,
    },
    TransformTry8x8 {
        kind: AcStrategyType::DCT2X2,
        encoding_speed_tier_max_limit: 5,
        entropy_mul: 0.95,
    },
    TransformTry8x8 {
        kind: AcStrategyType::DCT4X8,
        encoding_speed_tier_max_limit: 4,
        entropy_mul: 0.85931637428340035,
    },
    TransformTry8x8 {
        kind: AcStrategyType::DCT8X4,
        encoding_speed_tier_max_limit: 4,
        entropy_mul: 0.85931637428340035,
    },
    TransformTry8x8 {
        kind: AcStrategyType::IDENTITY,
        encoding_speed_tier_max_limit: 5,
        entropy_mul: 1.0427542510634957,
    },
    TransformTry8x8 {
        kind: AcStrategyType::AFV0,
        encoding_speed_tier_max_limit: 4,
        entropy_mul: 0.81779489591359944,
    },
    TransformTry8x8 {
        kind: AcStrategyType::AFV1,
        encoding_speed_tier_max_limit: 4,
        entropy_mul: 0.81779489591359944,
    },
    TransformTry8x8 {
        kind: AcStrategyType::AFV2,
        encoding_speed_tier_max_limit: 4,
        entropy_mul: 0.81779489591359944,
    },
    TransformTry8x8 {
        kind: AcStrategyType::AFV3,
        encoding_speed_tier_max_limit: 4,
        entropy_mul: 0.81779489591359944,
    },
];

/// FindBest8x8Transform; the contract of
/// [`super::enc_ac_strategy::find_best_8x8_transform`].
#[expect(clippy::too_many_arguments, reason = "mirrors the source signature")]
#[inline(always)]
fn find_best_8x8_transform_d<D: SimdF32>(
    d: D,
    x: usize,
    y: usize,
    encoding_speed_tier: i32,
    butteraugli_target: f32,
    config: &AcsConfig<'_>,
    cmap_factors: &[f32; 3],
    mut shortcuts: Option<&mut Shortcuts>,
    _ac_strategy: &mut AcStrategyImage,
    block: &mut [f32],
    scratch_space: &mut [f32],
    quantized: &mut [u32],
    entropy_out: &mut f32,
    best_tx: &mut AcStrategyType,
) -> Status {
    let mut best = 1e30f64;
    *best_tx = TRANSFORMS_8X8[0].kind;
    if let Some(shortcuts) = shortcuts.as_deref_mut() {
        shortcuts
            .sub_blocks
            .iter_mut()
            .for_each(SubBlockDcts::clear);
    }
    for tx in &TRANSFORMS_8X8 {
        if tx.encoding_speed_tier_max_limit < encoding_speed_tier {
            continue;
        }
        let acs = AcStrategy::from_raw_strategy(tx.kind);
        let mut entropy_mul = (tx.entropy_mul / TRANSFORMS_8X8[0].entropy_mul) as f32;
        if (tx.kind == AcStrategyType::DCT2X2 || tx.kind == AcStrategyType::IDENTITY)
            && butteraugli_target < 5.0
        {
            let favor_2x2_at_high_quality = 0.4f64 as f32;
            // pow(x, 2.0f) is the product x * x in the original object.
            let base = (5.0f32 - butteraugli_target) / 5.0f32;
            let weight = base * base;
            // `entropy_mul -= kFavor2X2AtHighQuality * weight`, contracted on
            // both targets.
            entropy_mul = (-favor_2x2_at_high_quality).mul_add(weight, entropy_mul);
        }
        if (tx.kind != AcStrategyType::DCT
            && tx.kind != AcStrategyType::DCT2X2
            && tx.kind != AcStrategyType::IDENTITY)
            && butteraugli_target > 4.0
        {
            let avoid_entropy_of_transforms = 0.5f32;
            let mut mul = 1.0f32;
            if butteraugli_target < 12.0 {
                mul = (f64::from(mul) * ((12.0 - 4.0) / (f64::from(butteraugli_target) - 4.0)))
                    as f32;
            }
            // `entropy_mul += kAvoidEntropyOfTransforms * mul`, contracted.
            entropy_mul = avoid_entropy_of_transforms.mul_add(mul, entropy_mul);
        }
        let mut entropy = 0.0f32;
        candidate_entropy_d(
            d,
            &acs,
            entropy_mul,
            [x / 8, y / 8, 0, 0],
            config,
            cmap_factors,
            best as f32,
            shortcuts.as_deref_mut(),
            block,
            scratch_space,
            quantized,
            &mut entropy,
        )?;
        if f64::from(entropy) < best {
            *best_tx = tx.kind;
            best = f64::from(entropy);
        }
    }
    *entropy_out = best as f32;
    Ok(())
}

/// The arguments of FindBest8x8Transform.
pub struct Best8x8Args<'a, 'c> {
    pub x: usize,
    pub y: usize,
    pub encoding_speed_tier: i32,
    pub butteraugli_target: f32,
    pub config: &'a AcsConfig<'c>,
    pub cmap_factors: &'a [f32; 3],
    pub ac_strategy: &'a mut AcStrategyImage,
    pub block: &'a mut [f32],
    pub scratch_space: &'a mut [f32],
    pub quantized: &'a mut [u32],
    pub entropy_out: &'a mut f32,
    pub best_tx: &'a mut AcStrategyType,
}
struct Best8x8<'a, 'c>(Best8x8Args<'a, 'c>);
impl Kernel for Best8x8<'_, '_> {
    type Output = Status;
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) -> Status {
        let a = self.0;
        find_best_8x8_transform_d(
            d,
            a.x,
            a.y,
            a.encoding_speed_tier,
            a.butteraugli_target,
            a.config,
            a.cmap_factors,
            None,
            a.ac_strategy,
            a.block,
            a.scratch_space,
            a.quantized,
            a.entropy_out,
            a.best_tx,
        )
    }
}

/// `FindBest8x8Transform` of the target namespace instantiated for one
/// SIMD target.
pub fn find_best_8x8_transform_simd(target: Target, args: Best8x8Args<'_, '_>) -> Status {
    dispatch(target, Best8x8(args))
}

// bx, by addresses the 64x64 block at 8x8 subresolution
// cx, cy addresses the left, upper 8x8 block position of the candidate
// transform.
/// TryMergeAcs; the contract of [`super::enc_ac_strategy::try_merge_acs`].
#[expect(clippy::too_many_arguments, reason = "mirrors the source signature")]
#[inline(always)]
fn try_merge_acs_d<D: SimdF32>(
    d: D,
    acs_raw: AcStrategyType,
    bx: usize,
    by: usize,
    cx: usize,
    cy: usize,
    config: &AcsConfig<'_>,
    cmap_factors: &[f32; 3],
    shortcuts: Option<&mut Shortcuts>,
    ac_strategy: &mut AcStrategyImage,
    entropy_mul: f32,
    candidate_priority: u8,
    priority: &mut [u8; 64],
    entropy_estimate: &mut [f32; 64],
    block: &mut [f32],
    scratch_space: &mut [f32],
    quantized: &mut [u32],
) -> Status {
    let acs = AcStrategy::from_raw_strategy(acs_raw);
    let mut entropy_current = 0.0f32;
    for iy in 0..acs.covered_blocks_y() {
        for ix in 0..acs.covered_blocks_x() {
            if priority[(cy + iy) * 8 + (cx + ix)] >= candidate_priority {
                // Transform would reuse already allocated blocks and
                // lead to invalid overlaps, for example DCT64X32 vs.
                // DCT32X64.
                return Ok(());
            }
            entropy_current += entropy_estimate[(cy + iy) * 8 + (cx + ix)];
        }
    }
    let mut entropy_candidate = 0.0f32;
    candidate_entropy_d(
        d,
        &acs,
        entropy_mul,
        [bx, by, cx, cy],
        config,
        cmap_factors,
        entropy_current,
        shortcuts,
        block,
        scratch_space,
        quantized,
        &mut entropy_candidate,
    )?;
    if entropy_candidate >= entropy_current {
        return Ok(());
    }
    // Accept the candidate.
    for iy in 0..acs.covered_blocks_y() {
        for ix in 0..acs.covered_blocks_x() {
            entropy_estimate[(cy + iy) * 8 + cx + ix] = 0.0;
            priority[(cy + iy) * 8 + cx + ix] = candidate_priority;
        }
    }
    ac_strategy.set(bx + cx, by + cy, acs_raw)?;
    entropy_estimate[cy * 8 + cx] = entropy_candidate;
    Ok(())
}

// The following function tries to merge smaller transforms into
// squares and the rectangles originating from a single middle division
// (horizontal or vertical) fairly.
//
// This is now generalized to concern about squares
// of blocks X blocks size, where a block is 8x8 pixels.
/// FindBestFirstLevelDivisionForSquare; the contract of
/// [`super::enc_ac_strategy::find_best_first_level_division_for_square`].
#[expect(clippy::too_many_arguments, reason = "mirrors the source signature")]
#[expect(non_snake_case, reason = "keeps the source's JXK/KXJ/JXJ names")]
#[inline(always)]
fn find_best_first_level_division_for_square_d<D: SimdF32>(
    d: D,
    blocks: usize,
    allow_square_transform: bool,
    bx: usize,
    by: usize,
    cx: usize,
    cy: usize,
    config: &AcsConfig<'_>,
    cmap_factors: &[f32; 3],
    mut shortcuts: Option<&mut Shortcuts>,
    ac_strategy: &mut AcStrategyImage,
    entropy_mul_JXK: f32,
    entropy_mul_JXJ: f32,
    entropy_estimate: &mut [f32; 64],
    block: &mut [f32],
    scratch_space: &mut [f32],
    quantized: &mut [u32],
) -> Status {
    // We denote J for the larger dimension here, and K for the smaller.
    // For example, for 32x32 block splitting, J would be 32, K 16.
    let blocks_half = blocks / 2;
    let acs_rawJXK = acs_vertical_split(blocks);
    let acs_rawKXJ = acs_horizontal_split(blocks);
    let acs_rawJXJ = acs_square(blocks);
    let acsJXK = AcStrategy::from_raw_strategy(acs_rawJXK);
    let acsKXJ = AcStrategy::from_raw_strategy(acs_rawKXJ);
    let acsJXJ = AcStrategy::from_raw_strategy(acs_rawJXJ);
    let row0_y = by + cy;
    let row1_y = by + cy + blocks_half;
    // Let's check if we can consider a JXJ block here at all.
    // This is not necessary in the basic use of hierarchically merging
    // blocks in the simplest possible way, but is needed when we try other
    // 'floating' options of merging, possibly after a simple hierarchical
    // merge has been explored.
    if multi_block_transform_crosses_horizontal_boundary(
        ac_strategy,
        bx + cx,
        by + cy,
        bx + cx + blocks,
    ) || multi_block_transform_crosses_horizontal_boundary(
        ac_strategy,
        bx + cx,
        by + cy + blocks,
        bx + cx + blocks,
    ) || multi_block_transform_crosses_vertical_boundary(
        ac_strategy,
        bx + cx,
        by + cy,
        by + cy + blocks,
    ) || multi_block_transform_crosses_vertical_boundary(
        ac_strategy,
        bx + cx + blocks,
        by + cy,
        by + cy + blocks,
    ) {
        return Ok(()); // not suitable for JxJ analysis, some transforms leak out.
    }
    // For floating transforms there may be
    // already blocks selected that make either or both JXK and
    // KXJ not feasible for this location.
    let allow_JXK = !multi_block_transform_crosses_vertical_boundary(
        ac_strategy,
        bx + cx + blocks_half,
        by + cy,
        by + cy + blocks,
    );
    let allow_KXJ = !multi_block_transform_crosses_horizontal_boundary(
        ac_strategy,
        bx + cx,
        by + cy + blocks_half,
        bx + cx + blocks,
    );
    // Current entropies aggregated on NxN resolution.
    let mut entropy = [[0.0f32; 2]; 2];
    for dy in 0..blocks {
        for dx in 0..blocks {
            entropy[dy / blocks_half][dx / blocks_half] +=
                entropy_estimate[(cy + dy) * 8 + (cx + dx)];
        }
    }
    let mut entropy_JXK_left = f32::MAX;
    let mut entropy_JXK_right = f32::MAX;
    let mut entropy_KXJ_top = f32::MAX;
    let mut entropy_KXJ_bottom = f32::MAX;
    let mut entropy_JXJ = f32::MAX;
    if allow_JXK {
        if ac_strategy.const_row(row0_y, 0).get(bx + cx).strategy() != acs_rawJXK {
            candidate_entropy_d(
                d,
                &acsJXK,
                entropy_mul_JXK,
                [bx, by, cx, cy],
                config,
                cmap_factors,
                entropy[0][0] + entropy[1][0],
                shortcuts.as_deref_mut(),
                block,
                scratch_space,
                quantized,
                &mut entropy_JXK_left,
            )?;
        }
        if ac_strategy
            .const_row(row0_y, 0)
            .get(bx + cx + blocks_half)
            .strategy()
            != acs_rawJXK
        {
            candidate_entropy_d(
                d,
                &acsJXK,
                entropy_mul_JXK,
                [bx, by, cx + blocks_half, cy],
                config,
                cmap_factors,
                entropy[0][1] + entropy[1][1],
                shortcuts.as_deref_mut(),
                block,
                scratch_space,
                quantized,
                &mut entropy_JXK_right,
            )?;
        }
    }
    if allow_KXJ {
        if ac_strategy.const_row(row0_y, 0).get(bx + cx).strategy() != acs_rawKXJ {
            candidate_entropy_d(
                d,
                &acsKXJ,
                entropy_mul_JXK,
                [bx, by, cx, cy],
                config,
                cmap_factors,
                entropy[0][0] + entropy[0][1],
                shortcuts.as_deref_mut(),
                block,
                scratch_space,
                quantized,
                &mut entropy_KXJ_top,
            )?;
        }
        if ac_strategy.const_row(row1_y, 0).get(bx + cx).strategy() != acs_rawKXJ {
            candidate_entropy_d(
                d,
                &acsKXJ,
                entropy_mul_JXK,
                [bx, by, cx, cy + blocks_half],
                config,
                cmap_factors,
                entropy[1][0] + entropy[1][1],
                shortcuts.as_deref_mut(),
                block,
                scratch_space,
                quantized,
                &mut entropy_KXJ_bottom,
            )?;
        }
    }
    // Test if this block should have JXK or KXJ transforms,
    // because it can have only one or the other.
    let cost_JxN = min_cpp(entropy_JXK_left, entropy[0][0] + entropy[1][0])
        + min_cpp(entropy_JXK_right, entropy[0][1] + entropy[1][1]);
    let cost_NxJ = min_cpp(entropy_KXJ_top, entropy[0][0] + entropy[0][1])
        + min_cpp(entropy_KXJ_bottom, entropy[1][0] + entropy[1][1]);
    if allow_square_transform {
        // We control the exploration of the square transform separately so that
        // we can turn it off at high decoding speeds for 32x32, but still allow
        // exploring 16x32 and 32x16.
        candidate_entropy_d(
            d,
            &acsJXJ,
            entropy_mul_JXJ,
            [bx, by, cx, cy],
            config,
            cmap_factors,
            if cost_JxN < cost_NxJ {
                cost_JxN
            } else {
                cost_NxJ
            },
            shortcuts,
            block,
            scratch_space,
            quantized,
            &mut entropy_JXJ,
        )?;
    }

    if entropy_JXJ < cost_JxN && entropy_JXJ < cost_NxJ {
        ac_strategy.set(bx + cx, by + cy, acs_rawJXJ)?;
        set_entropy_for_transform(cx, cy, acs_rawJXJ, entropy_JXJ, entropy_estimate);
    } else if cost_JxN < cost_NxJ {
        if entropy_JXK_left < entropy[0][0] + entropy[1][0] {
            ac_strategy.set(bx + cx, by + cy, acs_rawJXK)?;
            set_entropy_for_transform(cx, cy, acs_rawJXK, entropy_JXK_left, entropy_estimate);
        }
        if entropy_JXK_right < entropy[0][1] + entropy[1][1] {
            ac_strategy.set(bx + cx + blocks_half, by + cy, acs_rawJXK)?;
            set_entropy_for_transform(
                cx + blocks_half,
                cy,
                acs_rawJXK,
                entropy_JXK_right,
                entropy_estimate,
            );
        }
    } else {
        if entropy_KXJ_top < entropy[0][0] + entropy[0][1] {
            ac_strategy.set(bx + cx, by + cy, acs_rawKXJ)?;
            set_entropy_for_transform(cx, cy, acs_rawKXJ, entropy_KXJ_top, entropy_estimate);
        }
        if entropy_KXJ_bottom < entropy[1][0] + entropy[1][1] {
            ac_strategy.set(bx + cx, by + cy + blocks_half, acs_rawKXJ)?;
            set_entropy_for_transform(
                cx,
                cy + blocks_half,
                acs_rawKXJ,
                entropy_KXJ_bottom,
                entropy_estimate,
            );
        }
    }
    Ok(())
}

/// The block-level state the merge steps of ProcessRectACS update: the
/// tile's origin, its entropy estimates and the strategy image.
pub struct MergeState<'a, 'c> {
    pub bx: usize,
    pub by: usize,
    pub config: &'a AcsConfig<'c>,
    pub cmap_factors: &'a [f32; 3],
    pub ac_strategy: &'a mut AcStrategyImage,
    pub entropy_estimate: &'a mut [f32; 64],
    pub block: &'a mut [f32],
    pub scratch_space: &'a mut [f32],
    pub quantized: &'a mut [u32],
}

/// The arguments of TryMergeAcs besides the [`MergeState`].
pub struct TryMergeArgs<'a> {
    pub acs_raw: AcStrategyType,
    pub cx: usize,
    pub cy: usize,
    pub entropy_mul: f32,
    pub candidate_priority: u8,
    pub priority: &'a mut [u8; 64],
}
struct TryMerge<'a, 'c>(MergeState<'a, 'c>, TryMergeArgs<'a>);
impl Kernel for TryMerge<'_, '_> {
    type Output = Status;
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) -> Status {
        let (s, a) = (self.0, self.1);
        try_merge_acs_d(
            d,
            a.acs_raw,
            s.bx,
            s.by,
            a.cx,
            a.cy,
            s.config,
            s.cmap_factors,
            None,
            s.ac_strategy,
            a.entropy_mul,
            a.candidate_priority,
            a.priority,
            s.entropy_estimate,
            s.block,
            s.scratch_space,
            s.quantized,
        )
    }
}

/// `TryMergeAcs` of the target namespace instantiated for one SIMD target.
pub fn try_merge_acs_simd(
    target: Target,
    state: MergeState<'_, '_>,
    args: TryMergeArgs<'_>,
) -> Status {
    dispatch(target, TryMerge(state, args))
}

/// The arguments of FindBestFirstLevelDivisionForSquare besides the
/// [`MergeState`].
#[expect(non_snake_case, reason = "keeps the source's JXK/JXJ names")]
pub struct SquareArgs {
    pub blocks: usize,
    pub allow_square_transform: bool,
    pub cx: usize,
    pub cy: usize,
    pub entropy_mul_JXK: f32,
    pub entropy_mul_JXJ: f32,
}
struct Square<'a, 'c>(MergeState<'a, 'c>, SquareArgs);
impl Kernel for Square<'_, '_> {
    type Output = Status;
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) -> Status {
        let (s, a) = (self.0, self.1);
        find_best_first_level_division_for_square_d(
            d,
            a.blocks,
            a.allow_square_transform,
            s.bx,
            s.by,
            a.cx,
            a.cy,
            s.config,
            s.cmap_factors,
            None,
            s.ac_strategy,
            a.entropy_mul_JXK,
            a.entropy_mul_JXJ,
            s.entropy_estimate,
            s.block,
            s.scratch_space,
            s.quantized,
        )
    }
}

/// `FindBestFirstLevelDivisionForSquare` of the target namespace
/// instantiated for one SIMD target.
pub fn find_best_first_level_division_for_square_simd(
    target: Target,
    state: MergeState<'_, '_>,
    args: SquareArgs,
) -> Status {
    dispatch(target, Square(state, args))
}

struct MergeTry {
    kind: AcStrategyType,
    priority: u8,
    decoding_speed_tier_max_limit: u8,
    #[expect(dead_code, reason = "the source declares and never reads this limit")]
    encoding_speed_tier_max_limit: u8,
    entropy_mul: f32,
}

/// ProcessRectACS for the target's descriptor; the contract of the scalar
/// translation's `process_rect_acs`. `memory` holds the block
/// (`3 * kMaxCoeffArea` floats) followed by the scratch.
#[expect(clippy::too_many_arguments, reason = "mirrors the source signature")]
#[inline(always)]
pub fn process_rect_acs_d<D: SimdF32>(
    d: D,
    cparams: &CompressParams<'_>,
    config: &AcsConfig<'_>,
    rect: Rect,
    cmap: &ColorCorrelationMap,
    memory: &mut [f32],
    quantized: &mut [u32],
    ac_strategy: &mut AcStrategyImage,
) -> Status {
    search_rect_d(
        d,
        cparams,
        config,
        rect,
        cmap,
        memory,
        quantized,
        ac_strategy,
        None,
    )
}

/// [`process_rect_acs_d`], with `shortcuts` skipping the evaluations that
/// cannot change its result.
#[expect(clippy::too_many_arguments, reason = "ProcessRectACS's arguments")]
#[inline(always)]
fn search_rect_d<D: SimdF32>(
    d: D,
    cparams: &CompressParams<'_>,
    config: &AcsConfig<'_>,
    rect: Rect,
    cmap: &ColorCorrelationMap,
    memory: &mut [f32],
    quantized: &mut [u32],
    ac_strategy: &mut AcStrategyImage,
    mut shortcuts: Option<Shortcuts>,
) -> Status {
    // Main philosophy here:
    // 1. First find best 8x8 transform for each area.
    // 2. Merging them into larger transforms where possibly, but
    // starting from the smallest transforms (16x8 and 8x16).
    // Additional complication: 16x8 and 8x16 are considered
    // simultaneously and fairly against each other.
    // We are looking at 64x64 squares since the Y-to-X and Y-to-B
    // maps happen to be at that resolution, and having
    // integral transforms cross these boundaries leads to
    // additional complications.
    let butteraugli_target = cparams.butteraugli_distance;
    let (block, scratch_space) = memory.split_at_mut(3 * MAX_COEFF_AREA);
    let bx = rect.x0();
    let by = rect.y0();
    if rect.xsize() > 8 || rect.ysize() > 8 {
        return Err(StatusCode::GenericError);
    }
    let tx = bx / COLOR_TILE_DIM_IN_BLOCKS;
    let ty = by / COLOR_TILE_DIM_IN_BLOCKS;
    let cmap_factors = [
        cmap.base()
            .y_to_x_ratio_simd(i32::from(cmap.ytox_map.row(ty)[tx])),
        0.0f32,
        cmap.base()
            .y_to_b_ratio_simd(i32::from(cmap.ytob_map.row(ty)[tx])),
    ];
    if cparams.speed_tier > SpeedTier::Hare {
        return Ok(());
    }
    // First compute the best 8x8 transform for each square. Later, we do not
    // experiment with different combinations, but only use the best of the 8x8s
    // when DCT8X8 is specified in the tree search.
    // 8x8 transforms have 10 variants, but every larger transform is just a DCT.
    let mut entropy_estimate = [0.0f32; 64];
    // Favor all 8x8 transforms (against 16x8 and larger transforms)) at
    // low butteraugli_target distances.
    let k8x8mul1 = -0.4f64 as f32;
    let k8x8mul2 = 1.0f32;
    let k8x8base = 1.4f64 as f32;
    let mul8x8 = k8x8mul2 + k8x8mul1 / (butteraugli_target + k8x8base);
    for iy in 0..rect.ysize() {
        for ix in 0..rect.xsize() {
            let mut entropy = 0.0f32;
            let mut best_of_8x8s = AcStrategyType::DCT;
            find_best_8x8_transform_d(
                d,
                8 * (bx + ix),
                8 * (by + iy),
                cparams.speed_tier as i32,
                butteraugli_target,
                config,
                &cmap_factors,
                shortcuts.as_mut(),
                ac_strategy,
                block,
                scratch_space,
                quantized,
                &mut entropy,
                &mut best_of_8x8s,
            )?;
            ac_strategy.set(bx + ix, by + iy, best_of_8x8s)?;
            entropy_estimate[iy * 8 + ix] = entropy * mul8x8;
        }
    }
    // Merge when a larger transform is better than the previously
    // searched best combination of 8x8 transforms.
    // These numbers need to be figured out manually and looking at
    // ringing next to sky etc. Optimization will find smaller numbers
    // and produce more ringing than is ideal. Larger numbers will
    // help stop ringing.
    let entropy_mul16x8 = 1.21f64 as f32;
    let entropy_mul16x16 = 1.34f64 as f32;
    let entropy_mul16x32 = 1.49f64 as f32;
    let entropy_mul32x32 = 1.48f64 as f32;
    let entropy_mul64x32 = 2.25f64 as f32;
    let entropy_mul64x64 = 2.25f64 as f32;
    // TODO(jyrki): Consider this feedback in further changes:
    // Also effectively when the multipliers for smaller blocks are
    // below 1, this raises the bar for the bigger blocks even higher
    // in that sense these constants are not independent (e.g. changing
    // the constant for DCT16x32 by -5% (making it more likely) also
    // means that DCT32x32 becomes harder to do when starting from
    // two DCT16x32s). It might be better to make them more independent,
    // e.g. by not applying the multiplier when storing the new entropy
    // estimates in TryMergeToACSCandidate().
    let transforms_for_merge: [MergeTry; 6] = [
        MergeTry {
            kind: AcStrategyType::DCT16X8,
            priority: 2,
            decoding_speed_tier_max_limit: 4,
            encoding_speed_tier_max_limit: 5,
            entropy_mul: entropy_mul16x8,
        },
        MergeTry {
            kind: AcStrategyType::DCT8X16,
            priority: 2,
            decoding_speed_tier_max_limit: 4,
            encoding_speed_tier_max_limit: 5,
            entropy_mul: entropy_mul16x8,
        },
        // FindBestFirstLevelDivisionForSquare looks for DCT16X16 and its
        // subdivisions. {AcStrategyType::DCT16X16, 3, entropy_mul16X16},
        MergeTry {
            kind: AcStrategyType::DCT16X32,
            priority: 4,
            decoding_speed_tier_max_limit: 4,
            encoding_speed_tier_max_limit: 4,
            entropy_mul: entropy_mul16x32,
        },
        MergeTry {
            kind: AcStrategyType::DCT32X16,
            priority: 4,
            decoding_speed_tier_max_limit: 4,
            encoding_speed_tier_max_limit: 4,
            entropy_mul: entropy_mul16x32,
        },
        // FindBestFirstLevelDivisionForSquare looks for DCT32X32 and its
        // subdivisions. {AcStrategyType::DCT32X32, 5, 1, 5,
        // 0.9822994906548809f},
        MergeTry {
            kind: AcStrategyType::DCT64X32,
            priority: 6,
            decoding_speed_tier_max_limit: 1,
            encoding_speed_tier_max_limit: 3,
            entropy_mul: entropy_mul64x32,
        },
        MergeTry {
            kind: AcStrategyType::DCT32X64,
            priority: 6,
            decoding_speed_tier_max_limit: 1,
            encoding_speed_tier_max_limit: 3,
            entropy_mul: entropy_mul64x32,
        },
        // {AcStrategyType::DCT64X64, 8, 1, 3, 2.0846542128012948f},
    ];
    // The source declares the array with nine elements; the remaining three
    // are value-initialized: DCT, priority 0, limits 0 and multiplier 0.
    let zero_try = || MergeTry {
        kind: AcStrategyType::DCT,
        priority: 0,
        decoding_speed_tier_max_limit: 0,
        encoding_speed_tier_max_limit: 0,
        entropy_mul: 0.0,
    };
    let merge_tries = transforms_for_merge
        .into_iter()
        .chain([zero_try(), zero_try(), zero_try()]);
    // These sizes not yet included in merge heuristic:
    // set(AcStrategyType::DCT32X8, 0.0f, 2.261390410971102f);
    // set(AcStrategyType::DCT8X32, 0.0f, 2.261390410971102f);
    // set(AcStrategyType::DCT128X128, 0.0f, 1.0f);
    // set(AcStrategyType::DCT128X64, 0.0f, 0.73f);
    // set(AcStrategyType::DCT64X128, 0.0f, 0.73f);
    // set(AcStrategyType::DCT256X256, 0.0f, 1.0f);
    // set(AcStrategyType::DCT256X128, 0.0f, 0.73f);
    // set(AcStrategyType::DCT128X256, 0.0f, 0.73f);

    // Priority is a tricky kludge to avoid collisions so that transforms
    // don't overlap.
    let mut priority = [0u8; 64];
    let enable_32x32 = cparams.decoding_speed_tier < 4;
    for mt in merge_tries {
        if usize::from(mt.decoding_speed_tier_max_limit) < cparams.decoding_speed_tier {
            continue;
        }
        let acs = AcStrategy::from_raw_strategy(mt.kind);

        let mut cy = 0;
        while cy + acs.covered_blocks_y() - 1 < rect.ysize() {
            let mut cx = 0;
            while cx + acs.covered_blocks_x() - 1 < rect.xsize() {
                let next_cx = cx + acs.covered_blocks_x();
                'candidate: {
                    if cy + 7 < rect.ysize() && cx + 7 < rect.xsize() {
                        if cparams.decoding_speed_tier < 4 && mt.kind == AcStrategyType::DCT32X64 {
                            // We handle both DCT8X16 and DCT16X8 at the same time.
                            if (cy | cx) % 8 == 0 {
                                find_best_first_level_division_for_square_d(
                                    d,
                                    8,
                                    true,
                                    bx,
                                    by,
                                    cx,
                                    cy,
                                    config,
                                    &cmap_factors,
                                    shortcuts.as_mut(),
                                    ac_strategy,
                                    mt.entropy_mul,
                                    entropy_mul64x64,
                                    &mut entropy_estimate,
                                    block,
                                    scratch_space,
                                    quantized,
                                )?;
                            }
                            break 'candidate;
                        } else if mt.kind == AcStrategyType::DCT32X16 {
                            // We handled both DCT8X16 and DCT16X8 at the same time,
                            // and that is above. The last column and last row,
                            // when the last column or last row is odd numbered,
                            // are still handled by TryMergeAcs.
                            break 'candidate;
                        }
                    }
                    if (mt.kind == AcStrategyType::DCT16X32 && cy % 4 != 0)
                        || (mt.kind == AcStrategyType::DCT32X16 && cx % 4 != 0)
                    {
                        // already covered by FindBest32X32
                        break 'candidate;
                    }

                    if cy + 3 < rect.ysize() && cx + 3 < rect.xsize() {
                        if mt.kind == AcStrategyType::DCT16X32 {
                            // We handle both DCT8X16 and DCT16X8 at the same time.
                            if (cy | cx) % 4 == 0 {
                                find_best_first_level_division_for_square_d(
                                    d,
                                    4,
                                    enable_32x32,
                                    bx,
                                    by,
                                    cx,
                                    cy,
                                    config,
                                    &cmap_factors,
                                    shortcuts.as_mut(),
                                    ac_strategy,
                                    mt.entropy_mul,
                                    entropy_mul32x32,
                                    &mut entropy_estimate,
                                    block,
                                    scratch_space,
                                    quantized,
                                )?;
                            }
                            break 'candidate;
                        } else if mt.kind == AcStrategyType::DCT32X16 {
                            // We handled both DCT8X16 and DCT16X8 at the same time,
                            // and that is above. The last column and last row,
                            // when the last column or last row is odd numbered,
                            // are still handled by TryMergeAcs.
                            break 'candidate;
                        }
                    }
                    if (mt.kind == AcStrategyType::DCT16X32 && cy % 4 != 0)
                        || (mt.kind == AcStrategyType::DCT32X16 && cx % 4 != 0)
                    {
                        // already covered by FindBest32X32
                        break 'candidate;
                    }
                    if cy + 1 < rect.ysize() && cx + 1 < rect.xsize() {
                        if mt.kind == AcStrategyType::DCT8X16 {
                            // We handle both DCT8X16 and DCT16X8 at the same time.
                            if (cy | cx) % 2 == 0 {
                                find_best_first_level_division_for_square_d(
                                    d,
                                    2,
                                    true,
                                    bx,
                                    by,
                                    cx,
                                    cy,
                                    config,
                                    &cmap_factors,
                                    shortcuts.as_mut(),
                                    ac_strategy,
                                    mt.entropy_mul,
                                    entropy_mul16x16,
                                    &mut entropy_estimate,
                                    block,
                                    scratch_space,
                                    quantized,
                                )?;
                            }
                            break 'candidate;
                        } else if mt.kind == AcStrategyType::DCT16X8 {
                            // We handled both DCT8X16 and DCT16X8 at the same time,
                            // and that is above. The last column and last row,
                            // when the last column or last row is odd numbered,
                            // are still handled by TryMergeAcs.
                            break 'candidate;
                        }
                    }
                    if (mt.kind == AcStrategyType::DCT8X16 && cy % 2 == 1)
                        || (mt.kind == AcStrategyType::DCT16X8 && cx % 2 == 1)
                    {
                        // already covered by FindBestFirstLevelDivisionForSquare
                        break 'candidate;
                    }
                    // All other merge sizes are handled here.
                    // Some of the DCT16X8s and DCT8X16s will still leak through here
                    // when there is an odd number of 8x8 blocks, then the last row
                    // and column will get their DCT16X8s and DCT8X16s through the
                    // normal integral transform merging process.
                    try_merge_acs_d(
                        d,
                        mt.kind,
                        bx,
                        by,
                        cx,
                        cy,
                        config,
                        &cmap_factors,
                        shortcuts.as_mut(),
                        ac_strategy,
                        mt.entropy_mul,
                        mt.priority,
                        &mut priority,
                        &mut entropy_estimate,
                        block,
                        scratch_space,
                        quantized,
                    )?;
                }
                cx = next_cx;
            }
            cy += acs.covered_blocks_y();
        }
    }
    if cparams.speed_tier >= SpeedTier::Hare {
        return Ok(());
    }
    // Here we still try to do some non-aligned matching, find a few more
    // 16X8, 8X16 and 16X16s between the non-2-aligned blocks.
    let mut cy = 0;
    while cy + 1 < rect.ysize() {
        let mut cx = 0;
        while cx + 1 < rect.xsize() {
            if (cy | cx) % 2 != 0 {
                find_best_first_level_division_for_square_d(
                    d,
                    2,
                    true,
                    bx,
                    by,
                    cx,
                    cy,
                    config,
                    &cmap_factors,
                    shortcuts.as_mut(),
                    ac_strategy,
                    entropy_mul16x8,
                    entropy_mul16x16,
                    &mut entropy_estimate,
                    block,
                    scratch_space,
                    quantized,
                )?;
            }
            cx += 1;
        }
        cy += 1;
    }
    // Non-aligned matching for 32X32, 16X32 and 32X16.
    let step = if cparams.speed_tier >= SpeedTier::Tortoise {
        2
    } else {
        1
    };
    let mut cy = 0;
    while cy + 3 < rect.ysize() {
        let mut cx = 0;
        while cx + 3 < rect.xsize() {
            if (cy | cx) % 4 != 0 {
                find_best_first_level_division_for_square_d(
                    d,
                    4,
                    enable_32x32,
                    bx,
                    by,
                    cx,
                    cy,
                    config,
                    &cmap_factors,
                    shortcuts.as_mut(),
                    ac_strategy,
                    entropy_mul16x32,
                    entropy_mul32x32,
                    &mut entropy_estimate,
                    block,
                    scratch_space,
                    quantized,
                )?;
            }
            cx += step;
        }
        cy += step;
    }
    Ok(())
}

struct RectAcs<'a, 'c, 'p> {
    cparams: &'a CompressParams<'p>,
    config: &'a AcsConfig<'c>,
    rect: Rect,
    cmap: &'a ColorCorrelationMap,
    memory: &'a mut [f32],
    quantized: &'a mut [u32],
    ac_strategy: &'a mut AcStrategyImage,
    exhaustive: bool,
}
impl Kernel for RectAcs<'_, '_, '_> {
    type Output = Status;
    #[inline(always)]
    fn run<D: SimdF32>(self, d: D) -> Status {
        let shortcuts = (!self.exhaustive).then(|| Shortcuts::new(self.config, self.rect));
        search_rect_d(
            d,
            self.cparams,
            self.config,
            self.rect,
            self.cmap,
            self.memory,
            self.quantized,
            self.ac_strategy,
            shortcuts,
        )
    }
}

/// `ProcessRectACS` (the export) instantiated for one SIMD target: what
/// `AcStrategyHeuristics::process_rect` dispatches to when
/// [`super::hwy::encoder_target`] selects a target. `memory` is the
/// thread's `mem_per_thread` floats, `quantized` its `qmem_per_thread`
/// words. `exhaustive` evaluates every candidate as the original does, which
/// the oracle's comparison of the memory needs; otherwise [`Shortcuts`]
/// apply.
#[expect(clippy::too_many_arguments, reason = "mirrors the source signature")]
pub fn process_rect_acs_simd(
    target: Target,
    cparams: &CompressParams<'_>,
    config: &AcsConfig<'_>,
    rect: Rect,
    cmap: &ColorCorrelationMap,
    memory: &mut [f32],
    quantized: &mut [u32],
    ac_strategy: &mut AcStrategyImage,
    exhaustive: bool,
) -> Status {
    dispatch(
        target,
        RectAcs {
            cparams,
            config,
            rect,
            cmap,
            memory,
            quantized,
            ac_strategy,
            exhaustive,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::super::enc_ac_strategy::{AcStrategyHeuristics, AcsPlanes};
    use super::super::image::{Image3F, ImageF};
    use super::super::memory_manager_internal::MemoryManagerPtr;
    use super::super::quant_weights::DequantMatrices;
    use super::*;

    const XSIZE: usize = 152;
    const YSIZE: usize = 88;

    /// The inputs of a search: smooth content with slanted edges and with noise
    /// of a strength that varies over the image, so that transforms of every
    /// size and shape win somewhere.
    struct Inputs {
        src: Image3F,
        quant_field: ImageF,
        mask: ImageF,
        mask1x1: ImageF,
        cmap: ColorCorrelationMap,
        seed: u64,
    }
    impl Inputs {
        fn new(noise: f32, distance: f32, mask_xsize: usize, seed: u64) -> Self {
            let mut inputs = Self {
                src: Image3F::create(XSIZE, YSIZE).unwrap(),
                quant_field: ImageF::create(XSIZE / 8, YSIZE / 8).unwrap(),
                mask: ImageF::create(XSIZE / 8, YSIZE / 8).unwrap(),
                mask1x1: ImageF::create(mask_xsize, YSIZE).unwrap(),
                cmap: ColorCorrelationMap::create(XSIZE, YSIZE, true).unwrap(),
                seed,
            };
            for y in 0..YSIZE {
                for x in 0..XSIZE {
                    let (fx, fy) = (x as f32, y as f32);
                    let smooth = 0.4 + 0.2 * (fx * 0.03 + (fy * 0.05).sin()).sin();
                    let edge = if (3 * x + 5 * y) / 41 % 3 == 0 && y > 40 {
                        0.15
                    } else {
                        0.0
                    };
                    let strength = noise * (fx * fy / (XSIZE * YSIZE) as f32).powi(2);
                    for (c, scale) in [0.02, 1.0, 0.8].into_iter().enumerate() {
                        let v = scale * (smooth + edge + strength * (inputs.unit() - 0.5));
                        inputs.src.plane_row_mut(c, y)[x] = v;
                    }
                }
                for x in 0..mask_xsize {
                    inputs.mask1x1.row_mut(y)[x] = 0.05 + 0.8 * inputs.unit();
                }
            }
            for y in 0..YSIZE / 8 {
                for x in 0..XSIZE / 8 {
                    inputs.quant_field.row_mut(y)[x] = (0.4 + 0.5 * inputs.unit()) / distance;
                    inputs.mask.row_mut(y)[x] = 0.5;
                }
            }
            for x in 0..XSIZE.div_ceil(64) {
                inputs.cmap.ytox_map.row_mut(0)[x] = 5 - 4 * x as i8;
                inputs.cmap.ytob_map.row_mut(1)[x] = 9 * x as i8;
            }
            inputs
        }
        fn unit(&mut self) -> f32 {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            (self.seed >> 40) as f32 / (1u32 << 24) as f32
        }
        fn matrices() -> DequantMatrices {
            let mut matrices = DequantMatrices::default();
            let all = (0..AcStrategyType::DCT128X128.0).fold(0, |mask, i| mask | (1 << i));
            matrices.ensure_computed(all).unwrap();
            matrices
        }
        fn planes<'a>(&'a self, dequant: &'a DequantMatrices) -> AcsPlanes<'a> {
            AcsPlanes {
                src: &self.src,
                rect_in: Rect::new(0, 0, XSIZE, YSIZE),
                quant_field: &self.quant_field,
                mask: &self.mask,
                mask1x1: &self.mask1x1,
                dequant,
            }
        }
        fn heuristics<'c, 'p>(
            &self,
            cparams: &'c CompressParams<'p>,
            matrices: &mut DequantMatrices,
        ) -> AcStrategyHeuristics<'c, 'p> {
            let mut heuristics = AcStrategyHeuristics::new(MemoryManagerPtr::NATIVE, cparams);
            let rect = Rect::new(0, 0, XSIZE, YSIZE);
            heuristics
                .init(
                    &self.src,
                    rect,
                    &self.quant_field,
                    &self.mask,
                    &self.mask1x1,
                    matrices,
                )
                .unwrap();
            heuristics
        }
        /// The strategies that the search chooses for the whole image.
        fn search(&self, cparams: &CompressParams<'_>, exhaustive: bool) -> Vec<(u8, bool)> {
            let mut matrices = Self::matrices();
            let config = self.heuristics(cparams, &mut matrices).config;
            let planes = self.planes(&matrices);
            let config = AcsConfig::new(&config, &planes);
            let mut chosen = AcStrategyImage::create(XSIZE / 8, YSIZE / 8).unwrap();
            chosen.fill_dct8_full();
            let mut memory = vec![0.0f32; 6 * MAX_COEFF_AREA + 3 * 16 * 256];
            let mut quantized = vec![0u32; MAX_COEFF_AREA];
            for by in (0..YSIZE / 8).step_by(8) {
                for bx in (0..XSIZE / 8).step_by(8) {
                    let rect = Rect::new(bx, by, (XSIZE / 8 - bx).min(8), (YSIZE / 8 - by).min(8));
                    process_rect_acs_simd(
                        Target::detect().unwrap(),
                        cparams,
                        &config,
                        rect,
                        &self.cmap,
                        &mut memory,
                        &mut quantized,
                        &mut chosen,
                        exhaustive,
                    )
                    .unwrap();
                }
            }
            (0..YSIZE / 8)
                .flat_map(|y| (0..XSIZE / 8).map(move |x| (x, y)))
                .map(|(x, y)| chosen.const_row(y, 0).get(x))
                .map(|acs| (acs.raw_strategy(), acs.is_first_block()))
                .collect()
        }
    }

    #[test]
    fn shortcuts_choose_what_the_exhaustive_search_chooses() {
        if Target::detect().is_none() {
            return;
        }
        let tiers = [
            SpeedTier::Hare,
            SpeedTier::Wombat,
            SpeedTier::Squirrel,
            SpeedTier::Kitten,
            SpeedTier::Glacier,
        ];
        let mut kinds = std::collections::BTreeSet::new();
        let mut seed = 1;
        for (i, noise) in [0.0f32, 0.05, 0.4, 3.0].into_iter().enumerate() {
            for (j, distance) in [0.1f32, 1.0, 4.5, 15.0].into_iter().enumerate() {
                for (k, speed_tier) in tiers.into_iter().enumerate() {
                    seed += 2;
                    let mask_xsize = [XSIZE, XSIZE - 5, XSIZE][k % 3];
                    let mut inputs = Inputs::new(noise, distance, mask_xsize, seed);
                    // Values that must switch the bounds off, in one tile.
                    match (i + j + k) % 6 {
                        1 => inputs.src.plane_row_mut(k % 3, 20)[30] = f32::NAN,
                        2 => inputs.src.plane_row_mut(k % 3, 21)[31] = f32::INFINITY,
                        3 => inputs.mask1x1.row_mut(19)[33] = f32::NAN,
                        4 => inputs.quant_field.row_mut(2)[3] = 1e-20,
                        _ => {}
                    }
                    let cparams = CompressParams {
                        butteraugli_distance: distance,
                        speed_tier,
                        decoding_speed_tier: [0, 0, 1, 4][(i + k) % 4],
                        ..CompressParams::default()
                    };
                    let expected = inputs.search(&cparams, true);
                    assert_eq!(
                        inputs.search(&cparams, false),
                        expected,
                        "noise {noise}, distance {distance}, tier {k}"
                    );
                    kinds.extend(expected.into_iter().map(|(kind, _)| kind));
                }
            }
        }
        assert!(kinds.len() >= 15, "only {kinds:?} were chosen");
    }

    /// Every strategy against limits on both sides of its cost.
    struct Limits<'a, 'c> {
        config: &'a AcsConfig<'c>,
        rect: Rect,
    }
    impl Kernel for Limits<'_, '_> {
        type Output = [usize; 2];
        fn run<D: SimdF32>(self, d: D) -> [usize; 2] {
            let (config, rect) = (self.config, self.rect);
            assert!(rect_is_ordinary(config, rect));
            let mut block = vec![0.0f32; 3 * MAX_COEFF_AREA];
            let mut scratch = vec![0.0f32; 3 * MAX_COEFF_AREA + 3 * 16 * 256];
            let mut known = [0; 2];
            for raw in 0..AcStrategyType::DCT128X128.0 {
                let acs = AcStrategy::from_raw_strategy(AcStrategyType(raw));
                let (w, h) = (acs.covered_blocks_x(), acs.covered_blocks_y());
                for (bx, by) in [(0, 0), (8 - w, 8 - h), (16 - w, (8 - h) / 2)] {
                    let (x, y) = (bx * 8, by * 8);
                    let cmap = [0.03, 0.0, 0.9];
                    let mut cost = 0.0;
                    estimate_entropy_d(
                        d,
                        &acs,
                        1.2,
                        x,
                        y,
                        config,
                        &cmap,
                        &mut block,
                        &mut scratch,
                        &mut [],
                        &mut cost,
                    )
                    .unwrap();
                    let near = [cost, cost.next_up(), cost.next_down()];
                    let far = [0.2, 0.7, 0.99, 1.01, 2.0].map(|f| f * cost);
                    for limit in near.into_iter().chain(far).chain([f32::NAN]) {
                        let below = estimate_entropy_below_d(
                            d,
                            &acs,
                            1.2,
                            x,
                            y,
                            config,
                            &cmap,
                            limit,
                            &mut [const { SubBlockDcts::UNKNOWN }; 3],
                            &mut block,
                            &mut scratch,
                        );
                        known[usize::from(below.exact)] += 1;
                        if below.exact {
                            assert_eq!(below.value.to_bits(), cost.to_bits(), "strategy {raw}");
                        } else {
                            assert!(
                                below.value >= limit && cost >= limit,
                                "strategy {raw}: {cost} was held to be at least {limit}"
                            );
                        }
                    }
                }
            }
            known
        }
    }

    #[test]
    fn a_bounded_cost_is_exact_or_settles_the_comparison() {
        let Some(target) = Target::detect() else {
            return;
        };
        let mut known = [0; 2];
        for (seed, noise) in [(3, 0.0f32), (5, 0.1), (7, 1.0)] {
            let inputs = Inputs::new(noise, 1.0, XSIZE, seed);
            let cparams = CompressParams::default();
            let mut matrices = Inputs::matrices();
            let config = inputs.heuristics(&cparams, &mut matrices).config;
            let planes = inputs.planes(&matrices);
            let config = AcsConfig::new(&config, &planes);
            let rect = Rect::new(0, 0, 16, 8);
            let config = &config;
            for (sum, n) in known
                .iter_mut()
                .zip(dispatch(target, Limits { config, rect }))
            {
                *sum += n;
            }
        }
        assert!(known.iter().all(|&n| n > 300), "{known:?}");
    }
}
