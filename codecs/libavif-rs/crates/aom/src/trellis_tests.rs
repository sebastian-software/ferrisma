//! Compares [`crate::trellis::walk`] with a direct translation of
//! `update_coeff_simple`. The module is separate because `trellis` forbids
//! `unsafe`, which the call of a function with target features needs.

use crate::trellis::*;

/// xorshift64*.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 16
    }

    fn below(&mut self, limit: i32) -> i32 {
        (self.next() % u64::from(limit.cast_unsigned())) as i32
    }
}

/// Cost tables with the differences that `av1_fill_coeff_costs` stores.
fn tables(random: &mut Random) -> ([[i32; 8]; 42], [[i32; 26]; 21]) {
    let mut base = [[0; 8]; 42];
    for row in &mut base {
        for cost in &mut row[..4] {
            *cost = random.below(3000);
        }
        row[5] = row[1] + SIGN_COST - row[0];
        row[6] = row[2] - row[1];
        row[7] = row[3] - row[2];
    }
    let mut lps = [[0; 26]; 21];
    for row in &mut lps {
        for cost in &mut row[..13] {
            *cost = random.below(4000);
        }
        row[13] = row[0];
        for i in 1..13 {
            row[13 + i] = row[i] - row[i - 1];
        }
    }
    (base, lps)
}

/// `update_coeff_simple` of libaom 3.15.2, one coefficient at a time in
/// reverse scan order.
fn reference<const CLASS: u8>(
    block: &mut Block<'_>,
    costs: &Costs<'_>,
    quantizer: &Quantizer<'_>,
) -> i32 {
    let golomb_diff = |level: i32| {
        let r = level - 14;
        if r < 1 {
            0
        } else if r == 1 {
            512
        } else if r & (r - 1) == 0 {
            1024
        } else {
            0
        }
    };
    let mut accumulated = 0;
    for &ci in block.scan.iter().rev() {
        let ci = ci as usize;
        let q = block.qcoeff[ci];
        let context = base_context::<CLASS>(block.levels, ci, block.bhl, costs.offsets);
        let base = &costs.base[context];
        if q == 0 {
            accumulated += base[0];
            continue;
        }
        let level = q.abs();
        let (t, dq) = (block.tcoeff[ci].abs(), block.dqcoeff[ci].abs());
        let mut rate = base[level.min(3) as usize] + SIGN_COST;
        let mut diff = if level <= 3 { base[level as usize + 4] } else { 0 };
        if level > 2 {
            let lps = &costs.lps[range_context::<CLASS>(block.levels, ci, block.bhl)];
            rate += range_cost(level, lps);
            if level <= 15 {
                diff += lps[(level - 3).min(12) as usize + 13];
            }
            diff += golomb_diff(level);
        }
        if dq < t || (quantizer.sharpness != 0 && level == 1) {
            accumulated += rate;
            continue;
        }
        let low = level - 1;
        let dq_low = (low * quantizer.step(ci)) >> quantizer.shift;
        let zero = quantizer.distortion(t, 0, ci);
        let distortion = quantizer.distortion(t, dq, ci) - zero;
        let distortion_low = if low == 0 {
            0
        } else {
            quantizer.distortion(t, dq_low, ci) - zero
        };
        let rate_low = rate - diff;
        if quantizer.rd_cost(rate_low, distortion_low) < quantizer.rd_cost(rate, distortion) {
            block.qcoeff[ci] = if q < 0 { -low } else { low };
            block.dqcoeff[ci] = match (low, q < 0) {
                (0, _) => 0,
                (_, true) => -dq_low,
                (_, false) => dq_low,
            };
            block.levels[padded(ci, block.bhl)] = low.min(127) as u8;
            accumulated += rate_low;
        } else {
            accumulated += rate;
        }
    }
    accumulated
}

