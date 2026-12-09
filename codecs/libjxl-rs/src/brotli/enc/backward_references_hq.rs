// Copyright 2013 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/backward_references_hq.{h,c}.

#![forbid(unsafe_code)]

use super::super::constants::{
    BROTLI_NUM_COMMAND_SYMBOLS, BROTLI_NUM_DISTANCE_SHORT_CODES, BROTLI_NUM_LITERAL_SYMBOLS,
    brotli_max_backward_limit,
};
use super::command::{
    Command, combine_length_codes, get_copy_extra, get_copy_length_code, get_insert_extra,
    get_insert_length_code,
};
use super::fast_log::fast_log2;
use super::hash::{BackwardMatch, HashToBinaryTree, Hasher, MAX_NUM_MATCHES_H10};
use super::literal_cost::brotli_estimate_bit_costs_for_literals;
use super::memory::{EncBuf, EncMemoryManager};
use super::params::{
    BROTLI_LONG_COPY_QUICK_STEP, BrotliDistanceParams, BrotliEncoderParams,
    MAX_ZOPFLI_LEN_QUALITY_11, max_zopfli_candidates, max_zopfli_len,
};
use super::prefix::prefix_encode_copy_distance;
use super::static_dict::find_match_length_with_limit;

const BROTLI_MAX_EFFECTIVE_DISTANCE_ALPHABET_SIZE: usize = 544;
const K_INFINITY: f32 = 1.7e38f32;

const K_DISTANCE_CACHE_INDEX: [usize; 16] = [0, 1, 2, 3, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1];
const K_DISTANCE_CACHE_OFFSET: [i32; 16] = [0, 0, 0, 0, -1, 1, -2, 2, -3, 3, -1, 1, -2, 2, -3, 3];

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct ZopfliNode {
    pub(crate) length: u32,
    pub(crate) distance: u32,
    pub(crate) dcode_insert_length: u32,
    /// Union of `cost: f32`, `next: u32`, and `shortcut: u32` stored as `u32` bits.
    pub(crate) u_bits: u32,
}

impl ZopfliNode {
    #[inline]
    fn cost(&self) -> f32 {
        f32::from_bits(self.u_bits)
    }

    #[inline]
    fn set_cost(&mut self, c: f32) {
        self.u_bits = c.to_bits();
    }

    #[inline]
    fn next(&self) -> u32 {
        self.u_bits
    }

    #[inline]
    fn set_next(&mut self, n: u32) {
        self.u_bits = n;
    }

    #[inline]
    fn shortcut(&self) -> u32 {
        self.u_bits
    }

    #[inline]
    fn set_shortcut(&mut self, s: u32) {
        self.u_bits = s;
    }

    #[inline]
    fn copy_length(&self) -> u32 {
        self.length & 0x01FF_FFFF
    }

    #[inline]
    fn length_code(&self) -> u32 {
        let modifier = self.length >> 25;
        self.copy_length().wrapping_add(9).wrapping_sub(modifier)
    }

    #[inline]
    fn copy_distance(&self) -> u32 {
        self.distance
    }

    #[inline]
    fn distance_code(&self) -> u32 {
        let short_code = self.dcode_insert_length >> 27;
        if short_code == 0 {
            self.copy_distance() + BROTLI_NUM_DISTANCE_SHORT_CODES - 1
        } else {
            short_code - 1
        }
    }

    #[inline]
    fn command_length(&self) -> u32 {
        self.copy_length() + (self.dcode_insert_length & 0x07FF_FFFF)
    }
}

fn init_zopfli_nodes(array: &mut [ZopfliNode]) {
    let stub = ZopfliNode {
        length: 1,
        distance: 0,
        dcode_insert_length: 0,
        u_bits: K_INFINITY.to_bits(),
    };
    array.fill(stub);
}

