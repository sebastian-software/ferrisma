//! Safe, bit-identical second phase of `av1_optimize_txb`.
//!
//! After the end-of-block search, `libaom 3.15.2` walks the remaining AC
//! coefficients in reverse scan order (`update_coeff_simple`). For each one it
//! derives the coefficient context from up to five neighbors, adds the rate,
//! and lowers the level by one if that is cheaper. Most coefficients are zero
//! or cannot be lowered, but the walk branches on both, and neither branch is
//! predictable.
//!
//! A context depends only on neighbors that come later in scan order, so its
//! value is final when the walk reaches the coefficient. This module therefore
//! splits the walk:
//!
//! 1. [`lower_levels`] collects the coefficients that can be lowered in a bit
//!    mask and decides those. It visits them in reverse storage order, in
//!    which the neighbors also come first.
//! 2. [`rate`] adds the rates of all coefficients from the final levels, with
//!    the contexts of a whole column computed at once.
//!
//! Short scans do not repay the work per block and stay with
//! [`walk_scan`], one coefficient at a time.
//!
//! The rate of a lowered coefficient needs no special case: the cost tables of
//! `av1_fill_coeff_costs` define `base_cost[ctx][4..8]` and
//! `lps_cost[ctx][13..26]` as the differences of neighboring levels, so the
//! `cost_low` of the original is the cost of the lowered level.
#![forbid(unsafe_code)]

use core::hint::select_unpredictable;

/// `TX_CLASS_2D`.
pub(crate) const CLASS_2D: u8 = 0;
/// `TX_CLASS_HORIZ`.
pub(crate) const CLASS_HORIZ: u8 = 1;
/// `TX_CLASS_VERT`.
pub(crate) const CLASS_VERT: u8 = 2;

/// The coefficients of the largest coded block, 32 by 32.
pub(crate) const MAX_COEFFS: usize = 1024;

const MAX_WIDTH: usize = 32;

/// Scans with fewer coefficients take [`walk_scan`].
const SHORT_SCAN: usize = 16;

/// `TX_PAD_HOR`: the zero levels after each column.
pub(crate) const PAD: usize = 4;
/// `AV1_PROB_COST_SHIFT`.
const COST_SHIFT: u32 = 9;
/// The cost of a sign bit.
pub(crate) const SIGN_COST: i32 = 1 << COST_SHIFT;
/// `NUM_BASE_LEVELS`.
const BASE_LEVELS: i32 = 2;
/// `COEFF_BASE_RANGE`.
const BASE_RANGE: i32 = 12;

/// One transform block. The coefficients are stored in columns of
/// `1 << bhl` entries, and `levels` holds their magnitudes, at most 127, with
/// [`PAD`] zeros after each column and `PAD` zero columns at the end.
pub(crate) struct Block<'a> {
    /// The scan positions `1..=si` of the walk, without the leading DC.
    pub scan: &'a [i16],
    pub tcoeff: &'a [i32],
    pub qcoeff: &'a mut [i32],
    pub dqcoeff: &'a mut [i32],
    pub levels: &'a mut [u8],
    pub bhl: u32,
}

/// The tables of `LV_MAP_COEFF_COST` and `av1_nz_map_ctx_offset[tx_size]`.
pub(crate) struct Costs<'a> {
    pub base: &'a [[i32; 8]; 42],
    pub lps: &'a [[i32; 26]; 21],
    pub offsets: &'a [i8],
}

/// The quantizer and the rate-distortion parameters of the block.
pub(crate) struct Quantizer<'a> {
    /// The AC entry of `dequant_QTX`.
    pub dequant: i16,
    pub iqmatrix: Option<&'a [u8]>,
    pub qmatrix: Option<&'a [u8]>,
    pub shift: u32,
    pub rdmult: i64,
    pub sharpness: i32,
}

