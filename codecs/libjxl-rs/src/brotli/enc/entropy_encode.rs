// Copyright 2010 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/entropy_encode.{h,c}.

#![forbid(unsafe_code)]

use super::super::constants::{
    BROTLI_INITIAL_REPEATED_CODE_LENGTH, BROTLI_REPEAT_PREVIOUS_CODE_LENGTH,
    BROTLI_REPEAT_ZERO_CODE_LENGTH,
};

const K_BROTLI_SHELL_GAPS: [usize; 6] = [132, 57, 23, 10, 4, 1];
const MAX_HUFFMAN_BITS: usize = 16;

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct HuffmanTree {
    pub(crate) total_count: u32,
    pub(crate) index_left: i16,
    pub(crate) index_right_or_value: i16,
}

impl HuffmanTree {
    #[inline]
    pub(crate) const fn new(count: u32, left: i16, right: i16) -> Self {
        Self {
            total_count: count,
            index_left: left,
            index_right_or_value: right,
        }
    }
}

pub(crate) fn sort_huffman_tree_items<F>(items: &mut [HuffmanTree], comparator: F)
where
    F: Fn(&HuffmanTree, &HuffmanTree) -> bool,
{
    let n = items.len();
    if n < 13 {
        // Insertion sort.
        for i in 1..n {
            let tmp = items[i];
            let mut k = i;
            let mut j = i - 1;
            while comparator(&tmp, &items[j]) {
                items[k] = items[j];
                k = j;
                if j == 0 {
                    break;
                }
                j -= 1;
            }
            items[k] = tmp;
        }
    } else {
        // Shell sort.
        let start_g = if n < 57 { 2 } else { 0 };
        for &gap in &K_BROTLI_SHELL_GAPS[start_g..] {
            for i in gap..n {
                let mut j = i;
                let tmp = items[i];
                while j >= gap && comparator(&tmp, &items[j - gap]) {
                    items[j] = items[j - gap];
                    j -= gap;
                }
                items[j] = tmp;
            }
        }
    }
}

pub(crate) fn brotli_set_depth(
    p0: i32,
    pool: &[HuffmanTree],
    depth: &mut [u8],
    max_depth: i32,
) -> bool {
    let mut stack = [-1i32; 16];
    let mut level = 0i32;
    let mut p = p0;
    debug_assert!(max_depth <= 15);
    stack[0] = -1;
    loop {
        let node = pool[p as usize];
        if node.index_left >= 0 {
            level += 1;
            if level > max_depth {
                return false;
            }
            stack[level as usize] = i32::from(node.index_right_or_value);
            p = i32::from(node.index_left);
            continue;
        } else {
            depth[node.index_right_or_value as usize] = level as u8;
        }
        while level >= 0 && stack[level as usize] == -1 {
            level -= 1;
        }
        if level < 0 {
            return true;
        }
        p = stack[level as usize];
        stack[level as usize] = -1;
    }
}

#[inline]
fn sort_huffman_tree(v0: &HuffmanTree, v1: &HuffmanTree) -> bool {
    if v0.total_count != v1.total_count {
        v0.total_count < v1.total_count
    } else {
        v0.index_right_or_value > v1.index_right_or_value
    }
}

pub(crate) fn brotli_create_huffman_tree(
    data: &[u32],
    length: usize,
    tree_limit: i32,
    tree: &mut [HuffmanTree],
    depth: &mut [u8],
) {
    let sentinel = HuffmanTree::new(u32::MAX, -1, -1);
    let mut count_limit = 1u32;
    loop {
        let mut n = 0usize;
        let mut i = length;
        while i != 0 {
            i -= 1;
            if data[i] != 0 {
                let count = data[i].max(count_limit);
                tree[n] = HuffmanTree::new(count, -1, i as i16);
                n += 1;
            }
        }

        if n == 1 {
            depth[tree[0].index_right_or_value as usize] = 1;
            break;
        }

        sort_huffman_tree_items(&mut tree[..n], sort_huffman_tree);

        tree[n] = sentinel;
        tree[n + 1] = sentinel;

        let mut leaf_i = 0usize;
        let mut parent_j = n + 1;
        for k in (1..n).rev() {
            let left = if tree[leaf_i].total_count <= tree[parent_j].total_count {
                let r = leaf_i;
                leaf_i += 1;
                r
            } else {
                let r = parent_j;
                parent_j += 1;
                r
            };
            let right = if tree[leaf_i].total_count <= tree[parent_j].total_count {
                let r = leaf_i;
                leaf_i += 1;
                r
            } else {
                let r = parent_j;
                parent_j += 1;
                r
            };
            let j_end = 2 * n - k;
            tree[j_end].total_count = tree[left].total_count.wrapping_add(tree[right].total_count);
            tree[j_end].index_left = left as i16;
            tree[j_end].index_right_or_value = right as i16;
            tree[j_end + 1] = sentinel;
        }

        if brotli_set_depth((2 * n - 1) as i32, tree, depth, tree_limit) {
            break;
        }
        count_limit = count_limit.wrapping_mul(2);
    }
}

