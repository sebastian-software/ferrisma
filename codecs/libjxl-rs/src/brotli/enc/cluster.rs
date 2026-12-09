// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/cluster.{h,c} and cluster_inc.h.

#![forbid(unsafe_code)]

use super::bit_cost::brotli_population_cost;
use super::fast_log::fast_log2;
use super::histogram::Histogram;
use super::memory::{EncMemoryManager, Zeroable};

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct HistogramPair {
    pub(crate) idx1: u32,
    pub(crate) idx2: u32,
    pub(crate) cost_combo: f64,
    pub(crate) cost_diff: f64,
}

#[inline]
fn histogram_pair_is_less(p1: &HistogramPair, p2: &HistogramPair) -> bool {
    if p1.cost_diff != p2.cost_diff {
        p1.cost_diff > p2.cost_diff
    } else {
        (p1.idx2 - p1.idx1) > (p2.idx2 - p2.idx1)
    }
}

#[inline]
fn cluster_cost_diff(size_a: usize, size_b: usize) -> f64 {
    let size_c = size_a + size_b;
    (size_a as f64) * fast_log2(size_a) + (size_b as f64) * fast_log2(size_b)
        - (size_c as f64) * fast_log2(size_c)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_compare_and_push_to_queue<const N: usize>(
    out: &[Histogram<N>],
    tmp: &mut Histogram<N>,
    cluster_size: &[u32],
    mut idx1: u32,
    mut idx2: u32,
    max_num_pairs: usize,
    pairs: &mut [HistogramPair],
    num_pairs: &mut usize,
) {
    let mut is_good_pair = false;
    if idx1 == idx2 {
        return;
    }
    if idx2 < idx1 {
        std::mem::swap(&mut idx1, &mut idx2);
    }
    let mut p = HistogramPair {
        idx1,
        idx2,
        cost_combo: 0.0,
        cost_diff: 0.5
            * cluster_cost_diff(
                cluster_size[idx1 as usize] as usize,
                cluster_size[idx2 as usize] as usize,
            ),
    };
    p.cost_diff -= out[idx1 as usize].bit_cost;
    p.cost_diff -= out[idx2 as usize].bit_cost;

    if out[idx1 as usize].total_count == 0 {
        p.cost_combo = out[idx2 as usize].bit_cost;
        is_good_pair = true;
    } else if out[idx2 as usize].total_count == 0 {
        p.cost_combo = out[idx1 as usize].bit_cost;
        is_good_pair = true;
    } else {
        let threshold = if *num_pairs == 0 {
            1e99
        } else {
            0.0f64.max(pairs[0].cost_diff)
        };
        *tmp = out[idx1 as usize];
        tmp.add_histogram(&out[idx2 as usize]);
        let cost_combo = brotli_population_cost(tmp);
        if cost_combo < threshold - p.cost_diff {
            p.cost_combo = cost_combo;
            is_good_pair = true;
        }
    }
    if is_good_pair {
        p.cost_diff += p.cost_combo;
        if *num_pairs > 0 && histogram_pair_is_less(&pairs[0], &p) {
            if *num_pairs < max_num_pairs {
                pairs[*num_pairs] = pairs[0];
                *num_pairs += 1;
            }
            pairs[0] = p;
        } else if *num_pairs < max_num_pairs {
            pairs[*num_pairs] = p;
            *num_pairs += 1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_histogram_combine<const N: usize>(
    out: &mut [Histogram<N>],
    tmp: &mut Histogram<N>,
    cluster_size: &mut [u32],
    symbols: &mut [u32],
    clusters: &mut [u32],
    pairs: &mut [HistogramPair],
    mut num_clusters: usize,
    symbols_size: usize,
    max_clusters: usize,
    max_num_pairs: usize,
) -> usize {
    let mut cost_diff_threshold = 0.0f64;
    let mut min_cluster_size = 1usize;
    let mut num_pairs = 0usize;

    for idx1 in 0..num_clusters {
        for idx2 in (idx1 + 1)..num_clusters {
            brotli_compare_and_push_to_queue(
                out,
                tmp,
                cluster_size,
                clusters[idx1],
                clusters[idx2],
                max_num_pairs,
                pairs,
                &mut num_pairs,
            );
        }
    }

    while num_clusters > min_cluster_size {
        if pairs[0].cost_diff >= cost_diff_threshold {
            cost_diff_threshold = 1e99;
            min_cluster_size = max_clusters;
            continue;
        }
        let best_idx1 = pairs[0].idx1;
        let best_idx2 = pairs[0].idx2;
        let h2 = out[best_idx2 as usize];
        out[best_idx1 as usize].add_histogram(&h2);
        out[best_idx1 as usize].bit_cost = pairs[0].cost_combo;
        cluster_size[best_idx1 as usize] += cluster_size[best_idx2 as usize];
        for sym in &mut symbols[..symbols_size] {
            if *sym == best_idx2 {
                *sym = best_idx1;
            }
        }
        for i in 0..num_clusters {
            if clusters[i] == best_idx2 {
                clusters.copy_within((i + 1)..num_clusters, i);
                break;
            }
        }
        num_clusters -= 1;

        let mut copy_to_idx = 0usize;
        for i in 0..num_pairs {
            let p = pairs[i];
            if p.idx1 == best_idx1
                || p.idx2 == best_idx1
                || p.idx1 == best_idx2
                || p.idx2 == best_idx2
            {
                continue;
            }
            if histogram_pair_is_less(&pairs[0], &p) {
                let front = pairs[0];
                pairs[0] = p;
                pairs[copy_to_idx] = front;
            } else {
                pairs[copy_to_idx] = p;
            }
            copy_to_idx += 1;
        }
        num_pairs = copy_to_idx;

        for &c in &clusters[..num_clusters] {
            brotli_compare_and_push_to_queue(
                out,
                tmp,
                cluster_size,
                best_idx1,
                c,
                max_num_pairs,
                pairs,
                &mut num_pairs,
            );
        }
    }
    num_clusters
}

#[inline]
pub(crate) fn brotli_histogram_bit_cost_distance<const N: usize>(
    histogram: &Histogram<N>,
    candidate: &Histogram<N>,
    tmp: &mut Histogram<N>,
) -> f64 {
    if histogram.total_count == 0 {
        0.0
    } else {
        *tmp = *histogram;
        tmp.add_histogram(candidate);
        brotli_population_cost(tmp) - candidate.bit_cost
    }
}

pub(crate) fn brotli_histogram_remap<const N: usize>(
    input: &[Histogram<N>],
    clusters: &[u32],
    num_clusters: usize,
    out: &mut [Histogram<N>],
    tmp: &mut Histogram<N>,
    symbols: &mut [u32],
) {
    let in_size = input.len();
    for i in 0..in_size {
        let mut best_out = if i == 0 { symbols[0] } else { symbols[i - 1] };
        let mut best_bits =
            brotli_histogram_bit_cost_distance(&input[i], &out[best_out as usize], tmp);
        for &c in &clusters[..num_clusters] {
            let cur_bits = brotli_histogram_bit_cost_distance(&input[i], &out[c as usize], tmp);
            if cur_bits < best_bits {
                best_bits = cur_bits;
                best_out = c;
            }
        }
        symbols[i] = best_out;
    }

    for &c in &clusters[..num_clusters] {
        out[c as usize].clear();
    }
    for i in 0..in_size {
        out[symbols[i] as usize].add_histogram(&input[i]);
    }
}

pub(crate) fn brotli_histogram_reindex<const N: usize>(
    m: &mut EncMemoryManager,
    out: &mut [Histogram<N>],
    symbols: &mut [u32],
    length: usize,
) -> usize
where
    Histogram<N>: Zeroable,
{
    const K_INVALID_INDEX: u32 = u32::MAX;
    let mut new_index = m.alloc::<u32>(length);
    if m.is_oom() {
        return 0;
    }
    new_index.as_mut_slice().fill(K_INVALID_INDEX);
    let mut next_index = 0u32;
    for &sym in &symbols[..length] {
        if new_index[sym as usize] == K_INVALID_INDEX {
            new_index[sym as usize] = next_index;
            next_index += 1;
        }
    }
    let mut tmp = m.alloc::<Histogram<N>>(next_index as usize);
    if m.is_oom() {
        return 0;
    }
    let mut write_idx = 0u32;
    for sym in &mut symbols[..length] {
        let mapped = new_index[*sym as usize];
        if mapped == write_idx {
            tmp[write_idx as usize] = out[*sym as usize];
            write_idx += 1;
        }
        *sym = mapped;
    }
    m.free(&mut new_index);
    out[..write_idx as usize].copy_from_slice(&tmp.as_slice()[..write_idx as usize]);
    m.free(&mut tmp);
    write_idx as usize
}

pub(crate) fn brotli_cluster_histograms<const N: usize>(
    m: &mut EncMemoryManager,
    input: &[Histogram<N>],
    max_histograms: usize,
    out: &mut [Histogram<N>],
    out_size: &mut usize,
    histogram_symbols: &mut [u32],
) where
    Histogram<N>: Zeroable,
{
    let in_size = input.len();
    let mut cluster_size = m.alloc::<u32>(in_size);
    let mut clusters = m.alloc::<u32>(in_size);
    let mut num_clusters = 0usize;
    const MAX_INPUT_HISTOGRAMS: usize = 64;
    let pairs_capacity = MAX_INPUT_HISTOGRAMS * MAX_INPUT_HISTOGRAMS / 2;
    let mut pairs = m.alloc::<HistogramPair>(pairs_capacity + 1);
    let Some(mut tmp) = m.alloc_one::<Histogram<N>>() else {
        return;
    };
    if m.is_oom() {
        return;
    }

    cluster_size.as_mut_slice().fill(1);
    for i in 0..in_size {
        out[i] = input[i];
        out[i].bit_cost = brotli_population_cost(&input[i]);
        histogram_symbols[i] = i as u32;
    }

    let mut i = 0usize;
    while i < in_size {
        let num_to_combine = (in_size - i).min(MAX_INPUT_HISTOGRAMS);
        for j in 0..num_to_combine {
            clusters[num_clusters + j] = (i + j) as u32;
        }
        let num_new_clusters = brotli_histogram_combine(
            out,
            &mut tmp,
            cluster_size.as_mut_slice(),
            &mut histogram_symbols[i..],
            &mut clusters.as_mut_slice()[num_clusters..],
            pairs.as_mut_slice(),
            num_to_combine,
            num_to_combine,
            max_histograms,
            pairs_capacity,
        );
        num_clusters += num_new_clusters;
        i += MAX_INPUT_HISTOGRAMS;
    }

    {
        let max_num_pairs = (64 * num_clusters).min((num_clusters / 2) * num_clusters);
        m.ensure_capacity(&mut pairs, max_num_pairs + 1);
        if m.is_oom() {
            return;
        }
        num_clusters = brotli_histogram_combine(
            out,
            &mut tmp,
            cluster_size.as_mut_slice(),
            histogram_symbols,
            clusters.as_mut_slice(),
            pairs.as_mut_slice(),
            num_clusters,
            in_size,
            max_histograms,
            max_num_pairs,
        );
    }

    m.free(&mut pairs);
    m.free(&mut cluster_size);

    brotli_histogram_remap(
        input,
        clusters.as_slice(),
        num_clusters,
        out,
        &mut tmp,
        histogram_symbols,
    );
    drop(tmp);
    m.free(&mut clusters);

    *out_size = brotli_histogram_reindex(m, out, histogram_symbols, in_size);
}