struct ZopfliCostModel {
    cost_cmd: [f32; BROTLI_NUM_COMMAND_SYMBOLS as usize],
    cost_dist: EncBuf<f32>,
    distance_histogram_size: usize,
    literal_costs: EncBuf<f32>,
    min_cost_cmd: f32,
    num_bytes: usize,
    literal_histograms: [usize; 3 * 256],
    histogram_literal: [u32; BROTLI_NUM_LITERAL_SYMBOLS as usize],
    histogram_cmd: [u32; BROTLI_NUM_COMMAND_SYMBOLS as usize],
    histogram_dist: [u32; BROTLI_MAX_EFFECTIVE_DISTANCE_ALPHABET_SIZE],
    cost_literal: [f32; BROTLI_NUM_LITERAL_SYMBOLS as usize],
}

impl ZopfliCostModel {
    fn init(m: &mut EncMemoryManager, dist: &BrotliDistanceParams, num_bytes: usize) -> Self {
        let literal_costs = m.alloc::<f32>(num_bytes + 2);
        let distance_histogram_size = dist.alphabet_size_limit as usize;
        let cost_dist = m.alloc::<f32>(distance_histogram_size);
        Self {
            cost_cmd: [0.0; BROTLI_NUM_COMMAND_SYMBOLS as usize],
            cost_dist,
            distance_histogram_size,
            literal_costs,
            min_cost_cmd: 0.0,
            num_bytes,
            literal_histograms: [0; 3 * 256],
            histogram_literal: [0; BROTLI_NUM_LITERAL_SYMBOLS as usize],
            histogram_cmd: [0; BROTLI_NUM_COMMAND_SYMBOLS as usize],
            histogram_dist: [0; BROTLI_MAX_EFFECTIVE_DISTANCE_ALPHABET_SIZE],
            cost_literal: [0.0; BROTLI_NUM_LITERAL_SYMBOLS as usize],
        }
    }

    fn cleanup(&mut self, m: &mut EncMemoryManager) {
        m.free(&mut self.literal_costs);
        m.free(&mut self.cost_dist);
    }

    fn set_cost(
        histogram: &[u32],
        histogram_size: usize,
        literal_histogram: bool,
        cost: &mut [f32],
    ) {
        let mut sum = 0usize;
        for &h in &histogram[..histogram_size] {
            sum += h as usize;
        }
        let log2sum = fast_log2(sum) as f32;
        let mut missing_symbol_sum = sum;
        if !literal_histogram {
            for &h in &histogram[..histogram_size] {
                if h == 0 {
                    missing_symbol_sum += 1;
                }
            }
        }
        let missing_symbol_cost = (fast_log2(missing_symbol_sum) as f32) + 2.0f32;
        for i in 0..histogram_size {
            if histogram[i] == 0 {
                cost[i] = missing_symbol_cost;
                continue;
            }
            cost[i] = log2sum - (fast_log2(histogram[i] as usize) as f32);
            if cost[i] < 1.0f32 {
                cost[i] = 1.0f32;
            }
        }
    }

    fn set_from_commands(
        &mut self,
        position: usize,
        ringbuffer: &[u8],
        ringbuffer_mask: usize,
        commands: &[Command],
        last_insert_len: usize,
    ) {
        let mut pos = position.wrapping_sub(last_insert_len);
        self.histogram_literal.fill(0);
        self.histogram_cmd.fill(0);
        self.histogram_dist.fill(0);

        for cmd in commands {
            let inslength = cmd.insert_len as usize;
            let copylength = cmd.copy_len() as usize;
            let distcode = (cmd.dist_prefix & 0x3FF) as usize;
            let cmdcode = cmd.cmd_prefix as usize;

            self.histogram_cmd[cmdcode] += 1;
            if cmdcode >= 128 {
                self.histogram_dist[distcode] += 1;
            }
            for j in 0..inslength {
                self.histogram_literal[ringbuffer[(pos + j) & ringbuffer_mask] as usize] += 1;
            }
            pos += inslength + copylength;
        }

        Self::set_cost(
            &self.histogram_literal,
            BROTLI_NUM_LITERAL_SYMBOLS as usize,
            true,
            &mut self.cost_literal,
        );
        Self::set_cost(
            &self.histogram_cmd,
            BROTLI_NUM_COMMAND_SYMBOLS as usize,
            false,
            &mut self.cost_cmd,
        );
        Self::set_cost(
            &self.histogram_dist,
            self.distance_histogram_size,
            false,
            self.cost_dist.as_mut_slice(),
        );

        let mut min_cost_cmd = K_INFINITY;
        for &c in &self.cost_cmd {
            if c < min_cost_cmd {
                min_cost_cmd = c;
            }
        }
        self.min_cost_cmd = min_cost_cmd;

        let mut literal_carry = 0.0f32;
        self.literal_costs[0] = 0.0f32;
        for i in 0..self.num_bytes {
            literal_carry +=
                self.cost_literal[ringbuffer[(position + i) & ringbuffer_mask] as usize];
            self.literal_costs[i + 1] = self.literal_costs[i] + literal_carry;
            literal_carry -= self.literal_costs[i + 1] - self.literal_costs[i];
        }
    }

