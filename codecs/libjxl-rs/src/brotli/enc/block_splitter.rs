// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/block_splitter.{h,c} and
// c/enc/block_splitter_inc.h.

#![forbid(unsafe_code)]

use super::super::constants::BROTLI_MAX_NUMBER_OF_BLOCK_TYPES;
use super::bit_cost::brotli_population_cost;
use super::cluster::{HistogramPair, brotli_histogram_bit_cost_distance, brotli_histogram_combine};
use super::command::Command;
use super::fast_log::fast_log2;
use super::histogram::{
    Histogram, HistogramCommand, HistogramDistance, HistogramLiteral, clear_histograms,
};
use super::memory::{EncBuf, EncMemoryManager, Zeroable};
use super::params::{BrotliEncoderParams, HQ_ZOPFLIFICATION_QUALITY};

const K_MAX_LITERAL_HISTOGRAMS: usize = 100;
const K_MAX_COMMAND_HISTOGRAMS: usize = 50;
const K_LITERAL_BLOCK_SWITCH_COST: f64 = 28.1;
const K_COMMAND_BLOCK_SWITCH_COST: f64 = 13.5;
const K_DISTANCE_BLOCK_SWITCH_COST: f64 = 14.6;
const K_LITERAL_STRIDE_LENGTH: usize = 70;
const K_COMMAND_STRIDE_LENGTH: usize = 40;
const K_DISTANCE_STRIDE_LENGTH: usize = 40;
const K_SYMBOLS_PER_LITERAL_HISTOGRAM: usize = 544;
const K_SYMBOLS_PER_COMMAND_HISTOGRAM: usize = 530;
const K_SYMBOLS_PER_DISTANCE_HISTOGRAM: usize = 544;
const K_MIN_LENGTH_FOR_BLOCK_SPLITTING: usize = 128;
const K_ITER_MUL_FOR_REFINING: usize = 2;
const K_MIN_ITERS_FOR_REFINING: usize = 100;

const HISTOGRAMS_PER_BATCH: usize = 64;
const CLUSTERS_PER_BATCH: usize = 16;

pub(crate) struct BlockSplit {
    pub(crate) num_types: usize,
    pub(crate) num_blocks: usize,
    pub(crate) types: EncBuf<u8>,
    pub(crate) lengths: EncBuf<u32>,
}

impl BlockSplit {
    pub(crate) fn new() -> Self {
        Self {
            num_types: 0,
            num_blocks: 0,
            types: EncBuf::empty(),
            lengths: EncBuf::empty(),
        }
    }

    pub(crate) fn destroy(&mut self, m: &mut EncMemoryManager) {
        m.free(&mut self.types);
        m.free(&mut self.lengths);
    }
}

fn count_literals(cmds: &[Command]) -> usize {
    let mut total_length = 0usize;
    for cmd in cmds {
        total_length += cmd.insert_len as usize;
    }
    total_length
}

fn copy_literals_to_byte_array(
    cmds: &[Command],
    data: &[u8],
    offset: usize,
    mask: usize,
    literals: &mut [u8],
) {
    let mut pos = 0usize;
    let mut from_pos = offset & mask;
    for cmd in cmds {
        let mut insert_len = cmd.insert_len as usize;
        if from_pos + insert_len > mask {
            let head_size = mask + 1 - from_pos;
            literals[pos..pos + head_size].copy_from_slice(&data[from_pos..from_pos + head_size]);
            from_pos = 0;
            pos += head_size;
            insert_len -= head_size;
        }
        if insert_len > 0 {
            literals[pos..pos + insert_len].copy_from_slice(&data[from_pos..from_pos + insert_len]);
            pos += insert_len;
        }
        from_pos = (from_pos + insert_len + (cmd.copy_len() as usize)) & mask;
    }
}

#[inline]
fn my_rand(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(16807);
    *seed
}

#[inline]
fn bit_cost(count: usize) -> f64 {
    if count == 0 { -2.0 } else { fast_log2(count) }
}

trait SymbolElem: Copy {
    fn as_usize(self) -> usize;
}