fn reverse_slice(v: &mut [u8], mut start: usize, mut end: usize) {
    end -= 1;
    while start < end {
        v.swap(start, end);
        start += 1;
        end -= 1;
    }
}

fn brotli_write_huffman_tree_repetitions(
    previous_value: u8,
    value: u8,
    mut repetitions: usize,
    tree_size: &mut usize,
    tree: &mut [u8],
    extra_bits_data: &mut [u8],
) {
    debug_assert!(repetitions > 0);
    if previous_value != value {
        tree[*tree_size] = value;
        extra_bits_data[*tree_size] = 0;
        *tree_size += 1;
        repetitions -= 1;
    }
    if repetitions == 7 {
        tree[*tree_size] = value;
        extra_bits_data[*tree_size] = 0;
        *tree_size += 1;
        repetitions -= 1;
    }
    if repetitions < 3 {
        for _ in 0..repetitions {
            tree[*tree_size] = value;
            extra_bits_data[*tree_size] = 0;
            *tree_size += 1;
        }
    } else {
        let start = *tree_size;
        repetitions -= 3;
        loop {
            tree[*tree_size] = BROTLI_REPEAT_PREVIOUS_CODE_LENGTH as u8;
            extra_bits_data[*tree_size] = (repetitions & 0x3) as u8;
            *tree_size += 1;
            repetitions >>= 2;
            if repetitions == 0 {
                break;
            }
            repetitions -= 1;
        }
        reverse_slice(tree, start, *tree_size);
        reverse_slice(extra_bits_data, start, *tree_size);
    }
}

fn brotli_write_huffman_tree_repetitions_zeros(
    mut repetitions: usize,
    tree_size: &mut usize,
    tree: &mut [u8],
    extra_bits_data: &mut [u8],
) {
    if repetitions == 11 {
        tree[*tree_size] = 0;
        extra_bits_data[*tree_size] = 0;
        *tree_size += 1;
        repetitions -= 1;
    }
    if repetitions < 3 {
        for _ in 0..repetitions {
            tree[*tree_size] = 0;
            extra_bits_data[*tree_size] = 0;
            *tree_size += 1;
        }
    } else {
        let start = *tree_size;
        repetitions -= 3;
        loop {
            tree[*tree_size] = BROTLI_REPEAT_ZERO_CODE_LENGTH as u8;
            extra_bits_data[*tree_size] = (repetitions & 0x7) as u8;
            *tree_size += 1;
            repetitions >>= 3;
            if repetitions == 0 {
                break;
            }
            repetitions -= 1;
        }
        reverse_slice(tree, start, *tree_size);
        reverse_slice(extra_bits_data, start, *tree_size);
    }
}

pub(crate) fn brotli_optimize_huffman_counts_for_rle(
    mut length: usize,
    counts: &mut [u32],
    good_for_rle: &mut [u8],
) {
    let mut nonzero_count = 0usize;
    let streak_limit = 1240usize;
    for &c in &counts[..length] {
        if c != 0 {
            nonzero_count += 1;
        }
    }
    if nonzero_count < 16 {
        return;
    }
    while length != 0 && counts[length - 1] == 0 {
        length -= 1;
    }
    if length == 0 {
        return;
    }
    {
        let mut nonzeros = 0usize;
        let mut smallest_nonzero = 1u32 << 30;
        for &c in &counts[..length] {
            if c != 0 {
                nonzeros += 1;
                if smallest_nonzero > c {
                    smallest_nonzero = c;
                }
            }
        }
        if nonzeros < 5 {
            return;
        }
        if smallest_nonzero < 4 {
            let zeros = length - nonzeros;
            if zeros < 6 {
                for i in 1..length - 1 {
                    if counts[i - 1] != 0 && counts[i] == 0 && counts[i + 1] != 0 {
                        counts[i] = 1;
                    }
                }
            }
        }
        if nonzeros < 28 {
            return;
        }
    }
    good_for_rle[..length].fill(0);
    {
        let mut symbol = counts[0];
        let mut step = 0usize;
        for i in 0..=length {
            if i == length || counts[i] != symbol {
                if (symbol == 0 && step >= 5) || (symbol != 0 && step >= 7) {
                    for k in 0..step {
                        good_for_rle[i - k - 1] = 1;
                    }
                }
                step = 1;
                if i != length {
                    symbol = counts[i];
                }
            } else {
                step += 1;
            }
        }
    }
    let mut stride = 0usize;
    let mut limit = (256u32.wrapping_mul(counts[0].wrapping_add(counts[1]).wrapping_add(counts[2]))
        / 3)
    .wrapping_add(420) as usize;
    let mut sum = 0usize;
    for i in 0..=length {
        if i == length
            || good_for_rle[i] != 0
            || (i != 0 && good_for_rle[i - 1] != 0)
            || (counts[i].wrapping_mul(256) as usize)
                .wrapping_sub(limit)
                .wrapping_add(streak_limit)
                >= 2 * streak_limit
        {
            if stride >= 4 || (stride >= 3 && sum == 0) {
                let mut count = (sum + stride / 2) / stride;
                if count == 0 {
                    count = 1;
                }
                if sum == 0 {
                    count = 0;
                }
                for k in 0..stride {
                    counts[i - k - 1] = count as u32;
                }
            }
            stride = 0;
            sum = 0;
            if i + 2 < length {
                limit = (256u32.wrapping_mul(
                    counts[i]
                        .wrapping_add(counts[i + 1])
                        .wrapping_add(counts[i + 2]),
                ) / 3)
                    .wrapping_add(420) as usize;
            } else if i < length {
                limit = counts[i].wrapping_mul(256) as usize;
            } else {
                limit = 0;
            }
        }
        stride += 1;
        if i != length {
            sum += counts[i] as usize;
            if stride >= 4 {
                limit = (256 * sum + stride / 2) / stride;
            }
            if stride == 4 {
                limit += 120;
            }
        }
    }
}