impl Quantizer<'_> {
    /// The smallest level that can be lowered. With `sharpness`, a level of one
    /// is never lowered to zero.
    #[inline(always)]
    pub(crate) const fn smallest(&self) -> i32 {
        if self.sharpness == 0 { 1 } else { 2 }
    }

    /// `get_dqv`.
    #[inline(always)]
    pub(crate) fn step(&self, ci: usize) -> i32 {
        let step = i32::from(self.dequant);
        self.iqmatrix
            .map_or(step, |m| (i32::from(m[ci]) * step + (1 << 4)) >> 5)
    }

    /// `get_coeff_dist`.
    #[inline(always)]
    pub(crate) fn distortion(&self, tcoeff: i32, dqcoeff: i32, ci: usize) -> i64 {
        let diff = i64::from(tcoeff.wrapping_sub(dqcoeff).wrapping_mul(1 << self.shift));
        match self.qmatrix {
            None => diff.wrapping_mul(diff),
            Some(m) => {
                let diff = diff.wrapping_mul(i64::from(m[ci]));
                diff.wrapping_mul(diff).wrapping_add(1 << 9) >> 10
            }
        }
    }

    /// `RDCOST`.
    #[inline(always)]
    pub(crate) fn rd_cost(&self, rate: i32, distortion: i64) -> i64 {
        (i64::from(rate)
            .wrapping_mul(self.rdmult)
            .wrapping_add(1 << (COST_SHIFT - 1))
            >> COST_SHIFT)
            .wrapping_add(distortion.wrapping_mul(1 << 7))
    }
}

/// The index of coefficient `ci` in the padded levels.
#[inline(always)]
pub(crate) const fn padded(ci: usize, bhl: u32) -> usize {
    ci + (ci >> bhl) * PAD
}

/// `get_nz_mag` and `get_nz_map_ctx_from_stats` for a coefficient other than DC.
#[inline(always)]
pub(crate) fn base_context<const CLASS: u8>(levels: &[u8], ci: usize, bhl: u32, offsets: &[i8]) -> usize {
    let stride = (1 << bhl) + PAD;
    let at = padded(ci, bhl);
    let clipped = |offset: usize| u32::from(levels[at + offset].min(3));
    let near = clipped(1) + clipped(stride);
    let far = match CLASS {
        CLASS_2D => clipped(stride + 1) + clipped(2 * stride) + clipped(2),
        CLASS_VERT => clipped(2) + clipped(3) + clipped(4),
        _ => clipped(2 * stride) + clipped(3 * stride) + clipped(4 * stride),
    };
    let magnitude = ((near + far + 1) >> 1).min(4) as usize;
    let column = ci >> bhl;
    let offset = match CLASS {
        CLASS_2D => usize::from(offsets[ci].cast_unsigned()),
        CLASS_VERT => 26 + 5 * (ci - (column << bhl)).min(2),
        _ => 26 + 5 * column.min(2),
    };
    magnitude + offset
}

/// `get_br_ctx` for a coefficient other than DC.
#[inline(always)]
pub(crate) fn range_context<const CLASS: u8>(levels: &[u8], ci: usize, bhl: u32) -> usize {
    let column = ci >> bhl;
    let row = ci - (column << bhl);
    let stride = (1 << bhl) + PAD;
    let at = padded(ci, bhl);
    let level = |offset: usize| u32::from(levels[at + offset]);
    let (last, near_origin) = match CLASS {
        CLASS_2D => (level(stride + 1), row < 2 && column < 2),
        CLASS_VERT => (level(2), row == 0),
        _ => (level(2 * stride), column == 0),
    };
    let magnitude = ((level(1) + level(stride) + last + 1) >> 1).min(6) as usize;
    magnitude + if near_origin { 7 } else { 14 }
}

/// `get_br_cost`, the cost of the part of `level` above [`BASE_LEVELS`].
#[inline(always)]
pub(crate) fn range_cost(level: i32, lps: &[i32; 26]) -> i32 {
    let range = level - 1 - BASE_LEVELS;
    let golomb = range - BASE_RANGE;
    let bits = if golomb >= 0 {
        // `get_golomb_cost`: 2 * length - 1 bits for `golomb + 1`.
        (2 * (golomb + 1).ilog2() + 1).cast_signed() << COST_SHIFT
    } else {
        0
    };
    lps[range.min(BASE_RANGE) as usize] + bits
}

/// One bit per coefficient of the block, in storage order.
type Mask = [u64; MAX_COEFFS / 64];

/// One bit for each level above [`BASE_LEVELS`]. Levels are at most 127.
#[inline(always)]
const fn above_base(levels: [u8; 8]) -> u64 {
    // Adding 125 sets the top bit of the bytes above two, and the product
    // gathers the eight bits in the top byte.
    let flags = (u64::from_le_bytes(levels) + 0x7d7d_7d7d_7d7d_7d7d) >> 7 & 0x0101_0101_0101_0101;
    flags.wrapping_mul(0x0102_0408_1020_4080) >> 56
}

