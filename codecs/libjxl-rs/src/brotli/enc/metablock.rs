// Copyright 2015 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/metablock.{h,c} and metablock_inc.h.

#![forbid(unsafe_code)]

use super::super::constants::{
    BROTLI_DISTANCE_CONTEXT_BITS, BROTLI_LITERAL_CONTEXT_BITS, BROTLI_MAX_NPOSTFIX,
    BROTLI_MAX_NUMBER_OF_BLOCK_TYPES, BROTLI_NUM_COMMAND_SYMBOLS,
};
use super::bit_cost::{brotli_bits_entropy, brotli_population_cost};
use super::block_splitter::{BlockSplit, brotli_split_block};
use super::cluster::brotli_cluster_histograms;
use super::command::Command;
use super::entropy_encode::brotli_optimize_huffman_counts_for_rle;
use super::histogram::{
    ContextType, Histogram, HistogramCommand, HistogramDistance, HistogramLiteral,
    brotli_build_histograms_with_context, brotli_context, clear_histograms,
};
use super::memory::{EncBuf, EncMemoryManager, Zeroable};
use super::params::{BrotliDistanceParams, BrotliEncoderParams, brotli_init_distance_params};
use super::prefix::prefix_encode_copy_distance;

pub(crate) const BROTLI_MAX_STATIC_CONTEXTS: usize = 13;

pub(crate) struct MetaBlockSplit {
    pub(crate) literal_split: BlockSplit,
    pub(crate) command_split: BlockSplit,
    pub(crate) distance_split: BlockSplit,
    pub(crate) literal_context_map: EncBuf<u32>,
    pub(crate) literal_context_map_size: usize,
    pub(crate) distance_context_map: EncBuf<u32>,
    pub(crate) distance_context_map_size: usize,
    pub(crate) literal_histograms: EncBuf<HistogramLiteral>,
    pub(crate) literal_histograms_size: usize,
    pub(crate) command_histograms: EncBuf<HistogramCommand>,
    pub(crate) command_histograms_size: usize,
    pub(crate) distance_histograms: EncBuf<HistogramDistance>,
    pub(crate) distance_histograms_size: usize,
}

impl MetaBlockSplit {
    pub(crate) fn new() -> Self {
        Self {
            literal_split: BlockSplit::new(),
            command_split: BlockSplit::new(),
            distance_split: BlockSplit::new(),
            literal_context_map: EncBuf::empty(),
            literal_context_map_size: 0,
            distance_context_map: EncBuf::empty(),
            distance_context_map_size: 0,
            literal_histograms: EncBuf::empty(),
            literal_histograms_size: 0,
            command_histograms: EncBuf::empty(),
            command_histograms_size: 0,
            distance_histograms: EncBuf::empty(),
            distance_histograms_size: 0,
        }
    }

    pub(crate) fn destroy(&mut self, m: &mut EncMemoryManager) {
        self.literal_split.destroy(m);
        self.command_split.destroy(m);
        self.distance_split.destroy(m);
        m.free(&mut self.literal_context_map);
        m.free(&mut self.distance_context_map);
        m.free(&mut self.literal_histograms);
        m.free(&mut self.command_histograms);
        m.free(&mut self.distance_histograms);
    }
}

fn recompute_distance_prefixes(
    cmds: &mut [Command],
    orig_params: &BrotliDistanceParams,
    new_params: &BrotliDistanceParams,
) {
    if orig_params.distance_postfix_bits == new_params.distance_postfix_bits
        && orig_params.num_direct_distance_codes == new_params.num_direct_distance_codes
    {
        return;
    }
    for cmd in cmds {
        if cmd.copy_len() != 0 && cmd.cmd_prefix >= 128 {
            let (prefix, extra) = prefix_encode_copy_distance(
                cmd.restore_distance_code(orig_params) as usize,
                new_params.num_direct_distance_codes as usize,
                new_params.distance_postfix_bits as usize,
            );
            cmd.dist_prefix = prefix;
            cmd.dist_extra = extra;
        }
    }
}

