// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/histogram.{h,c} and histogram_inc.h.

#![forbid(unsafe_code)]

use super::super::constants::{
    BROTLI_DISTANCE_CONTEXT_BITS, BROTLI_LITERAL_CONTEXT_BITS, BROTLI_NUM_COMMAND_SYMBOLS,
    BROTLI_NUM_LITERAL_SYMBOLS,
};
use super::super::tables::CONTEXT_LOOKUP;
use super::block_splitter::BlockSplit;
use super::command::Command;

pub(crate) const BROTLI_NUM_HISTOGRAM_DISTANCE_SYMBOLS: usize = 544;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
#[allow(dead_code)]
pub(crate) enum ContextType {
    Lsb6 = 0,
    Msb6 = 1,
    Utf8 = 2,
    Signed = 3,
}

#[inline]
pub(crate) fn brotli_context(p1: u8, p2: u8, mode: ContextType) -> usize {
    let base = (mode as usize) << 9;
    (CONTEXT_LOOKUP[base + (p1 as usize)] | CONTEXT_LOOKUP[base + 256 + (p2 as usize)]) as usize
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct Histogram<const N: usize> {
    pub(crate) data: [u32; N],
    pub(crate) total_count: usize,
    pub(crate) bit_cost: f64,
}

impl<const N: usize> Default for Histogram<N> {
    fn default() -> Self {
        Self {
            data: [0; N],
            total_count: 0,
            bit_cost: f64::INFINITY,
        }
    }
}

impl<const N: usize> Histogram<N> {
    #[inline]
    pub(crate) fn clear(&mut self) {
        self.data.fill(0);
        self.total_count = 0;
        self.bit_cost = f64::INFINITY;
    }

    #[inline]
    pub(crate) fn add(&mut self, val: usize) {
        self.data[val] += 1;
        self.total_count += 1;
    }

    #[inline]
    #[allow(dead_code)]
    pub(crate) fn add_vector_u8(&mut self, p: &[u8]) {
        self.total_count += p.len();
        for &b in p {
            self.data[b as usize] += 1;
        }
    }

    #[inline]
    #[allow(dead_code)]
    pub(crate) fn add_vector_u16(&mut self, p: &[u16]) {
        self.total_count += p.len();
        for &v in p {
            self.data[v as usize] += 1;
        }
    }

    #[inline]
    pub(crate) fn add_histogram(&mut self, v: &Self) {
        self.total_count += v.total_count;
        for i in 0..N {
            self.data[i] += v.data[i];
        }
    }
}

pub(crate) fn clear_histograms<const N: usize>(array: &mut [Histogram<N>]) {
    for h in array {
        h.clear();
    }
}

pub(crate) type HistogramLiteral = Histogram<{ BROTLI_NUM_LITERAL_SYMBOLS as usize }>;
pub(crate) type HistogramCommand = Histogram<{ BROTLI_NUM_COMMAND_SYMBOLS as usize }>;
pub(crate) type HistogramDistance = Histogram<BROTLI_NUM_HISTOGRAM_DISTANCE_SYMBOLS>;

struct BlockSplitIterator<'a> {
    split: &'a BlockSplit,
    idx: usize,
    block_type: usize,
    length: usize,
}

impl<'a> BlockSplitIterator<'a> {
    fn new(split: &'a BlockSplit) -> Self {
        let length = if split.lengths.is_empty() {
            0
        } else {
            split.lengths[0] as usize
        };
        Self {
            split,
            idx: 0,
            block_type: 0,
            length,
        }
    }

    #[inline]
    fn next(&mut self) {
        if self.length == 0 {
            self.idx += 1;
            self.block_type = self.split.types[self.idx] as usize;
            self.length = self.split.lengths[self.idx] as usize;
        }
        self.length -= 1;
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_build_histograms_with_context(
    cmds: &[Command],
    literal_split: &BlockSplit,
    insert_and_copy_split: &BlockSplit,
    dist_split: &BlockSplit,
    ringbuffer: &[u8],
    start_pos: usize,
    mask: usize,
    mut prev_byte: u8,
    mut prev_byte2: u8,
    context_modes: Option<&[ContextType]>,
    literal_histograms: &mut [HistogramLiteral],
    insert_and_copy_histograms: &mut [HistogramCommand],
    copy_dist_histograms: &mut [HistogramDistance],
) {
    let mut pos = start_pos;
    let mut literal_it = BlockSplitIterator::new(literal_split);
    let mut insert_and_copy_it = BlockSplitIterator::new(insert_and_copy_split);
    let mut dist_it = BlockSplitIterator::new(dist_split);

    for cmd in cmds {
        insert_and_copy_it.next();
        insert_and_copy_histograms[insert_and_copy_it.block_type].add(cmd.cmd_prefix as usize);
        for _ in 0..cmd.insert_len {
            literal_it.next();
            let mut context = literal_it.block_type;
            if let Some(modes) = context_modes {
                let mode = modes[context];
                context = (context << BROTLI_LITERAL_CONTEXT_BITS)
                    + brotli_context(prev_byte, prev_byte2, mode);
            }
            let lit = ringbuffer[pos & mask];
            literal_histograms[context].add(lit as usize);
            prev_byte2 = prev_byte;
            prev_byte = lit;
            pos += 1;
        }
        let copy_len = cmd.copy_len() as usize;
        pos += copy_len;
        if copy_len != 0 {
            prev_byte2 = ringbuffer[pos.wrapping_sub(2) & mask];
            prev_byte = ringbuffer[pos.wrapping_sub(1) & mask];
            if cmd.cmd_prefix >= 128 {
                dist_it.next();
                let context = (dist_it.block_type << BROTLI_DISTANCE_CONTEXT_BITS)
                    + (cmd.distance_context() as usize);
                copy_dist_histograms[context].add((cmd.dist_prefix & 0x3FF) as usize);
            }
        }
    }
}