/// One bit for each coefficient with a level of at least `smallest` whose
/// reconstruction is not below the original.
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[inline]
fn lowerable(q: &[i32; 8], dq: &[i32; 8], t: &[i32; 8], smallest: i32) -> u64 {
    use core::arch::aarch64::*;
    let load = |v: &[i32; 8], at: usize| {
        let pair = |i: usize| {
            vcreate_s32(u64::from(v[i].cast_unsigned()) | u64::from(v[i + 1].cast_unsigned()) << 32)
        };
        vabsq_s32(vcombine_s32(pair(at), pair(at + 2)))
    };
    let half = |at: usize| {
        let large = vcgeq_s32(load(q, at), vdupq_n_s32(smallest));
        vandq_u32(large, vcgeq_s32(load(dq, at), load(t, at)))
    };
    let flags = vcombine_u16(vmovn_u32(half(0)), vmovn_u32(half(4)));
    let bits = vcombine_u16(
        vcreate_u16(0x0008_0004_0002_0001),
        vcreate_u16(0x0080_0040_0020_0010),
    );
    u64::from(vaddvq_u16(vandq_u16(flags, bits)))
}

/// One bit for each coefficient with a level of at least `smallest` whose
/// reconstruction is not below the original.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse2")]
#[inline]
fn lowerable(q: &[i32; 8], dq: &[i32; 8], t: &[i32; 8], smallest: i32) -> u64 {
    use core::arch::x86_64::*;
    let load = |v: &[i32; 8], at: usize| {
        let v = _mm_setr_epi32(v[at], v[at + 1], v[at + 2], v[at + 3]);
        let sign = _mm_srai_epi32::<31>(v);
        _mm_sub_epi32(_mm_xor_si128(v, sign), sign)
    };
    let half = |at: usize| {
        let small = _mm_cmpgt_epi32(_mm_set1_epi32(smallest), load(q, at));
        _mm_or_si128(small, _mm_cmpgt_epi32(load(t, at), load(dq, at)))
    };
    let stays = _mm_packs_epi32(half(0), half(4));
    let bits = _mm_movemask_epi8(_mm_packs_epi16(stays, stays));
    u64::from(!bits.cast_unsigned() & 0xff)
}

/// One bit for each coefficient with a level of at least `smallest` whose
/// reconstruction is not below the original.
#[inline(always)]
#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
fn lowerable(q: &[i32; 8], dq: &[i32; 8], t: &[i32; 8], smallest: i32) -> u64 {
    (0..8).fold(0, |bits, k| {
        let lowerable = q[k].wrapping_abs() >= smallest && dq[k].wrapping_abs() >= t[k].wrapping_abs();
        bits | u64::from(lowerable) << k
    })
}

/// Removes DC and the `settled` coefficients from `mask`.
#[inline(always)]
fn exclude(mask: &mut Mask, settled: &[i32]) {
    mask[0] &= !1;
    for &ci in settled {
        let ci = ci.cast_unsigned() as usize % MAX_COEFFS;
        mask[ci / 64] &= !(1 << (ci % 64));
    }
}

/// Calls `visit` with the coefficients in `mask`, last to first in storage
/// order.
#[inline(always)]
fn for_each_from_last(mask: &Mask, words: usize, mut visit: impl FnMut(usize)) {
    for (word, &bits) in mask[..words].iter().enumerate().rev() {
        let mut bits = bits;
        while bits != 0 {
            let bit = bits.ilog2();
            bits ^= 1 << bit;
            visit(word * 64 + bit as usize);
        }
    }
}

/// `update_coeff_simple` for the coefficients of `block.scan`. Returns their
/// rate.
///
/// `settled` lists the nonzero coefficients beyond `block.scan`.
#[cfg_attr(target_arch = "aarch64", target_feature(enable = "neon"))]
#[cfg_attr(target_arch = "x86_64", target_feature(enable = "sse2"))]
#[inline]
pub(crate) fn walk<const CLASS: u8>(
    block: &mut Block<'_>,
    costs: &Costs<'_>,
    quantizer: &Quantizer<'_>,
    settled: &[i32],
) -> i32 {
    if block.scan.len() < SHORT_SCAN {
        return walk_scan::<CLASS>(block, costs, quantizer);
    }
    match block.bhl {
        2 => walk_columns::<CLASS, 4>(block, costs, quantizer, settled),
        3 => walk_columns::<CLASS, 8>(block, costs, quantizer, settled),
        4 => walk_columns::<CLASS, 16>(block, costs, quantizer, settled),
        _ => walk_columns::<CLASS, 32>(block, costs, quantizer, settled),
    }
}

