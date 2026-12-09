// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/bit_cost.{h,c} and bit_cost_inc.h.

#![forbid(unsafe_code)]

use super::super::constants::{BROTLI_CODE_LENGTH_CODES, BROTLI_REPEAT_ZERO_CODE_LENGTH};
use super::fast_log::fast_log2;
use super::histogram::Histogram;

pub(crate) fn brotli_bits_entropy(population: &[u32], size: usize) -> f64 {
    let mut sum = 0usize;
    let mut retval = 0.0f64;
    for &val in &population[..size] {
        let p = val as usize;
        sum += p;
        retval -= (p as f64) * fast_log2(p);
    }
    if sum != 0 {
        retval += (sum as f64) * fast_log2(sum);
    }
    if retval < (sum as f64) {
        retval = sum as f64;
    }
    retval
}

pub(crate) fn brotli_population_cost<const N: usize>(histogram: &Histogram<N>) -> f64 {
    const K_ONE_SYMBOL_HISTOGRAM_COST: f64 = 12.0;
    const K_TWO_SYMBOL_HISTOGRAM_COST: f64 = 20.0;
    const K_THREE_SYMBOL_HISTOGRAM_COST: f64 = 28.0;
    const K_FOUR_SYMBOL_HISTOGRAM_COST: f64 = 37.0;

    if histogram.total_count == 0 {
        return K_ONE_SYMBOL_HISTOGRAM_COST;
    }
    let mut count = 0usize;
    let mut s = [0usize; 5];
    for (i, &val) in histogram.data.iter().enumerate() {
        if val > 0 {
            s[count] = i;
            count += 1;
            if count > 4 {
                break;
            }
        }
    }
    if count == 1 {
        return K_ONE_SYMBOL_HISTOGRAM_COST;
    }
    if count == 2 {
        return K_TWO_SYMBOL_HISTOGRAM_COST + (histogram.total_count as f64);
    }
    if count == 3 {
        let histo0 = histogram.data[s[0]];
        let histo1 = histogram.data[s[1]];
        let histo2 = histogram.data[s[2]];
        let histomax = histo0.max(histo1.max(histo2));
        return K_THREE_SYMBOL_HISTOGRAM_COST + (2 * (histo0 + histo1 + histo2)) as f64
            - (histomax as f64);
    }
    if count == 4 {
        let mut histo = [
            histogram.data[s[0]],
            histogram.data[s[1]],
            histogram.data[s[2]],
            histogram.data[s[3]],
        ];
        for i in 0..4 {
            for j in (i + 1)..4 {
                if histo[j] > histo[i] {
                    histo.swap(j, i);
                }
            }
        }
        let h23 = histo[2] + histo[3];
        let histomax = h23.max(histo[0]);
        return K_FOUR_SYMBOL_HISTOGRAM_COST
            + (3 * h23) as f64
            + (2 * (histo[0] + histo[1])) as f64
            - (histomax as f64);
    }

    let mut bits = 0.0f64;
    let mut max_depth = 1usize;
    let mut depth_histo = [0u32; BROTLI_CODE_LENGTH_CODES as usize];
    let log2total = fast_log2(histogram.total_count);
    let mut i = 0usize;
    while i < N {
        if histogram.data[i] > 0 {
            let log2p = log2total - fast_log2(histogram.data[i] as usize);
            let mut depth = (log2p + 0.5) as usize;
            bits += (histogram.data[i] as f64) * log2p;
            if depth > 15 {
                depth = 15;
            }
            if depth > max_depth {
                max_depth = depth;
            }
            depth_histo[depth] += 1;
            i += 1;
        } else {
            let mut reps = 1u32;
            let mut k = i + 1;
            while k < N && histogram.data[k] == 0 {
                reps += 1;
                k += 1;
            }
            i += reps as usize;
            if i == N {
                break;
            }
            if reps < 3 {
                depth_histo[0] += reps;
            } else {
                reps -= 2;
                while reps > 0 {
                    depth_histo[BROTLI_REPEAT_ZERO_CODE_LENGTH as usize] += 1;
                    bits += 3.0;
                    reps >>= 3;
                }
            }
        }
    }
    bits += (18 + 2 * max_depth) as f64;
    bits += brotli_bits_entropy(&depth_histo, BROTLI_CODE_LENGTH_CODES as usize);
    bits
}