fn compute_distance_cost(
    cmds: &[Command],
    orig_params: &BrotliDistanceParams,
    new_params: &BrotliDistanceParams,
    tmp: &mut HistogramDistance,
) -> Option<f64> {
    let equal_params = orig_params.distance_postfix_bits == new_params.distance_postfix_bits
        && orig_params.num_direct_distance_codes == new_params.num_direct_distance_codes;
    let mut extra_bits = 0.0f64;
    tmp.clear();

    for cmd in cmds {
        if cmd.copy_len() != 0 && cmd.cmd_prefix >= 128 {
            let dist_prefix = if equal_params {
                cmd.dist_prefix
            } else {
                let distance = cmd.restore_distance_code(orig_params) as usize;
                if distance > new_params.max_distance {
                    return None;
                }
                prefix_encode_copy_distance(
                    distance,
                    new_params.num_direct_distance_codes as usize,
                    new_params.distance_postfix_bits as usize,
                )
                .0
            };
            tmp.add((dist_prefix & 0x3FF) as usize);
            extra_bits += f64::from(dist_prefix >> 10);
        }
    }

    Some(brotli_population_cost(tmp) + extra_bits)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_build_meta_block(
    m: &mut EncMemoryManager,
    ringbuffer: &[u8],
    pos: usize,
    mask: usize,
    params: &mut BrotliEncoderParams,
    prev_byte: u8,
    prev_byte2: u8,
    cmds: &mut [Command],
    literal_context_mode: ContextType,
    mb: &mut MetaBlockSplit,
) {
    const K_MAX_NUMBER_OF_HISTOGRAMS: usize = 256;
    let orig_params = params.dist;
    let mut new_params = params.dist;
    let mut ndirect_msb = 0u32;
    let mut check_orig = true;
    let mut best_dist_cost = 1e99f64;
    let Some(mut tmp) = m.alloc_one::<HistogramDistance>() else {
        return;
    };

    for npostfix in 0..=BROTLI_MAX_NPOSTFIX {
        while ndirect_msb < 16 {
            let ndirect = ndirect_msb << npostfix;
            brotli_init_distance_params(&mut new_params, npostfix, ndirect, params.large_window);
            if npostfix == orig_params.distance_postfix_bits
                && ndirect == orig_params.num_direct_distance_codes
            {
                check_orig = false;
            }
            let Some(dist_cost) = compute_distance_cost(cmds, &orig_params, &new_params, &mut tmp)
            else {
                break;
            };
            if dist_cost > best_dist_cost {
                break;
            }
            best_dist_cost = dist_cost;
            params.dist = new_params;
            ndirect_msb += 1;
        }
        ndirect_msb = ndirect_msb.saturating_sub(1);
        ndirect_msb /= 2;
    }
    if check_orig
        && let Some(dist_cost) = compute_distance_cost(cmds, &orig_params, &orig_params, &mut tmp)
        && dist_cost < best_dist_cost
    {
        params.dist = orig_params;
    }
    drop(tmp);
    recompute_distance_prefixes(cmds, &orig_params, &params.dist);

    brotli_split_block(
        m,
        cmds,
        ringbuffer,
        pos,
        mask,
        params,
        &mut mb.literal_split,
        &mut mb.command_split,
        &mut mb.distance_split,
    );
    if m.is_oom() {
        return;
    }

    let mut literal_context_multiplier = 1usize;
    let mut literal_context_modes_buf = EncBuf::<u8>::empty();
    let mut literal_context_modes_vec: Vec<ContextType> = Vec::new();
    if !params.disable_literal_context_modeling {
        literal_context_multiplier = 1usize << BROTLI_LITERAL_CONTEXT_BITS;
        literal_context_modes_buf = m.alloc::<u8>(mb.literal_split.num_types);
        if m.is_oom() {
            return;
        }
        literal_context_modes_vec.resize(mb.literal_split.num_types, literal_context_mode);
    }

    let literal_histograms_size = mb.literal_split.num_types * literal_context_multiplier;
    let mut literal_histograms = m.alloc::<HistogramLiteral>(literal_histograms_size);
    if m.is_oom() {
        return;
    }
    clear_histograms(literal_histograms.as_mut_slice());

    let distance_histograms_size = mb.distance_split.num_types << BROTLI_DISTANCE_CONTEXT_BITS;
    let mut distance_histograms = m.alloc::<HistogramDistance>(distance_histograms_size);
    if m.is_oom() {
        return;
    }
    clear_histograms(distance_histograms.as_mut_slice());

    mb.command_histograms_size = mb.command_split.num_types;
    mb.command_histograms = m.alloc::<HistogramCommand>(mb.command_histograms_size);
    if m.is_oom() {
        return;
    }
    clear_histograms(mb.command_histograms.as_mut_slice());

    brotli_build_histograms_with_context(
        cmds,
        &mb.literal_split,
        &mb.command_split,
        &mb.distance_split,
        ringbuffer,
        pos,
        mask,
        prev_byte,
        prev_byte2,
        if params.disable_literal_context_modeling {
            None
        } else {
            Some(&literal_context_modes_vec)
        },
        literal_histograms.as_mut_slice(),
        mb.command_histograms.as_mut_slice(),
        distance_histograms.as_mut_slice(),
    );
    m.free(&mut literal_context_modes_buf);

    mb.literal_context_map_size = mb.literal_split.num_types << BROTLI_LITERAL_CONTEXT_BITS;
    mb.literal_context_map = m.alloc::<u32>(mb.literal_context_map_size);
    if m.is_oom() {
        return;
    }

    mb.literal_histograms_size = mb.literal_context_map_size;
    mb.literal_histograms = m.alloc::<HistogramLiteral>(mb.literal_histograms_size);
    if m.is_oom() {
        return;
    }

    brotli_cluster_histograms(
        m,
        literal_histograms.as_slice(),
        K_MAX_NUMBER_OF_HISTOGRAMS,
        mb.literal_histograms.as_mut_slice(),
        &mut mb.literal_histograms_size,
        mb.literal_context_map.as_mut_slice(),
    );
    if m.is_oom() {
        return;
    }
    m.free(&mut literal_histograms);

    if params.disable_literal_context_modeling {
        for i in (0..mb.literal_split.num_types).rev() {
            let val = mb.literal_context_map[i];
            for j in 0..(1usize << BROTLI_LITERAL_CONTEXT_BITS) {
                mb.literal_context_map[(i << BROTLI_LITERAL_CONTEXT_BITS) + j] = val;
            }
        }
    }

    mb.distance_context_map_size = mb.distance_split.num_types << BROTLI_DISTANCE_CONTEXT_BITS;
    mb.distance_context_map = m.alloc::<u32>(mb.distance_context_map_size);
    if m.is_oom() {
        return;
    }

    mb.distance_histograms_size = mb.distance_context_map_size;
    mb.distance_histograms = m.alloc::<HistogramDistance>(mb.distance_histograms_size);
    if m.is_oom() {
        return;
    }

    brotli_cluster_histograms(
        m,
        distance_histograms.as_slice(),
        K_MAX_NUMBER_OF_HISTOGRAMS,
        mb.distance_histograms.as_mut_slice(),
        &mut mb.distance_histograms_size,
        mb.distance_context_map.as_mut_slice(),
    );
    if m.is_oom() {
        return;
    }
    m.free(&mut distance_histograms);
}

struct GreedyBlockSplitter<const N: usize> {
    alphabet_size: usize,
    min_block_size: usize,
    split_threshold: f64,
    num_blocks: usize,
    combined_histo: [Histogram<N>; 2],
    target_block_size: usize,
    block_size: usize,
    curr_histogram_ix: usize,
    last_histogram_ix: [usize; 2],
    last_entropy: [f64; 2],
    merge_last_count: usize,
}

impl<const N: usize> GreedyBlockSplitter<N>
where
    Histogram<N>: Zeroable,
{
    #[allow(clippy::too_many_arguments)]
    fn init(
        m: &mut EncMemoryManager,
        alphabet_size: usize,
        min_block_size: usize,
        split_threshold: f64,
        num_symbols: usize,
        split: &mut BlockSplit,
        histograms: &mut EncBuf<Histogram<N>>,
        histograms_size: &mut usize,
    ) -> Self {
        let max_num_blocks = num_symbols / min_block_size + 1;
        let max_num_types = max_num_blocks.min((BROTLI_MAX_NUMBER_OF_BLOCK_TYPES as usize) + 1);
        m.ensure_capacity(&mut split.types, max_num_blocks);
        m.ensure_capacity(&mut split.lengths, max_num_blocks);
        if !m.is_oom() {
            split.num_blocks = max_num_blocks;
            *histograms_size = max_num_types;
            *histograms = m.alloc::<Histogram<N>>(*histograms_size);
            if !m.is_oom() && !histograms.is_empty() {
                histograms[0].clear();
            }
        }
        Self {
            alphabet_size,
            min_block_size,
            split_threshold,
            num_blocks: 0,
            combined_histo: [Histogram::default(); 2],
            target_block_size: min_block_size,
            block_size: 0,
            curr_histogram_ix: 0,
            last_histogram_ix: [0, 0],
            last_entropy: [0.0, 0.0],
            merge_last_count: 0,
        }
    }

    fn finish_block(
        &mut self,
        is_final: bool,
        split: &mut BlockSplit,
        histograms: &mut [Histogram<N>],
        histograms_size: &mut usize,
    ) {
        self.block_size = self.block_size.max(self.min_block_size);
        if self.num_blocks == 0 {
            split.lengths[0] = self.block_size as u32;
            split.types[0] = 0;
            self.last_entropy[0] = brotli_bits_entropy(&histograms[0].data, self.alphabet_size);
            self.last_entropy[1] = self.last_entropy[0];
            self.num_blocks += 1;
            split.num_types += 1;
            self.curr_histogram_ix += 1;
            if self.curr_histogram_ix < *histograms_size {
                histograms[self.curr_histogram_ix].clear();
            }
            self.block_size = 0;
        } else if self.block_size > 0 {
            let entropy =
                brotli_bits_entropy(&histograms[self.curr_histogram_ix].data, self.alphabet_size);
            let mut combined_entropy = [0.0f64; 2];
            let mut diff = [0.0f64; 2];
            for j in 0..2 {
                let last_ix = self.last_histogram_ix[j];
                self.combined_histo[j] = histograms[self.curr_histogram_ix];
                self.combined_histo[j].add_histogram(&histograms[last_ix]);
                combined_entropy[j] =
                    brotli_bits_entropy(&self.combined_histo[j].data, self.alphabet_size);
                diff[j] = combined_entropy[j] - entropy - self.last_entropy[j];
            }

            if split.num_types < (BROTLI_MAX_NUMBER_OF_BLOCK_TYPES as usize)
                && diff[0] > self.split_threshold
                && diff[1] > self.split_threshold
            {
                split.lengths[self.num_blocks] = self.block_size as u32;
                split.types[self.num_blocks] = split.num_types as u8;
                self.last_histogram_ix[1] = self.last_histogram_ix[0];
                self.last_histogram_ix[0] = (split.num_types as u8) as usize;
                self.last_entropy[1] = self.last_entropy[0];
                self.last_entropy[0] = entropy;
                self.num_blocks += 1;
                split.num_types += 1;
                self.curr_histogram_ix += 1;
                if self.curr_histogram_ix < *histograms_size {
                    histograms[self.curr_histogram_ix].clear();
                }
                self.block_size = 0;
                self.merge_last_count = 0;
                self.target_block_size = self.min_block_size;
            } else if diff[1] < diff[0] - 20.0 {
                split.lengths[self.num_blocks] = self.block_size as u32;
                split.types[self.num_blocks] = split.types[self.num_blocks - 2];
                self.last_histogram_ix.swap(0, 1);
                histograms[self.last_histogram_ix[0]] = self.combined_histo[1];
                self.last_entropy[1] = self.last_entropy[0];
                self.last_entropy[0] = combined_entropy[1];
                self.num_blocks += 1;
                self.block_size = 0;
                histograms[self.curr_histogram_ix].clear();
                self.merge_last_count = 0;
                self.target_block_size = self.min_block_size;
            } else {
                split.lengths[self.num_blocks - 1] += self.block_size as u32;
                histograms[self.last_histogram_ix[0]] = self.combined_histo[0];
                self.last_entropy[0] = combined_entropy[0];
                if split.num_types == 1 {
                    self.last_entropy[1] = self.last_entropy[0];
                }
                self.block_size = 0;
                histograms[self.curr_histogram_ix].clear();
                self.merge_last_count += 1;
                if self.merge_last_count > 1 {
                    self.target_block_size += self.min_block_size;
                }
            }
        }
        if is_final {
            *histograms_size = split.num_types;
            split.num_blocks = self.num_blocks;
        }
    }

    #[inline]
    fn add_symbol(
        &mut self,
        symbol: usize,
        split: &mut BlockSplit,
        histograms: &mut [Histogram<N>],
        histograms_size: &mut usize,
    ) {
        histograms[self.curr_histogram_ix].add(symbol);
        self.block_size += 1;
        if self.block_size == self.target_block_size {
            self.finish_block(false, split, histograms, histograms_size);
        }
    }
}

struct ContextBlockSplitter {
    alphabet_size: usize,
    num_contexts: usize,
    max_block_types: usize,
    min_block_size: usize,
    split_threshold: f64,
    num_blocks: usize,
    target_block_size: usize,
    block_size: usize,
    curr_histogram_ix: usize,
    last_histogram_ix: [usize; 2],
    last_entropy: [f64; 2 * BROTLI_MAX_STATIC_CONTEXTS],
    merge_last_count: usize,
}

impl ContextBlockSplitter {
    #[allow(clippy::too_many_arguments)]
    fn init(
        m: &mut EncMemoryManager,
        alphabet_size: usize,
        num_contexts: usize,
        min_block_size: usize,
        split_threshold: f64,
        num_symbols: usize,
        split: &mut BlockSplit,
        histograms: &mut EncBuf<HistogramLiteral>,
        histograms_size: &mut usize,
    ) -> Self {
        let max_num_blocks = num_symbols / min_block_size + 1;
        let max_block_types = (BROTLI_MAX_NUMBER_OF_BLOCK_TYPES as usize) / num_contexts;
        debug_assert!(num_contexts <= BROTLI_MAX_STATIC_CONTEXTS);
        let max_num_types = max_num_blocks.min(max_block_types + 1);
        m.ensure_capacity(&mut split.types, max_num_blocks);
        m.ensure_capacity(&mut split.lengths, max_num_blocks);
        if !m.is_oom() {
            split.num_blocks = max_num_blocks;
            *histograms_size = max_num_types * num_contexts;
            *histograms = m.alloc::<HistogramLiteral>(*histograms_size);
            if !m.is_oom() && histograms.len() >= num_contexts {
                clear_histograms(&mut histograms.as_mut_slice()[..num_contexts]);
            }
        }
        Self {
            alphabet_size,
            num_contexts,
            max_block_types,
            min_block_size,
            split_threshold,
            num_blocks: 0,
            target_block_size: min_block_size,
            block_size: 0,
            curr_histogram_ix: 0,
            last_histogram_ix: [0, 0],
            last_entropy: [0.0; 2 * BROTLI_MAX_STATIC_CONTEXTS],
            merge_last_count: 0,
        }
    }

    fn finish_block(
        &mut self,
        m: &mut EncMemoryManager,
        is_final: bool,
        split: &mut BlockSplit,
        histograms: &mut [HistogramLiteral],
        histograms_size: &mut usize,
    ) {
        let num_contexts = self.num_contexts;
        if self.block_size < self.min_block_size {
            self.block_size = self.min_block_size;
        }
        if self.num_blocks == 0 {
            split.lengths[0] = self.block_size as u32;
            split.types[0] = 0;
            for i in 0..num_contexts {
                self.last_entropy[i] = brotli_bits_entropy(&histograms[i].data, self.alphabet_size);
                self.last_entropy[num_contexts + i] = self.last_entropy[i];
            }
            self.num_blocks += 1;
            split.num_types += 1;
            self.curr_histogram_ix += num_contexts;
            if self.curr_histogram_ix < *histograms_size {
                clear_histograms(
                    &mut histograms[self.curr_histogram_ix..self.curr_histogram_ix + num_contexts],
                );
            }
            self.block_size = 0;
        } else if self.block_size > 0 {
            let mut entropy = [0.0f64; BROTLI_MAX_STATIC_CONTEXTS];
            let mut combined_histo = m.alloc::<HistogramLiteral>(2 * num_contexts);
            let mut combined_entropy = [0.0f64; 2 * BROTLI_MAX_STATIC_CONTEXTS];
            let mut diff = [0.0f64; 2];
            if m.is_oom() {
                return;
            }
            for (i, ent) in entropy.iter_mut().enumerate().take(num_contexts) {
                let curr_histo_ix = self.curr_histogram_ix + i;
                *ent = brotli_bits_entropy(&histograms[curr_histo_ix].data, self.alphabet_size);
                for j in 0..2 {
                    let jx = j * num_contexts + i;
                    let last_ix = self.last_histogram_ix[j] + i;
                    combined_histo[jx] = histograms[curr_histo_ix];
                    combined_histo[jx].add_histogram(&histograms[last_ix]);
                    combined_entropy[jx] =
                        brotli_bits_entropy(&combined_histo[jx].data, self.alphabet_size);
                    diff[j] += combined_entropy[jx] - *ent - self.last_entropy[jx];
                }
            }

            if split.num_types < self.max_block_types
                && diff[0] > self.split_threshold
                && diff[1] > self.split_threshold
            {
                split.lengths[self.num_blocks] = self.block_size as u32;
                split.types[self.num_blocks] = split.num_types as u8;
                self.last_histogram_ix[1] = self.last_histogram_ix[0];
                self.last_histogram_ix[0] = split.num_types * num_contexts;
                for i in 0..num_contexts {
                    self.last_entropy[num_contexts + i] = self.last_entropy[i];
                    self.last_entropy[i] = entropy[i];
                }
                self.num_blocks += 1;
                split.num_types += 1;
                self.curr_histogram_ix += num_contexts;
                if self.curr_histogram_ix < *histograms_size {
                    clear_histograms(
                        &mut histograms
                            [self.curr_histogram_ix..self.curr_histogram_ix + num_contexts],
                    );
                }
                self.block_size = 0;
                self.merge_last_count = 0;
                self.target_block_size = self.min_block_size;
            } else if diff[1] < diff[0] - 20.0 {
                split.lengths[self.num_blocks] = self.block_size as u32;
                split.types[self.num_blocks] = split.types[self.num_blocks - 2];
                self.last_histogram_ix.swap(0, 1);
                for i in 0..num_contexts {
                    histograms[self.last_histogram_ix[0] + i] = combined_histo[num_contexts + i];
                    self.last_entropy[num_contexts + i] = self.last_entropy[i];
                    self.last_entropy[i] = combined_entropy[num_contexts + i];
                    histograms[self.curr_histogram_ix + i].clear();
                }
                self.num_blocks += 1;
                self.block_size = 0;
                self.merge_last_count = 0;
                self.target_block_size = self.min_block_size;
            } else {
                split.lengths[self.num_blocks - 1] += self.block_size as u32;
                for i in 0..num_contexts {
                    histograms[self.last_histogram_ix[0] + i] = combined_histo[i];
                    self.last_entropy[i] = combined_entropy[i];
                    if split.num_types == 1 {
                        self.last_entropy[num_contexts + i] = self.last_entropy[i];
                    }
                    histograms[self.curr_histogram_ix + i].clear();
                }
                self.block_size = 0;
                self.merge_last_count += 1;
                if self.merge_last_count > 1 {
                    self.target_block_size += self.min_block_size;
                }
            }
            m.free(&mut combined_histo);
        }
        if is_final {
            *histograms_size = split.num_types * num_contexts;
            split.num_blocks = self.num_blocks;
        }
    }

    #[inline]
    fn add_symbol(
        &mut self,
        m: &mut EncMemoryManager,
        symbol: usize,
        context: usize,
        split: &mut BlockSplit,
        histograms: &mut [HistogramLiteral],
        histograms_size: &mut usize,
    ) {
        histograms[self.curr_histogram_ix + context].add(symbol);
        self.block_size += 1;
        if self.block_size == self.target_block_size {
            self.finish_block(m, false, split, histograms, histograms_size);
        }
    }
}

fn map_static_contexts(
    m: &mut EncMemoryManager,
    num_contexts: usize,
    static_context_map: &[u32; 64],
    mb: &mut MetaBlockSplit,
) {
    mb.literal_context_map_size = mb.literal_split.num_types << BROTLI_LITERAL_CONTEXT_BITS;
    mb.literal_context_map = m.alloc::<u32>(mb.literal_context_map_size);
    if m.is_oom() {
        return;
    }
    for i in 0..mb.literal_split.num_types {
        let offset = (i * num_contexts) as u32;
        for (j, &ctx_val) in static_context_map.iter().enumerate() {
            mb.literal_context_map[(i << BROTLI_LITERAL_CONTEXT_BITS) + j] = offset + ctx_val;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_build_meta_block_greedy(
    m: &mut EncMemoryManager,
    ringbuffer: &[u8],
    mut pos: usize,
    mask: usize,
    mut prev_byte: u8,
    mut prev_byte2: u8,
    literal_context_mode: ContextType,
    num_contexts: usize,
    static_context_map: Option<&[u32; 64]>,
    commands: &[Command],
    mb: &mut MetaBlockSplit,
) {
    let n_commands = commands.len();
    let mut num_literals = 0usize;
    for cmd in commands {
        num_literals += cmd.insert_len as usize;
    }

    let mut plain_lit = None;
    let mut ctx_lit = None;
    if num_contexts == 1 {
        plain_lit = Some(GreedyBlockSplitter::<256>::init(
            m,
            256,
            512,
            400.0,
            num_literals,
            &mut mb.literal_split,
            &mut mb.literal_histograms,
            &mut mb.literal_histograms_size,
        ));
    } else {
        ctx_lit = Some(ContextBlockSplitter::init(
            m,
            256,
            num_contexts,
            512,
            400.0,
            num_literals,
            &mut mb.literal_split,
            &mut mb.literal_histograms,
            &mut mb.literal_histograms_size,
        ));
    }
    if m.is_oom() {
        return;
    }
    let mut cmd_blocks = GreedyBlockSplitter::<704>::init(
        m,
        BROTLI_NUM_COMMAND_SYMBOLS as usize,
        1024,
        500.0,
        n_commands,
        &mut mb.command_split,
        &mut mb.command_histograms,
        &mut mb.command_histograms_size,
    );
    if m.is_oom() {
        return;
    }
    let mut dist_blocks = GreedyBlockSplitter::<544>::init(
        m,
        64,
        512,
        100.0,
        n_commands,
        &mut mb.distance_split,
        &mut mb.distance_histograms,
        &mut mb.distance_histograms_size,
    );
    if m.is_oom() {
        return;
    }

    for cmd in commands {
        cmd_blocks.add_symbol(
            cmd.cmd_prefix as usize,
            &mut mb.command_split,
            mb.command_histograms.as_mut_slice(),
            &mut mb.command_histograms_size,
        );
        for _ in 0..cmd.insert_len {
            let literal = ringbuffer[pos & mask];
            if let Some(ref mut splitter) = plain_lit {
                splitter.add_symbol(
                    literal as usize,
                    &mut mb.literal_split,
                    mb.literal_histograms.as_mut_slice(),
                    &mut mb.literal_histograms_size,
                );
            } else if let (Some(splitter), Some(ctx_map)) = (ctx_lit.as_mut(), static_context_map) {
                let context = brotli_context(prev_byte, prev_byte2, literal_context_mode);
                splitter.add_symbol(
                    m,
                    literal as usize,
                    ctx_map[context] as usize,
                    &mut mb.literal_split,
                    mb.literal_histograms.as_mut_slice(),
                    &mut mb.literal_histograms_size,
                );
                if m.is_oom() {
                    return;
                }
            }
            prev_byte2 = prev_byte;
            prev_byte = literal;
            pos += 1;
        }
        let copy_len = cmd.copy_len() as usize;
        pos += copy_len;
        if copy_len != 0 {
            prev_byte2 = ringbuffer[pos.wrapping_sub(2) & mask];
            prev_byte = ringbuffer[pos.wrapping_sub(1) & mask];
            if cmd.cmd_prefix >= 128 {
                dist_blocks.add_symbol(
                    (cmd.dist_prefix & 0x3FF) as usize,
                    &mut mb.distance_split,
                    mb.distance_histograms.as_mut_slice(),
                    &mut mb.distance_histograms_size,
                );
            }
        }
    }

    if let Some(ref mut splitter) = plain_lit {
        splitter.finish_block(
            true,
            &mut mb.literal_split,
            mb.literal_histograms.as_mut_slice(),
            &mut mb.literal_histograms_size,
        );
    } else if let Some(ref mut splitter) = ctx_lit {
        splitter.finish_block(
            m,
            true,
            &mut mb.literal_split,
            mb.literal_histograms.as_mut_slice(),
            &mut mb.literal_histograms_size,
        );
        if m.is_oom() {
            return;
        }
    }
    cmd_blocks.finish_block(
        true,
        &mut mb.command_split,
        mb.command_histograms.as_mut_slice(),
        &mut mb.command_histograms_size,
    );
    dist_blocks.finish_block(
        true,
        &mut mb.distance_split,
        mb.distance_histograms.as_mut_slice(),
        &mut mb.distance_histograms_size,
    );

    if num_contexts > 1
        && let Some(ctx_map) = static_context_map
    {
        map_static_contexts(m, num_contexts, ctx_map, mb);
    }
}

pub(crate) fn brotli_optimize_histograms(num_distance_codes: u32, mb: &mut MetaBlockSplit) {
    let mut good_for_rle = [0u8; BROTLI_NUM_COMMAND_SYMBOLS as usize];
    for h in &mut mb.literal_histograms.as_mut_slice()[..mb.literal_histograms_size] {
        brotli_optimize_huffman_counts_for_rle(256, &mut h.data, &mut good_for_rle);
    }
    for h in &mut mb.command_histograms.as_mut_slice()[..mb.command_histograms_size] {
        brotli_optimize_huffman_counts_for_rle(
            BROTLI_NUM_COMMAND_SYMBOLS as usize,
            &mut h.data,
            &mut good_for_rle,
        );
    }
    for h in &mut mb.distance_histograms.as_mut_slice()[..mb.distance_histograms_size] {
        brotli_optimize_huffman_counts_for_rle(
            num_distance_codes as usize,
            &mut h.data,
            &mut good_for_rle,
        );
    }
}