#[cfg_attr(target_arch = "aarch64", target_feature(enable = "neon"))]
#[cfg_attr(target_arch = "x86_64", target_feature(enable = "sse2"))]
#[inline]
fn walk_columns<const CLASS: u8, const HEIGHT: usize>(
    block: &mut Block<'_>,
    costs: &Costs<'_>,
    quantizer: &Quantizer<'_>,
    settled: &[i32],
) -> i32 {
    lower_levels::<CLASS, HEIGHT>(block, costs, quantizer, settled);
    rate::<CLASS, HEIGHT>(block, costs, settled)
}

/// The decisions. The original order is the reverse scan order; here it is the
/// reverse storage order, which also visits all neighbors of a coefficient
/// before the coefficient.
#[cfg_attr(target_arch = "aarch64", target_feature(enable = "neon"))]
#[cfg_attr(target_arch = "x86_64", target_feature(enable = "sse2"))]
#[inline]
fn lower_levels<const CLASS: u8, const HEIGHT: usize>(
    block: &mut Block<'_>,
    costs: &Costs<'_>,
    quantizer: &Quantizer<'_>,
    settled: &[i32],
) {
    let bhl = HEIGHT.ilog2();
    let words = block.qcoeff.len().div_ceil(64);
    let smallest = quantizer.smallest();

    // A coefficient whose reconstruction is already below the original only
    // gets worse, so it stays.
    let mut candidates: Mask = [0; MAX_COEFFS / 64];
    for (group, ((q, dq), t)) in block
        .qcoeff
        .as_chunks::<8>()
        .0
        .iter()
        .zip(block.dqcoeff.as_chunks::<8>().0)
        .zip(block.tcoeff.as_chunks::<8>().0)
        .enumerate()
        .take(MAX_COEFFS / 8)
    {
        candidates[group / 8] |= lowerable(q, dq, t, smallest) << (group % 8 * 8);
    }
    exclude(&mut candidates, settled);

    for_each_from_last(&candidates, words, |ci| {
        lower_if_cheaper::<CLASS>(block, costs, quantizer, ci, bhl);
    });
}

/// Lowers the nonzero coefficient `ci` by one level if that is cheaper.
/// Returns the rate of its final level.
#[inline(always)]
fn lower_if_cheaper<const CLASS: u8>(
    block: &mut Block<'_>,
    costs: &Costs<'_>,
    quantizer: &Quantizer<'_>,
    ci: usize,
    bhl: u32,
) -> i32 {
    let quantized = block.qcoeff[ci];
    let level = quantized.wrapping_abs();
    let original = block.tcoeff[ci].wrapping_abs();
    let value = block.dqcoeff[ci].wrapping_abs();
    let base = &costs.base[base_context::<CLASS>(block.levels, ci, bhl, costs.offsets)];
    let low = level - 1;
    let value_low = low.wrapping_mul(quantizer.step(ci)) >> quantizer.shift;
    let mut rate = base[level.min(3) as usize] + SIGN_COST;
    let mut rate_low = base[low.min(3) as usize] + (i32::from(low != 0) << COST_SHIFT);
    if level > BASE_LEVELS {
        let lps = &costs.lps[range_context::<CLASS>(block.levels, ci, bhl)];
        rate += range_cost(level, lps);
        if low > BASE_LEVELS {
            rate_low += range_cost(low, lps);
        }
    }
    // The original subtracts the distortion of a zero from both sides, which
    // cancels.
    let rd = quantizer.rd_cost(rate, quantizer.distortion(original, value, ci));
    let rd_low = quantizer.rd_cost(rate_low, quantizer.distortion(original, value_low, ci));
    // The outcome is close to random, so select and always store.
    let lower = rd_low < rd;
    let sign = quantized >> 31;
    let signed = |v: i32| (v ^ sign).wrapping_sub(sign);
    let level = select_unpredictable(lower, low, level);
    block.qcoeff[ci] = signed(level);
    block.dqcoeff[ci] = select_unpredictable(lower, signed(value_low), block.dqcoeff[ci]);
    block.levels[padded(ci, bhl)] = level.min(127) as u8;
    select_unpredictable(lower, rate_low, rate)
}