impl SymbolElem for u8 {
    #[inline]
    fn as_usize(self) -> usize {
        self as usize
    }
}

impl SymbolElem for u16 {
    #[inline]
    fn as_usize(self) -> usize {
        self as usize
    }
}

fn initial_entropy_codes<T: SymbolElem, const N: usize>(
    data: &[T],
    stride: usize,
    num_histograms: usize,
    histograms: &mut [Histogram<N>],
) {
    let length = data.len();
    let mut seed = 7u32;
    let block_length = length / num_histograms;
    clear_histograms(&mut histograms[..num_histograms]);
    for (i, histo) in histograms.iter_mut().enumerate().take(num_histograms) {
        let mut pos = length * i / num_histograms;
        if i != 0 {
            pos += (my_rand(&mut seed) as usize) % block_length;
        }
        if pos + stride >= length {
            pos = length - stride - 1;
        }
        histo.total_count += stride;
        for &sym in &data[pos..pos + stride] {
            histo.data[sym.as_usize()] += 1;
        }
    }
}

fn random_sample<T: SymbolElem, const N: usize>(
    seed: &mut u32,
    data: &[T],
    mut stride: usize,
    sample: &mut Histogram<N>,
) {
    let length = data.len();
    let mut pos = 0usize;
    if stride >= length {
        stride = length;
    } else {
        pos = (my_rand(seed) as usize) % (length - stride + 1);
    }
    sample.total_count += stride;
    for &sym in &data[pos..pos + stride] {
        sample.data[sym.as_usize()] += 1;
    }
}

fn refine_entropy_codes<T: SymbolElem, const N: usize>(
    data: &[T],
    stride: usize,
    num_histograms: usize,
    histograms: &mut [Histogram<N>],
    tmp: &mut Histogram<N>,
) {
    let length = data.len();
    let mut iters = K_ITER_MUL_FOR_REFINING * length / stride + K_MIN_ITERS_FOR_REFINING;
    let mut seed = 7u32;
    iters = iters.div_ceil(num_histograms) * num_histograms;
    for iter in 0..iters {
        tmp.clear();
        random_sample(&mut seed, data, stride, tmp);
        histograms[iter % num_histograms].add_histogram(tmp);
    }
}

#[allow(clippy::too_many_arguments)]
fn find_blocks<T: SymbolElem, const N: usize>(
    data: &[T],
    block_switch_bitcost: f64,
    num_histograms: usize,
    histograms: &[Histogram<N>],
    insert_cost: &mut [f64],
    cost: &mut [f64],
    switch_signal: &mut [u8],
    block_id: &mut [u8],
) -> usize {
    let length = data.len();
    let bitmap_len = (num_histograms + 7) >> 3;
    let mut num_blocks = 1usize;
    debug_assert!(num_histograms <= 256);

    if num_histograms <= 1 {
        block_id[..length].fill(0);
        return 1;
    }

    insert_cost[..N * num_histograms].fill(0.0);
    for i in 0..num_histograms {
        insert_cost[i] = fast_log2((histograms[i].total_count as u32) as usize);
    }
    for i in (0..N).rev() {
        for j in 0..num_histograms {
            insert_cost[i * num_histograms + j] =
                insert_cost[j] - bit_cost(histograms[j].data[i] as usize);
        }
    }

    cost[..num_histograms].fill(0.0);
    switch_signal[..length * bitmap_len].fill(0);
    for byte_ix in 0..length {
        let ix = byte_ix * bitmap_len;
        let symbol = data[byte_ix].as_usize();
        let insert_cost_ix = symbol * num_histograms;
        let mut min_cost = 1e99f64;
        let mut block_switch_cost = block_switch_bitcost;
        const PROLOGUE_LENGTH: usize = 2000;
        const MULTIPLIER: f64 = 0.07 / 2000.0;
        for k in 0..num_histograms {
            cost[k] += insert_cost[insert_cost_ix + k];
            if cost[k] < min_cost {
                min_cost = cost[k];
                block_id[byte_ix] = k as u8;
            }
        }
        if byte_ix < PROLOGUE_LENGTH {
            block_switch_cost *= 0.77 + MULTIPLIER * (byte_ix as f64);
        }
        for k in 0..num_histograms {
            cost[k] -= min_cost;
            if cost[k] >= block_switch_cost {
                let mask = 1u8 << (k & 7);
                cost[k] = block_switch_cost;
                switch_signal[ix + (k >> 3)] |= mask;
            }
        }
    }

    let mut byte_ix = length - 1;
    let mut ix = byte_ix * bitmap_len;
    let mut cur_id = block_id[byte_ix];
    while byte_ix > 0 {
        let mask = 1u8 << (cur_id & 7);
        byte_ix -= 1;
        ix -= bitmap_len;
        if (switch_signal[ix + ((cur_id as usize) >> 3)] & mask) != 0 && cur_id != block_id[byte_ix]
        {
            cur_id = block_id[byte_ix];
            num_blocks += 1;
        }
        block_id[byte_ix] = cur_id;
    }
    num_blocks
}