    fn set_from_literal_costs(
        &mut self,
        position: usize,
        ringbuffer: &[u8],
        ringbuffer_mask: usize,
    ) {
        brotli_estimate_bit_costs_for_literals(
            position,
            self.num_bytes,
            ringbuffer_mask,
            ringbuffer,
            &mut self.literal_histograms,
            &mut self.literal_costs.as_mut_slice()[1..],
        );
        self.literal_costs[0] = 0.0f32;
        let mut literal_carry = 0.0f32;
        for i in 0..self.num_bytes {
            literal_carry += self.literal_costs[i + 1];
            self.literal_costs[i + 1] = self.literal_costs[i] + literal_carry;
            literal_carry -= self.literal_costs[i + 1] - self.literal_costs[i];
        }
        for (i, slot) in self.cost_cmd.iter_mut().enumerate() {
            *slot = fast_log2(11 + i) as f32;
        }
        for i in 0..self.distance_histogram_size {
            self.cost_dist[i] = fast_log2(20 + i) as f32;
        }
        self.min_cost_cmd = fast_log2(11) as f32;
    }

    #[inline]
    fn get_command_cost(&self, cmdcode: u16) -> f32 {
        self.cost_cmd[cmdcode as usize]
    }

    #[inline]
    fn get_distance_cost(&self, distcode: usize) -> f32 {
        self.cost_dist[distcode]
    }

    #[inline]
    fn get_literal_costs(&self, from: usize, to: usize) -> f32 {
        self.literal_costs[to] - self.literal_costs[from]
    }