/// The walk for short scans, one coefficient at a time in the original order.
fn walk_scan<const CLASS: u8>(
    block: &mut Block<'_>,
    costs: &Costs<'_>,
    quantizer: &Quantizer<'_>,
) -> i32 {
    let bhl = block.bhl;
    let smallest = quantizer.smallest();
    let mut rate = 0;
    for &ci in block.scan.iter().rev() {
        let ci = usize::from(ci.cast_unsigned());
        let level = block.qcoeff[ci].wrapping_abs();
        if level >= smallest && block.dqcoeff[ci].wrapping_abs() >= block.tcoeff[ci].wrapping_abs()
        {
            rate += lower_if_cheaper::<CLASS>(block, costs, quantizer, ci, bhl);
            continue;
        }
        let context = base_context::<CLASS>(block.levels, ci, bhl, costs.offsets);
        rate += costs.base[context][level.min(3) as usize];
        if level != 0 {
            rate += SIGN_COST;
        }
        if level > BASE_LEVELS {
            let context = range_context::<CLASS>(block.levels, ci, bhl);
            rate += range_cost(level, &costs.lps[context]);
        }
    }
    rate
}

/// The rate of the coefficients of `block.scan` at their final levels.
#[inline(always)]
fn rate<const CLASS: u8, const HEIGHT: usize>(
    block: &Block<'_>,
    costs: &Costs<'_>,
    settled: &[i32],
) -> i32 {
    let bhl = HEIGHT.ilog2();
    let stride = HEIGHT + PAD;
    let count = block.qcoeff.len();
    let words = count.div_ceil(64);

    // `4 * context + min(level, 3)` for every coefficient.
    let mut entries = [[0_u8; HEIGHT]; MAX_WIDTH];
    let mut large: Mask = [0; MAX_COEFFS / 64];
    let mut coded = 0_u32;
    for (column, (entries, offsets)) in entries
        .iter_mut()
        .zip(costs.offsets.as_chunks::<HEIGHT>().0)
        .enumerate()
    {
        let rows = |offset: usize| -> &[u8; HEIGHT] {
            block.levels[column * stride + offset..][..HEIGHT]
                .try_into()
                .expect("a column has HEIGHT rows")
        };
        let level = rows(0);
        let near = [rows(1), rows(stride)];
        let far = match CLASS {
            CLASS_2D => [rows(stride + 1), rows(2 * stride), rows(2)],
            CLASS_VERT => [rows(2), rows(3), rows(4)],
            _ => [rows(2 * stride), rows(3 * stride), rows(4 * stride)],
        };
        let mut nonzero = 0_u8;
        for r in 0..HEIGHT {
            let magnitude = near[0][r].min(3)
                + near[1][r].min(3)
                + far[0][r].min(3)
                + far[1][r].min(3)
                + far[2][r].min(3);
            let offset = match CLASS {
                CLASS_2D => offsets[r].cast_unsigned(),
                CLASS_VERT => 26 + 5 * (r as u8).min(2),
                _ => 26 + 5 * (column as u8).min(2),
            };
            entries[r] =
                ((((magnitude + 1) >> 1).min(4) + offset) << 2) | level[r].min(3);
            nonzero += u8::from(level[r] != 0);
        }
        coded += u32::from(nonzero);
        let mut bits = 0_u64;
        if HEIGHT == 4 {
            bits = above_base([level[0], level[1], level[2], level[3], 0, 0, 0, 0]);
        } else {
            for (byte, level) in level.as_chunks::<8>().0.iter().enumerate() {
                bits |= above_base(*level) << (8 * byte);
            }
        }
        let at = column * HEIGHT;
        large[at / 64] |= bits << (at % 64);
    }
    exclude(&mut large, settled);

    // One sign for each nonzero coefficient of the walk.
    let outside = settled.len() as u32 + u32::from(block.qcoeff[0] != 0);
    let mut rate = (coded - outside).cast_signed() << COST_SHIFT;
    let base = costs.base.as_flattened();
    let entries = &entries.as_flattened()[..count];
    for &ci in block.scan {
        let entry = usize::from(entries[usize::from(ci.cast_unsigned())]);
        // Each context has eight costs, of which the first four are used.
        rate += base[(entry & !3) * 2 + (entry & 3)];
    }
    for_each_from_last(&large, words, |ci| {
        rate += range_cost(
            block.qcoeff[ci].wrapping_abs(),
            &costs.lps[range_context::<CLASS>(block.levels, ci, bhl)],
        );
    });
    rate
}