fn remap_block_ids(block_ids: &mut [u8], new_id: &mut [u16], num_histograms: usize) -> usize {
    const K_INVALID_ID: u16 = 256;
    let mut next_id = 0u16;
    new_id[..num_histograms].fill(K_INVALID_ID);
    for &id in block_ids.iter() {
        if new_id[id as usize] == K_INVALID_ID {
            new_id[id as usize] = next_id;
            next_id += 1;
        }
    }
    for id in block_ids.iter_mut() {
        *id = new_id[*id as usize] as u8;
    }
    next_id as usize
}

fn build_block_histograms<T: SymbolElem, const N: usize>(
    data: &[T],
    block_ids: &[u8],
    num_histograms: usize,
    histograms: &mut [Histogram<N>],
) {
    clear_histograms(&mut histograms[..num_histograms]);
    for (&sym, &bid) in data.iter().zip(block_ids.iter()) {
        histograms[bid as usize].add(sym.as_usize());
    }
}

fn cluster_blocks<T: SymbolElem, const N: usize>(
    m: &mut EncMemoryManager,
    data: &[T],
    num_blocks: usize,
    block_ids: &[u8],
    split: &mut BlockSplit,
) where
    Histogram<N>: Zeroable,
{
    let length = data.len();
    let mut histogram_symbols = m.alloc::<u32>(num_blocks);
    let mut u32_buf = m.alloc::<u32>(num_blocks + 4 * HISTOGRAMS_PER_BATCH);
    let expected_num_clusters = CLUSTERS_PER_BATCH * num_blocks.div_ceil(HISTOGRAMS_PER_BATCH);
    let mut all_histograms_size = 0usize;
    let mut all_histograms = m.alloc::<Histogram<N>>(expected_num_clusters);
    let mut cluster_size_size = 0usize;
    let mut cluster_size = m.alloc::<u32>(expected_num_clusters);
    let mut num_clusters = 0usize;
    let mut histograms = m.alloc::<Histogram<N>>(num_blocks.min(HISTOGRAMS_PER_BATCH));
    let mut max_num_pairs = HISTOGRAMS_PER_BATCH * HISTOGRAMS_PER_BATCH / 2;
    let mut pairs = m.alloc::<HistogramPair>(max_num_pairs + 1);
    let mut tmp = m.alloc::<Histogram<N>>(2);

    if m.is_oom() {
        return;
    }

    // Calculate block lengths in u32_buf[4 * HISTOGRAMS_PER_BATCH..]
    {
        let block_lengths = &mut u32_buf[4 * HISTOGRAMS_PER_BATCH..];
        let mut block_idx = 0usize;
        for i in 0..length {
            block_lengths[block_idx] += 1;
            if i + 1 == length || block_ids[i] != block_ids[i + 1] {
                block_idx += 1;
            }
        }
        debug_assert_eq!(block_idx, num_blocks);
    }

    let mut pos = 0usize;
    let mut i = 0usize;
    while i < num_blocks {
        let num_to_combine = (num_blocks - i).min(HISTOGRAMS_PER_BATCH);
        let (batch_meta, block_lengths) = u32_buf.split_at_mut(4 * HISTOGRAMS_PER_BATCH);
        let (sizes, rest) = batch_meta.split_at_mut(HISTOGRAMS_PER_BATCH);
        let (new_clusters, rest) = rest.split_at_mut(HISTOGRAMS_PER_BATCH);
        let (symbols, remap) = rest.split_at_mut(HISTOGRAMS_PER_BATCH);

        for j in 0..num_to_combine {
            let block_length = block_lengths[i + j] as usize;
            histograms[j].clear();
            for _ in 0..block_length {
                histograms[j].add(data[pos].as_usize());
                pos += 1;
            }
            histograms[j].bit_cost = brotli_population_cost(&histograms[j]);
            new_clusters[j] = j as u32;
            symbols[j] = j as u32;
            sizes[j] = 1;
        }
        let num_new_clusters = brotli_histogram_combine(
            histograms.as_mut_slice(),
            &mut tmp[0],
            sizes,
            symbols,
            new_clusters,
            pairs.as_mut_slice(),
            num_to_combine,
            num_to_combine,
            HISTOGRAMS_PER_BATCH,
            max_num_pairs,
        );
        m.ensure_capacity(&mut all_histograms, all_histograms_size + num_new_clusters);
        m.ensure_capacity(&mut cluster_size, cluster_size_size + num_new_clusters);
        if m.is_oom() {
            return;
        }
        for (j, &nc_raw) in new_clusters.iter().enumerate().take(num_new_clusters) {
            let nc = nc_raw as usize;
            all_histograms[all_histograms_size] = histograms[nc];
            all_histograms_size += 1;
            cluster_size[cluster_size_size] = sizes[nc];
            cluster_size_size += 1;
            remap[nc] = j as u32;
        }
        for j in 0..num_to_combine {
            histogram_symbols[i + j] = (num_clusters as u32) + remap[symbols[j] as usize];
        }
        num_clusters += num_new_clusters;
        i += HISTOGRAMS_PER_BATCH;
    }
    m.free(&mut histograms);

    max_num_pairs = (64 * num_clusters).min((num_clusters / 2) * num_clusters);
    if pairs.len() < max_num_pairs + 1 {
        m.free(&mut pairs);
        pairs = m.alloc::<HistogramPair>(max_num_pairs + 1);
        if m.is_oom() {
            return;
        }
    }
    let mut clusters = m.alloc::<u32>(num_clusters);
    if m.is_oom() {
        return;
    }
    for (idx, c) in clusters.as_mut_slice().iter_mut().enumerate() {
        *c = idx as u32;
    }
    let num_final_clusters = brotli_histogram_combine(
        all_histograms.as_mut_slice(),
        &mut tmp[0],
        cluster_size.as_mut_slice(),
        histogram_symbols.as_mut_slice(),
        clusters.as_mut_slice(),
        pairs.as_mut_slice(),
        num_clusters,
        num_blocks,
        BROTLI_MAX_NUMBER_OF_BLOCK_TYPES as usize,
        max_num_pairs,
    );
    m.free(&mut pairs);
    m.free(&mut cluster_size);

    const K_INVALID_INDEX: u32 = u32::MAX;
    let mut new_index = m.alloc::<u32>(num_clusters);
    if m.is_oom() {
        return;
    }
    new_index.as_mut_slice().fill(K_INVALID_INDEX);
    pos = 0;
    {
        let block_lengths = &u32_buf[4 * HISTOGRAMS_PER_BATCH..];
        let mut next_index = 0u32;
        let (tmp0, tmp1_slice) = tmp.as_mut_slice().split_at_mut(1);
        let tmp0 = &mut tmp0[0];
        let tmp1 = &mut tmp1_slice[0];
        for i in 0..num_blocks {
            tmp0.clear();
            for _ in 0..block_lengths[i] {
                tmp0.add(data[pos].as_usize());
                pos += 1;
            }
            let mut best_out = if i == 0 {
                histogram_symbols[0]
            } else {
                histogram_symbols[i - 1]
            };
            let mut best_bits =
                brotli_histogram_bit_cost_distance(tmp0, &all_histograms[best_out as usize], tmp1);
            for &c in &clusters.as_slice()[..num_final_clusters] {
                let cur_bits =
                    brotli_histogram_bit_cost_distance(tmp0, &all_histograms[c as usize], tmp1);
                if cur_bits < best_bits {
                    best_bits = cur_bits;
                    best_out = c;
                }
            }
            histogram_symbols[i] = best_out;
            if new_index[best_out as usize] == K_INVALID_INDEX {
                new_index[best_out as usize] = next_index;
                next_index += 1;
            }
        }
    }
    m.free(&mut tmp);
    m.free(&mut clusters);
    m.free(&mut all_histograms);

    m.ensure_capacity(&mut split.types, num_blocks);
    m.ensure_capacity(&mut split.lengths, num_blocks);
    if m.is_oom() {
        return;
    }

    {
        let block_lengths = &u32_buf[4 * HISTOGRAMS_PER_BATCH..];
        let mut cur_length = 0u32;
        let mut block_idx = 0usize;
        let mut max_type = 0u8;
        for i in 0..num_blocks {
            cur_length += block_lengths[i];
            if i + 1 == num_blocks || histogram_symbols[i] != histogram_symbols[i + 1] {
                let id = new_index[histogram_symbols[i] as usize] as u8;
                split.types[block_idx] = id;
                split.lengths[block_idx] = cur_length;
                max_type = max_type.max(id);
                cur_length = 0;
                block_idx += 1;
            }
        }
        split.num_blocks = block_idx;
        split.num_types = (max_type as usize) + 1;
    }
    m.free(&mut new_index);
    m.free(&mut u32_buf);
    m.free(&mut histogram_symbols);
}