    #[inline]
    fn get_min_cost_cmd(&self) -> f32 {
        self.min_cost_cmd
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn update_zopfli_node(
    nodes: &mut [ZopfliNode],
    pos: usize,
    start_pos: usize,
    len: usize,
    len_code: usize,
    dist: usize,
    short_code: usize,
    cost: f32,
) {
    let next = &mut nodes[pos + len];
    next.length = (len as u32) | ((len.wrapping_add(9).wrapping_sub(len_code) as u32) << 25);
    next.distance = dist as u32;
    next.dcode_insert_length = ((short_code as u32) << 27) | ((pos - start_pos) as u32);
    next.set_cost(cost);
}

#[derive(Clone, Copy, Default)]
struct PosData {
    pos: usize,
    distance_cache: [i32; 4],
    costdiff: f32,
    cost: f32,
}

struct StartPosQueue {
    q: [PosData; 8],
    idx: usize,
}

impl StartPosQueue {
    fn new() -> Self {
        Self {
            q: [PosData::default(); 8],
            idx: 0,
        }
    }

    #[inline]
    fn size(&self) -> usize {
        self.idx.min(8)
    }

    fn push(&mut self, posdata: &PosData) {
        let base_offset = (!self.idx) & 7;
        self.idx += 1;
        let len = self.size();
        self.q[base_offset] = *posdata;
        for step in 1..len {
            let offset = base_offset + step - 1;
            if self.q[offset & 7].costdiff > self.q[(offset + 1) & 7].costdiff {
                self.q.swap(offset & 7, (offset + 1) & 7);
            }
        }
    }

    #[inline]
    fn at(&self, k: usize) -> &PosData {
        &self.q[k.wrapping_sub(self.idx) & 7]
    }
}

fn compute_minimum_copy_length(
    start_cost: f32,
    nodes: &[ZopfliNode],
    num_bytes: usize,
    pos: usize,
) -> usize {
    let mut min_cost = start_cost;
    let mut len = 2usize;
    let mut next_len_bucket = 4usize;
    let mut next_len_offset = 10usize;
    while pos + len <= num_bytes && nodes[pos + len].cost() <= min_cost {
        len += 1;
        if len == next_len_offset {
            min_cost += 1.0f32;
            next_len_offset += next_len_bucket;
            next_len_bucket *= 2;
        }
    }
    len
}

fn compute_distance_shortcut(
    block_start: usize,
    pos: usize,
    max_backward_limit: usize,
    nodes: &[ZopfliNode],
) -> u32 {
    let c_len = nodes[pos].copy_length() as usize;
    let i_len = (nodes[pos].dcode_insert_length & 0x07FF_FFFF) as usize;
    let dist = nodes[pos].copy_distance() as usize;
    if pos == 0 {
        0
    } else if dist + c_len <= block_start + pos
        && dist <= max_backward_limit
        && nodes[pos].distance_code() > 0
    {
        pos as u32
    } else {
        nodes[pos - c_len - i_len].shortcut()
    }
}

fn compute_distance_cache(
    pos: usize,
    starting_dist_cache: &[i32],
    nodes: &[ZopfliNode],
    dist_cache: &mut [i32; 4],
) {
    let mut idx = 0usize;
    let mut p = nodes[pos].shortcut() as usize;
    while idx < 4 && p > 0 {
        let i_len = (nodes[p].dcode_insert_length & 0x07FF_FFFF) as usize;
        let c_len = nodes[p].copy_length() as usize;
        let dist = nodes[p].copy_distance();
        dist_cache[idx] = dist as i32;
        idx += 1;
        p = nodes[p - c_len - i_len].shortcut() as usize;
    }
    let mut s_idx = 0usize;
    while idx < 4 {
        dist_cache[idx] = starting_dist_cache[s_idx];
        idx += 1;
        s_idx += 1;
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_node(
    block_start: usize,
    pos: usize,
    max_backward_limit: usize,
    starting_dist_cache: &[i32],
    model: &ZopfliCostModel,
    queue: &mut StartPosQueue,
    nodes: &mut [ZopfliNode],
) {
    let node_cost = nodes[pos].cost();
    let shortcut = compute_distance_shortcut(block_start, pos, max_backward_limit, nodes);
    nodes[pos].set_shortcut(shortcut);
    if node_cost <= model.get_literal_costs(0, pos) {
        let mut posdata = PosData {
            pos,
            distance_cache: [0; 4],
            costdiff: node_cost - model.get_literal_costs(0, pos),
            cost: node_cost,
        };
        compute_distance_cache(pos, starting_dist_cache, nodes, &mut posdata.distance_cache);
        queue.push(&posdata);
    }
}

#[allow(clippy::too_many_arguments)]
fn update_nodes(
    num_bytes: usize,
    block_start: usize,
    pos: usize,
    ringbuffer: &[u8],
    ringbuffer_mask: usize,
    params: &BrotliEncoderParams,
    max_backward_limit: usize,
    starting_dist_cache: &[i32],
    matches: &[BackwardMatch],
    model: &ZopfliCostModel,
    queue: &mut StartPosQueue,
    nodes: &mut [ZopfliNode],
) -> usize {
    let stream_offset = params.stream_offset;
    let cur_ix = block_start + pos;
    let cur_ix_masked = cur_ix & ringbuffer_mask;
    let max_distance = cur_ix.min(max_backward_limit);
    let dictionary_start = (cur_ix + stream_offset).min(max_backward_limit);
    let max_len = num_bytes - pos;
    let max_zopfli_len_val = max_zopfli_len(params);
    let max_iters = max_zopfli_candidates(params);
    let mut result = 0usize;

    evaluate_node(
        block_start + stream_offset,
        pos,
        max_backward_limit,
        starting_dist_cache,
        model,
        queue,
        nodes,
    );

    let min_len = {
        let posdata = queue.at(0);
        let min_cost =
            posdata.cost + model.get_min_cost_cmd() + model.get_literal_costs(posdata.pos, pos);
        compute_minimum_copy_length(min_cost, nodes, num_bytes, pos)
    };

    let q_size = queue.size();
    let iters = max_iters.min(q_size);
    for k in 0..iters {
        let posdata = *queue.at(k);
        let start = posdata.pos;
        let inscode = get_insert_length_code(pos - start);
        let start_costdiff = posdata.costdiff;
        let base_cost =
            start_costdiff + (get_insert_extra(inscode) as f32) + model.get_literal_costs(0, pos);

        let mut best_len = min_len - 1;
        for j in 0..(BROTLI_NUM_DISTANCE_SHORT_CODES as usize) {
            if best_len >= max_len {
                break;
            }
            let idx = K_DISTANCE_CACHE_INDEX[j];
            let backward = posdata.distance_cache[idx].wrapping_add(K_DISTANCE_CACHE_OFFSET[j])
                as isize as usize;
            let mut prev_ix = cur_ix.wrapping_sub(backward);
            let continuation = ringbuffer[cur_ix_masked + best_len];
            if cur_ix_masked + best_len > ringbuffer_mask {
                break;
            }
            if backward > dictionary_start {
                continue;
            }
            if backward <= max_distance {
                if prev_ix >= cur_ix {
                    continue;
                }
                prev_ix &= ringbuffer_mask;
                if prev_ix + best_len > ringbuffer_mask
                    || continuation != ringbuffer[prev_ix + best_len]
                {
                    continue;
                }
                let len = find_match_length_with_limit(
                    &ringbuffer[prev_ix..],
                    &ringbuffer[cur_ix_masked..],
                    max_len,
                );
                let dist_cost = base_cost + model.get_distance_cost(j);
                for l in (best_len + 1)..=len {
                    let copycode = get_copy_length_code(l);
                    let cmdcode = combine_length_codes(inscode, copycode, j == 0);
                    let cost = (if cmdcode < 128 { base_cost } else { dist_cost })
                        + (get_copy_extra(copycode) as f32)
                        + model.get_command_cost(cmdcode);
                    if cost < nodes[pos + l].cost() {
                        update_zopfli_node(nodes, pos, start, l, l, backward, j + 1, cost);
                        result = result.max(l);
                    }
                    best_len = l;
                }
            }
        }

        if k >= 2 {
            continue;
        }

        let mut len = min_len;
        for m_item in matches {
            let dist = m_item.distance as usize;
            let is_dictionary_match = dist > dictionary_start;
            let dist_code = dist + (BROTLI_NUM_DISTANCE_SHORT_CODES as usize) - 1;
            let (dist_symbol, _) = prefix_encode_copy_distance(
                dist_code,
                params.dist.num_direct_distance_codes as usize,
                params.dist.distance_postfix_bits as usize,
            );
            let distnumextra = dist_symbol >> 10;
            let dist_cost = base_cost
                + (distnumextra as f32)
                + model.get_distance_cost((dist_symbol & 0x3FF) as usize);

            let max_match_len = m_item.length();
            if len < max_match_len && (is_dictionary_match || max_match_len > max_zopfli_len_val) {
                len = max_match_len;
            }
            while len <= max_match_len {
                let len_code = if is_dictionary_match {
                    m_item.length_code()
                } else {
                    len
                };
                let copycode = get_copy_length_code(len_code);
                let cmdcode = combine_length_codes(inscode, copycode, false);
                let cost =
                    dist_cost + (get_copy_extra(copycode) as f32) + model.get_command_cost(cmdcode);
                if cost < nodes[pos + len].cost() {
                    update_zopfli_node(nodes, pos, start, len, len_code, dist, 0, cost);
                    result = result.max(len);
                }
                len += 1;
            }
        }
    }
    result
}

fn compute_shortest_path_from_nodes(num_bytes: usize, nodes: &mut [ZopfliNode]) -> usize {
    let mut index = num_bytes;
    let mut num_commands = 0usize;
    while (nodes[index].dcode_insert_length & 0x07FF_FFFF) == 0 && nodes[index].length == 1 {
        index -= 1;
    }
    nodes[index].set_next(u32::MAX);
    while index != 0 {
        let len = nodes[index].command_length() as usize;
        index -= len;
        nodes[index].set_next(len as u32);
        num_commands += 1;
    }
    num_commands
}

#[allow(clippy::too_many_arguments)]
fn zopfli_create_commands(
    num_bytes: usize,
    block_start: usize,
    nodes: &[ZopfliNode],
    dist_cache: &mut [i32],
    last_insert_len: &mut usize,
    params: &BrotliEncoderParams,
    commands: &mut [Command],
    num_literals: &mut usize,
) {
    let stream_offset = params.stream_offset;
    let max_backward_limit = brotli_max_backward_limit(params.lgwin as u32);
    let mut pos = 0usize;
    let mut offset = nodes[0].next();
    let mut i = 0usize;
    while offset != u32::MAX {
        let next = &nodes[pos + (offset as usize)];
        let copy_length = next.copy_length() as usize;
        let mut insert_length = (next.dcode_insert_length & 0x07FF_FFFF) as usize;
        pos += insert_length;
        offset = next.next();
        if i == 0 {
            insert_length += *last_insert_len;
            *last_insert_len = 0;
        }
        let distance = next.copy_distance() as usize;
        let len_code = next.length_code() as usize;
        let dictionary_start = (block_start + pos + stream_offset).min(max_backward_limit);
        let is_dictionary = distance > dictionary_start;
        let dist_code = next.distance_code() as usize;
        commands[i] = Command::init(
            &params.dist,
            insert_length,
            copy_length,
            (len_code as i32) - (copy_length as i32),
            dist_code,
        );
        if !is_dictionary && dist_code > 0 {
            dist_cache[3] = dist_cache[2];
            dist_cache[2] = dist_cache[1];
            dist_cache[1] = dist_cache[0];
            dist_cache[0] = distance as i32;
        }
        *num_literals += insert_length;
        pos += copy_length;
        i += 1;
    }
    *last_insert_len += num_bytes - pos;
}

#[allow(clippy::too_many_arguments)]
fn zopfli_iterate(
    num_bytes: usize,
    position: usize,
    ringbuffer: &[u8],
    ringbuffer_mask: usize,
    params: &BrotliEncoderParams,
    dist_cache: &[i32],
    model: &ZopfliCostModel,
    num_matches: &[u32],
    matches: &[BackwardMatch],
    nodes: &mut [ZopfliNode],
) -> usize {
    let stream_offset = params.stream_offset;
    let max_backward_limit = brotli_max_backward_limit(params.lgwin as u32);
    let max_zopfli_len_val = max_zopfli_len(params);
    let mut queue = StartPosQueue::new();
    let mut cur_match_pos = 0usize;
    nodes[0].length = 0;
    nodes[0].set_cost(0.0);

    let mut i = 0usize;
    while i + 3 < num_bytes {
        let nm = num_matches[i] as usize;
        let mut skip = update_nodes(
            num_bytes,
            position,
            i,
            ringbuffer,
            ringbuffer_mask,
            params,
            max_backward_limit,
            dist_cache,
            &matches[cur_match_pos..cur_match_pos + nm],
            model,
            &mut queue,
            nodes,
        );
        if skip < BROTLI_LONG_COPY_QUICK_STEP {
            skip = 0;
        }
        cur_match_pos += nm;
        if nm == 1 && matches[cur_match_pos - 1].length() > max_zopfli_len_val {
            skip = matches[cur_match_pos - 1].length().max(skip);
        }
        if skip > 1 {
            skip -= 1;
            while skip > 0 {
                i += 1;
                if i + 3 >= num_bytes {
                    break;
                }
                evaluate_node(
                    position + stream_offset,
                    i,
                    max_backward_limit,
                    dist_cache,
                    model,
                    &mut queue,
                    nodes,
                );
                cur_match_pos += num_matches[i] as usize;
                skip -= 1;
            }
        }
        i += 1;
    }
    compute_shortest_path_from_nodes(num_bytes, nodes)
}

#[allow(clippy::too_many_arguments)]
fn zopfli_compute_shortest_path(
    m: &mut EncMemoryManager,
    num_bytes: usize,
    position: usize,
    ringbuffer: &[u8],
    ringbuffer_mask: usize,
    params: &BrotliEncoderParams,
    dist_cache: &[i32],
    hasher: &mut Hasher,
    nodes: &mut [ZopfliNode],
) -> usize {
    let stream_offset = params.stream_offset;
    let max_backward_limit = brotli_max_backward_limit(params.lgwin as u32);
    let max_zopfli_len_val = max_zopfli_len(params);
    let mut queue = StartPosQueue::new();
    let mut matches = m.alloc::<BackwardMatch>(2 * (MAX_NUM_MATCHES_H10 + 64));
    let store_lookahead = HashToBinaryTree::store_lookahead();
    let store_end = if num_bytes >= store_lookahead {
        position + num_bytes - store_lookahead + 1
    } else {
        position
    };
    if m.is_oom() {
        return 0;
    }
    let mut model = ZopfliCostModel::init(m, &params.dist, num_bytes);
    if m.is_oom() {
        return 0;
    }

    nodes[0].length = 0;
    nodes[0].set_cost(0.0);
    model.set_from_literal_costs(position, ringbuffer, ringbuffer_mask);

    let h10 = hasher.as_h10_mut();
    let mut i = 0usize;
    while i + HashToBinaryTree::hash_type_length() - 1 < num_bytes {
        let pos = position + i;
        let max_distance = pos.min(max_backward_limit);
        let dictionary_start = (pos + stream_offset).min(max_backward_limit);
        let mut num_matches = h10.find_all_matches(
            ringbuffer,
            ringbuffer_mask,
            pos,
            num_bytes - i,
            max_distance,
            dictionary_start,
            params,
            matches.as_mut_slice(),
        );
        if num_matches > 0 && matches[num_matches - 1].length() > max_zopfli_len_val {
            matches[0] = matches[num_matches - 1];
            num_matches = 1;
        }
        let mut skip = update_nodes(
            num_bytes,
            position,
            i,
            ringbuffer,
            ringbuffer_mask,
            params,
            max_backward_limit,
            dist_cache,
            &matches.as_slice()[..num_matches],
            &model,
            &mut queue,
            nodes,
        );
        if skip < BROTLI_LONG_COPY_QUICK_STEP {
            skip = 0;
        }
        if num_matches == 1 && matches[0].length() > max_zopfli_len_val {
            skip = matches[0].length().max(skip);
        }
        if skip > 1 {
            h10.store_range(
                ringbuffer,
                ringbuffer_mask,
                pos + 1,
                (pos + skip).min(store_end),
            );
            skip -= 1;
            while skip > 0 {
                i += 1;
                if i + HashToBinaryTree::hash_type_length() > num_bytes {
                    break;
                }
                evaluate_node(
                    position + stream_offset,
                    i,
                    max_backward_limit,
                    dist_cache,
                    &model,
                    &mut queue,
                    nodes,
                );
                skip -= 1;
            }
        }
        i += 1;
    }

    model.cleanup(m);
    m.free(&mut matches);
    compute_shortest_path_from_nodes(num_bytes, nodes)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_create_zopfli_backward_references(
    m: &mut EncMemoryManager,
    num_bytes: usize,
    position: usize,
    ringbuffer: &[u8],
    ringbuffer_mask: usize,
    params: &BrotliEncoderParams,
    hasher: &mut Hasher,
    dist_cache: &mut [i32],
    last_insert_len: &mut usize,
    commands: &mut [Command],
    num_commands: &mut usize,
    num_literals: &mut usize,
) {
    let mut nodes = m.alloc::<ZopfliNode>(num_bytes + 1);
    if m.is_oom() {
        return;
    }
    init_zopfli_nodes(nodes.as_mut_slice());
    *num_commands += zopfli_compute_shortest_path(
        m,
        num_bytes,
        position,
        ringbuffer,
        ringbuffer_mask,
        params,
        dist_cache,
        hasher,
        nodes.as_mut_slice(),
    );
    if m.is_oom() {
        return;
    }
    zopfli_create_commands(
        num_bytes,
        position,
        nodes.as_slice(),
        dist_cache,
        last_insert_len,
        params,
        commands,
        num_literals,
    );
    m.free(&mut nodes);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn brotli_create_hq_zopfli_backward_references(
    m: &mut EncMemoryManager,
    num_bytes: usize,
    position: usize,
    ringbuffer: &[u8],
    ringbuffer_mask: usize,
    params: &BrotliEncoderParams,
    hasher: &mut Hasher,
    dist_cache: &mut [i32],
    last_insert_len: &mut usize,
    commands: &mut [Command],
    num_commands: &mut usize,
    num_literals: &mut usize,
) {
    let stream_offset = params.stream_offset;
    let max_backward_limit = brotli_max_backward_limit(params.lgwin as u32);
    let mut num_matches = m.alloc::<u32>(num_bytes);
    let matches_size = 4 * num_bytes;
    let store_lookahead = HashToBinaryTree::store_lookahead();
    let store_end = if num_bytes >= store_lookahead {
        position + num_bytes - store_lookahead + 1
    } else {
        position
    };
    let mut cur_match_pos = 0usize;
    let mut matches = m.alloc::<BackwardMatch>(matches_size);
    if m.is_oom() {
        return;
    }

    {
        let h10 = hasher.as_h10_mut();
        let mut i = 0usize;
        while i + HashToBinaryTree::hash_type_length() - 1 < num_bytes {
            let pos = position + i;
            let max_distance = pos.min(max_backward_limit);
            let dictionary_start = (pos + stream_offset).min(max_backward_limit);
            let max_length = num_bytes - i;
            m.ensure_capacity(&mut matches, cur_match_pos + MAX_NUM_MATCHES_H10);
            if m.is_oom() {
                return;
            }
            let num_found_matches = h10.find_all_matches(
                ringbuffer,
                ringbuffer_mask,
                pos,
                max_length,
                max_distance,
                dictionary_start,
                params,
                &mut matches.as_mut_slice()[cur_match_pos..],
            );
            let cur_match_end = cur_match_pos + num_found_matches;
            num_matches[i] = num_found_matches as u32;
            if num_found_matches > 0 {
                let match_len = matches[cur_match_end - 1].length();
                if match_len > MAX_ZOPFLI_LEN_QUALITY_11 {
                    let skip = match_len - 1;
                    matches[cur_match_pos] = matches[cur_match_end - 1];
                    cur_match_pos += 1;
                    num_matches[i] = 1;
                    h10.store_range(
                        ringbuffer,
                        ringbuffer_mask,
                        pos + 1,
                        (pos + match_len).min(store_end),
                    );
                    num_matches.as_mut_slice()[i + 1..i + 1 + skip].fill(0);
                    i += skip;
                } else {
                    cur_match_pos = cur_match_end;
                }
            }
            i += 1;
        }
    }

    let orig_num_literals = *num_literals;
    let orig_last_insert_len = *last_insert_len;
    let orig_dist_cache = [dist_cache[0], dist_cache[1], dist_cache[2], dist_cache[3]];
    let orig_num_commands = *num_commands;

    let mut nodes = m.alloc::<ZopfliNode>(num_bytes + 1);
    if m.is_oom() {
        return;
    }
    let mut model = ZopfliCostModel::init(m, &params.dist, num_bytes);
    if m.is_oom() {
        return;
    }

    for iter in 0..2 {
        init_zopfli_nodes(nodes.as_mut_slice());
        if iter == 0 {
            model.set_from_literal_costs(position, ringbuffer, ringbuffer_mask);
        } else {
            let cmd_count = *num_commands - orig_num_commands;
            model.set_from_commands(
                position,
                ringbuffer,
                ringbuffer_mask,
                &commands[..cmd_count],
                orig_last_insert_len,
            );
        }
        *num_commands = orig_num_commands;
        *num_literals = orig_num_literals;
        *last_insert_len = orig_last_insert_len;
        dist_cache[..4].copy_from_slice(&orig_dist_cache);
        *num_commands += zopfli_iterate(
            num_bytes,
            position,
            ringbuffer,
            ringbuffer_mask,
            params,
            dist_cache,
            &model,
            num_matches.as_slice(),
            matches.as_slice(),
            nodes.as_mut_slice(),
        );
        zopfli_create_commands(
            num_bytes,
            position,
            nodes.as_slice(),
            dist_cache,
            last_insert_len,
            params,
            commands,
            num_literals,
        );
    }

    model.cleanup(m);
    m.free(&mut nodes);
    m.free(&mut matches);
    m.free(&mut num_matches);
}