fn decide_over_rle_use(depth: &[u8], length: usize) -> (bool, bool) {
    let mut total_reps_zero = 0usize;
    let mut total_reps_non_zero = 0usize;
    let mut count_reps_zero = 1usize;
    let mut count_reps_non_zero = 1usize;
    let mut i = 0usize;
    while i < length {
        let value = depth[i];
        let mut reps = 1usize;
        let mut k = i + 1;
        while k < length && depth[k] == value {
            reps += 1;
            k += 1;
        }
        if reps >= 3 && value == 0 {
            total_reps_zero += reps;
            count_reps_zero += 1;
        }
        if reps >= 4 && value != 0 {
            total_reps_non_zero += reps;
            count_reps_non_zero += 1;
        }
        i += reps;
    }
    (
        total_reps_non_zero > count_reps_non_zero * 2,
        total_reps_zero > count_reps_zero * 2,
    )
}

pub(crate) fn brotli_write_huffman_tree(
    depth: &[u8],
    length: usize,
    tree_size: &mut usize,
    tree: &mut [u8],
    extra_bits_data: &mut [u8],
) {
    let mut previous_value = BROTLI_INITIAL_REPEATED_CODE_LENGTH as u8;
    let mut use_rle_for_non_zero = false;
    let mut use_rle_for_zero = false;

    let mut new_length = length;
    for i in 0..length {
        if depth[length - i - 1] == 0 {
            new_length -= 1;
        } else {
            break;
        }
    }

    if length > 50 {
        let (rle_nz, rle_z) = decide_over_rle_use(depth, new_length);
        use_rle_for_non_zero = rle_nz;
        use_rle_for_zero = rle_z;
    }

    let mut i = 0usize;
    while i < new_length {
        let value = depth[i];
        let mut reps = 1usize;
        if (value != 0 && use_rle_for_non_zero) || (value == 0 && use_rle_for_zero) {
            let mut k = i + 1;
            while k < new_length && depth[k] == value {
                reps += 1;
                k += 1;
            }
        }
        if value == 0 {
            brotli_write_huffman_tree_repetitions_zeros(reps, tree_size, tree, extra_bits_data);
        } else {
            brotli_write_huffman_tree_repetitions(
                previous_value,
                value,
                reps,
                tree_size,
                tree,
                extra_bits_data,
            );
            previous_value = value;
        }
        i += reps;
    }
}

#[inline]
fn brotli_reverse_bits(num_bits: usize, mut bits: u16) -> u16 {
    const K_LUT: [usize; 16] = [
        0x00, 0x08, 0x04, 0x0C, 0x02, 0x0A, 0x06, 0x0E, 0x01, 0x09, 0x05, 0x0D, 0x03, 0x0B, 0x07,
        0x0F,
    ];
    let mut retval = K_LUT[(bits & 0x0F) as usize];
    let mut i = 4usize;
    while i < num_bits {
        retval <<= 4;
        bits >>= 4;
        retval |= K_LUT[(bits & 0x0F) as usize];
        i += 4;
    }
    retval >>= 0usize.wrapping_sub(num_bits) & 0x03;
    retval as u16
}

pub(crate) fn brotli_convert_bit_depths_to_symbols(depth: &[u8], len: usize, bits: &mut [u16]) {
    let mut bl_count = [0u16; MAX_HUFFMAN_BITS];
    let mut next_code = [0u16; MAX_HUFFMAN_BITS];
    for &d in &depth[..len] {
        bl_count[d as usize] += 1;
    }
    bl_count[0] = 0;
    next_code[0] = 0;
    let mut code = 0i32;
    for i in 1..MAX_HUFFMAN_BITS {
        code = (code + i32::from(bl_count[i - 1])) << 1;
        next_code[i] = code as u16;
    }
    for i in 0..len {
        let d = depth[i] as usize;
        if d != 0 {
            let c = next_code[d];
            next_code[d] = next_code[d].wrapping_add(1);
            bits[i] = brotli_reverse_bits(d, c);
        }
    }
}