#[allow(clippy::too_many_arguments)]
fn split_byte_vector<T: SymbolElem, const N: usize>(
    m: &mut EncMemoryManager,
    data: &[T],
    symbols_per_histogram: usize,
    max_histograms: usize,
    sampling_stride_length: usize,
    block_switch_cost: f64,
    params: &BrotliEncoderParams,
    split: &mut BlockSplit,
) where
    Histogram<N>: Zeroable,
{
    let length = data.len();
    let mut num_histograms = (length / symbols_per_histogram + 1).min(max_histograms);

    if length == 0 {
        split.num_types = 1;
        return;
    }

    if length < K_MIN_LENGTH_FOR_BLOCK_SPLITTING {
        m.ensure_capacity(&mut split.types, split.num_blocks + 1);
        m.ensure_capacity(&mut split.lengths, split.num_blocks + 1);
        if m.is_oom() {
            return;
        }
        split.num_types = 1;
        split.types[split.num_blocks] = 0;
        split.lengths[split.num_blocks] = length as u32;
        split.num_blocks += 1;
        return;
    }

    let mut histograms = m.alloc::<Histogram<N>>(num_histograms + 1);
    if m.is_oom() {
        return;
    }
    {
        let (hist_slice, tmp_slice) = histograms.as_mut_slice().split_at_mut(num_histograms);
        initial_entropy_codes(data, sampling_stride_length, num_histograms, hist_slice);
        refine_entropy_codes(
            data,
            sampling_stride_length,
            num_histograms,
            hist_slice,
            &mut tmp_slice[0],
        );
    }

    let mut block_ids = m.alloc::<u8>(length);
    let mut num_blocks = 0usize;
    let bitmaplen = (num_histograms + 7) >> 3;
    let mut insert_cost = m.alloc::<f64>(N * num_histograms);
    let mut cost = m.alloc::<f64>(num_histograms);
    let mut switch_signal = m.alloc::<u8>(length * bitmaplen);
    let mut new_id = m.alloc::<u16>(num_histograms);
    let iters = if params.quality < HQ_ZOPFLIFICATION_QUALITY {
        3
    } else {
        10
    };
    if m.is_oom() {
        return;
    }
    for _ in 0..iters {
        num_blocks = find_blocks(
            data,
            block_switch_cost,
            num_histograms,
            histograms.as_slice(),
            insert_cost.as_mut_slice(),
            cost.as_mut_slice(),
            switch_signal.as_mut_slice(),
            block_ids.as_mut_slice(),
        );
        num_histograms = remap_block_ids(
            block_ids.as_mut_slice(),
            new_id.as_mut_slice(),
            num_histograms,
        );
        build_block_histograms(
            data,
            block_ids.as_slice(),
            num_histograms,
            histograms.as_mut_slice(),
        );
    }
    m.free(&mut insert_cost);
    m.free(&mut cost);
    m.free(&mut switch_signal);
    m.free(&mut new_id);
    m.free(&mut histograms);
    cluster_blocks::<T, N>(m, data, num_blocks, block_ids.as_slice(), split);
    if m.is_oom() {
        return;
    }
    m.free(&mut block_ids);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_split_block(
    m: &mut EncMemoryManager,
    cmds: &[Command],
    data: &[u8],
    pos: usize,
    mask: usize,
    params: &BrotliEncoderParams,
    literal_split: &mut BlockSplit,
    insert_and_copy_split: &mut BlockSplit,
    dist_split: &mut BlockSplit,
) {
    let num_commands = cmds.len();
    {
        let literals_count = count_literals(cmds);
        let mut literals = m.alloc::<u8>(literals_count);
        if m.is_oom() {
            return;
        }
        copy_literals_to_byte_array(cmds, data, pos, mask, literals.as_mut_slice());
        split_byte_vector::<u8, 256>(
            m,
            literals.as_slice(),
            K_SYMBOLS_PER_LITERAL_HISTOGRAM,
            K_MAX_LITERAL_HISTOGRAMS,
            K_LITERAL_STRIDE_LENGTH,
            K_LITERAL_BLOCK_SWITCH_COST,
            params,
            literal_split,
        );
        if m.is_oom() {
            return;
        }
        m.free(&mut literals);
    }

    {
        let mut insert_and_copy_codes = m.alloc::<u16>(num_commands);
        if m.is_oom() {
            return;
        }
        for (dst, cmd) in insert_and_copy_codes.as_mut_slice().iter_mut().zip(cmds) {
            *dst = cmd.cmd_prefix;
        }
        split_byte_vector::<u16, 704>(
            m,
            insert_and_copy_codes.as_slice(),
            K_SYMBOLS_PER_COMMAND_HISTOGRAM,
            K_MAX_COMMAND_HISTOGRAMS,
            K_COMMAND_STRIDE_LENGTH,
            K_COMMAND_BLOCK_SWITCH_COST,
            params,
            insert_and_copy_split,
        );
        if m.is_oom() {
            return;
        }
        m.free(&mut insert_and_copy_codes);
    }

    {
        let mut distance_prefixes = m.alloc::<u16>(num_commands);
        if m.is_oom() {
            return;
        }
        let mut j = 0usize;
        for cmd in cmds {
            if cmd.copy_len() != 0 && cmd.cmd_prefix >= 128 {
                distance_prefixes[j] = cmd.dist_prefix & 0x3FF;
                j += 1;
            }
        }
        split_byte_vector::<u16, 544>(
            m,
            &distance_prefixes.as_slice()[..j],
            K_SYMBOLS_PER_DISTANCE_HISTOGRAM,
            K_MAX_COMMAND_HISTOGRAMS,
            K_DISTANCE_STRIDE_LENGTH,
            K_DISTANCE_BLOCK_SWITCH_COST,
            params,
            dist_split,
        );
        if m.is_oom() {
            return;
        }
        m.free(&mut distance_prefixes);
    }
}

// Keep type aliases imported to ensure const sizes match Histogram{Literal,Command,Distance}.
const _: usize = std::mem::size_of::<HistogramLiteral>()
    + std::mem::size_of::<HistogramCommand>()
    + std::mem::size_of::<HistogramDistance>();