/// The scan orders of the three classes: diagonals, and rows or columns.
fn scan_order<const CLASS: u8>(width: usize, height: usize) -> Vec<i16> {
    let mut order: Vec<(usize, usize)> = (0..width)
        .flat_map(|column| (0..height).map(move |row| (column, row)))
        .collect();
    order.sort_by_key(|&(column, row)| match CLASS {
        CLASS_2D => (column + row, row),
        CLASS_VERT => (row, column),
        _ => (column, row),
    });
    order
        .into_iter()
        .map(|(column, row)| (column * height + row) as i16)
        .collect()
}

fn compare<const CLASS: u8>(random: &mut Random, width: usize, height: usize) {
    let count = width * height;
    let bhl = height.ilog2();
    let scan = scan_order::<CLASS>(width, height);
    let (base, lps) = tables(random);
    let offsets: Vec<i8> = (0..count).map(|_| random.below(38) as i8).collect();
    let matrix: Vec<u8> = (0..count).map(|_| 16 + random.below(120) as u8).collect();
    let shift = (random.below(3)) as u32;
    let dequant = 8 + random.below(400) as i16;
    let quantizer = Quantizer {
        dequant,
        iqmatrix: (random.below(2) == 0).then_some(&matrix),
        qmatrix: (random.below(2) == 0).then_some(&matrix),
        shift,
        rdmult: i64::from(1 + random.below(1 << 16)),
        sharpness: i32::from(random.below(4) == 0),
    };
    // `last` scan positions belong to the walk; up to three nonzero
    // coefficients follow, as after the end-of-block search.
    let last = 1 + random.below(count as i32 - 1) as usize;
    let largest = [2, 4, 20, 200][random.below(4) as usize];
    let (mut t, mut q, mut dq) = (vec![0; count], vec![0; count], vec![0; count]);
    let mut settled = Vec::new();
    for (at, &ci) in scan.iter().enumerate() {
        let ci = ci as usize;
        let beyond = at > last;
        if (beyond && settled.len() == 3) || random.below(2) == 0 {
            continue;
        }
        let level = 1 + random.below(largest);
        let step = quantizer.step(ci);
        let value = (level * step) >> shift;
        let sign = 1 - 2 * random.below(2);
        q[ci] = sign * level;
        dq[ci] = sign * value;
        t[ci] = sign * (value + random.below(step + 1) - step / 2).max(0);
        if beyond {
            settled.push(ci as i32);
        }
    }
    let mut levels = vec![0_u8; (width + PAD) * (height + PAD)];
    for (ci, &q) in q.iter().enumerate() {
        levels[padded(ci, bhl)] = q.abs().min(127) as u8;
    }
    let costs = Costs {
        base: &base,
        lps: &lps,
        offsets: &offsets,
    };
    let run = |walk: &dyn Fn(&mut Block<'_>) -> i32| {
        let (mut q, mut dq, mut levels) = (q.clone(), dq.clone(), levels.clone());
        let rate = walk(&mut Block {
            scan: &scan[1..=last],
            tcoeff: &t,
            qcoeff: &mut q,
            dqcoeff: &mut dq,
            levels: &mut levels,
            bhl,
        });
        (rate, q, dq, levels)
    };
    let expected = run(&|block| reference::<CLASS>(block, &costs, &quantizer));
    // SAFETY: NEON and SSE2 are part of the baseline of the two targets that
    // give `walk` a target feature.
    let actual = run(&|block| unsafe { walk::<CLASS>(block, &costs, &quantizer, &settled) });
    assert_eq!(actual, expected, "class {CLASS}, {width}x{height}");
}

#[test]
fn walk_matches_update_coeff_simple() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for _ in 0..200 {
        for width in [4, 8, 16, 32] {
            for height in [4, 8, 16, 32] {
                compare::<CLASS_2D>(&mut random, width, height);
                compare::<CLASS_HORIZ>(&mut random, width, height);
                compare::<CLASS_VERT>(&mut random, width, height);
            }
        }
    }
}
