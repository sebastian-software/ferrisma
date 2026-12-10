// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Fast lossless encoder (effort 1 / `kLightning`) from
//! `lib/jxl/enc_fast_lossless.cc` and `lib/jxl/enc_fast_lossless.h`.
//!
//! Translates `JxlFastLosslessPrepareFrame`, `JxlFastLosslessProcessFrame`,
//! `JxlFastLosslessPrepareHeader`, `JxlFastLosslessOutputSize`,
//! `JxlFastLosslessMaxRequiredOutput`, `JxlFastLosslessWriteOutput`, and
//! `JxlFastLosslessOutputFrame` (non-standalone libjxl mode,
//! `FJXL_STANDALONE = 0`).
//!
//! Dispatch follows port ADR 0002 (2026-12-08, issue #111), port ADR 0004,
//! engine ADR-0041, and engine ADR-0044:
//! - `hwy::encoder_target() == None` selects the scalar path
//!   (`CHUNK_SIZE = 8`, matching `FJXL_ENABLE_NEON=0`, `FJXL_ENABLE_AVX2=0`,
//!   `FJXL_ENABLE_AVX512=0`).
//! - `Some(Target::Neon)` selects `enc_fast_lossless_simd::neon::NeonBackend`
//!   (`CHUNK_SIZE = 16`, `core::arch::aarch64`).
//! - `Some(Target::Avx2)` selects `enc_fast_lossless_simd::avx2::Avx2Backend`
//!   (`CHUNK_SIZE = 16`, `core::arch::x86_64`, AVX-512 off).
//!
//! Language-required deviations:
//! - `BitWriter` uses `Vec<u8>` instead of raw `malloc`/`unique_ptr` and grows
//!   on demand if DC global streaming padding exceeds the initial 100 kbit
//!   reservation on very large multi-group images.
//! - `bit_reverse` handles `nbits == 0` explicitly to avoid shift overflow on
//!   `u16 >> 16` in checked Rust builds.
//! - Multi-group parallel encoding stores each group's disjoint output through
//!   per-slot `Mutex<Option<_>>` values on `ThreadPool::run` rather than raw
//!   pointers, preserving the exact serial/parallel determinism of the source.
//! - `std::sort` in palette ordering uses `base::libcpp_sort::sort` to match
//!   libc++'s introsort order for equal alpha*luma keys.

use super::base::data_parallel::{ThreadPool, run_on_pool};
use super::base::libcpp_sort::sort_by as libcpp_sort;
use super::base::status::{Status, StatusCode};
use super::encode::JxlChunkedFrameInputSource;
use super::encode_internal::{InputSource, JxlEncoderOutputProcessorWrapper};
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
use super::hwy::Target;
use super::hwy::encoder_target;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

const K_MAX_FRAME_HEADER_SIZE: usize = 5;

const K_GROUP_SIZE_OFFSET: [usize; 4] = [0, 1024, 17408, 4211712];
const K_TOC_BITS: [usize; 4] = [12, 16, 24, 32];

const K_NUM_RAW_SYMBOLS: usize = 19;
const K_NUM_LZ77: usize = 33;
const K_LZ77_CACHE_SIZE: usize = 32;
const K_LZ77_OFFSET: usize = 224;
const K_LZ77_MIN_LENGTH: usize = 7;

const _: () = assert!(K_LZ77_OFFSET == 224 && K_NUM_RAW_SYMBOLS == 19);

const K_MAX_NUM_SYMBOLS: usize = if K_NUM_RAW_SYMBOLS + 1 < K_NUM_LZ77 {
    K_NUM_LZ77
} else {
    K_NUM_RAW_SYMBOLS + 1
};

const K_HASH_EXP: usize = 16;
const K_HASH_SIZE: usize = 1 << K_HASH_EXP;
const K_HASH_MULTIPLIER: u32 = 2_654_435_761;
const K_MAX_COLORS: usize = 512;

const K_MAX_LOCAL_GROUPS: usize = 16;
const K_PADDING: usize = 32;

/// Bit-depth class for `i16`-backed encodings (`UpTo8Bits`, `From9To13Bits`,
/// `Exactly14Bits`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DepthKind {
    UpTo8,
    From9To13,
    Exactly14,
}

#[derive(Clone, Copy, Debug)]
enum BitDepthSpec {
    UpTo8(usize),
    From9To13(usize),
    Exactly14,
    MoreThan14(usize),
}

impl BitDepthSpec {
    fn from_bitdepth(bitdepth: usize) -> Self {
        assert!(bitdepth > 0 && bitdepth <= 16);
        if bitdepth <= 8 {
            Self::UpTo8(bitdepth)
        } else if bitdepth <= 13 {
            Self::From9To13(bitdepth)
        } else if bitdepth == 14 {
            Self::Exactly14
        } else {
            Self::MoreThan14(bitdepth)
        }
    }

    fn bitdepth(self) -> usize {
        match self {
            Self::UpTo8(b) | Self::From9To13(b) | Self::MoreThan14(b) => b,
            Self::Exactly14 => 14,
        }
    }

    fn input_bytes(self) -> usize {
        match self {
            Self::UpTo8(_) => 1,
            Self::From9To13(_) | Self::Exactly14 | Self::MoreThan14(_) => 2,
        }
    }

    fn max_encoded_bits_per_sample(self) -> usize {
        match self {
            Self::UpTo8(_) => 16,
            Self::From9To13(_) => 22,
            Self::Exactly14 => 23,
            Self::MoreThan14(_) => 25,
        }
    }

    fn num_symbols(self, doing_ycocg_or_large_palette: bool) -> usize {
        match self {
            Self::UpTo8(b) | Self::From9To13(b) => {
                if doing_ycocg_or_large_palette {
                    b + 3
                } else {
                    b + 2
                }
            }
            Self::Exactly14 => 17,
            Self::MoreThan14(_) => 19,
        }
    }

    fn min_raw_length(self) -> &'static [u8] {
        const UP_TO_8: [u8; 12] = [0; 12];
        const FROM_9_TO_13: [u8; 17] = [0; 17];
        const EXACTLY_14: [u8; 18] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 8, 8, 7];
        const MORE_THAN_14: [u8; 20] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 8, 8, 8, 8, 8, 8, 7];
        match self {
            Self::UpTo8(_) => &UP_TO_8,
            Self::From9To13(_) => &FROM_9_TO_13,
            Self::Exactly14 => &EXACTLY_14,
            Self::MoreThan14(_) => &MORE_THAN_14,
        }
    }

    fn max_raw_length(self) -> &'static [u8] {
        const UP_TO_8: [u8; 12] = [7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 10];
        const FROM_9_TO_13: [u8; 17] = [8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 10];
        const EXACTLY_14: [u8; 18] = [7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 8, 8, 10];
        const MORE_THAN_14: [u8; 20] =
            [7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 8, 10];
        match self {
            Self::UpTo8(_) => &UP_TO_8,
            Self::From9To13(_) => &FROM_9_TO_13,
            Self::Exactly14 => &EXACTLY_14,
            Self::MoreThan14(_) => &MORE_THAN_14,
        }
    }

    fn prepare_for_simd(
        self,
        nbits: &[u8; K_NUM_RAW_SYMBOLS],
        bits: &[u8; K_NUM_RAW_SYMBOLS],
        n: usize,
    ) -> ([u8; 16], [u8; 16]) {
        let mut nbits_simd = [0u8; 16];
        let mut bits_simd = [0u8; 16];
        match self {
            Self::UpTo8(_) | Self::From9To13(_) => {
                debug_assert!(n <= 16);
                nbits_simd.copy_from_slice(&nbits[..16]);
                bits_simd.copy_from_slice(&bits[..16]);
            }
            Self::Exactly14 => {
                debug_assert_eq!(n, 17);
                check_huffman_bits_simd(bits[15], nbits[15], bits[16], nbits[16]);
                nbits_simd.copy_from_slice(&nbits[..16]);
                bits_simd.copy_from_slice(&bits[..16]);
            }
            Self::MoreThan14(_) => {
                debug_assert_eq!(n, 19);
                check_huffman_bits_simd(bits[13], nbits[13], bits[14], nbits[14]);
                check_huffman_bits_simd(bits[15], nbits[15], bits[16], nbits[16]);
                check_huffman_bits_simd(bits[17], nbits[17], bits[18], nbits[18]);
                nbits_simd[..14].copy_from_slice(&nbits[..14]);
                bits_simd[..14].copy_from_slice(&bits[..14]);
                nbits_simd[14] = nbits[15];
                bits_simd[14] = bits[15];
                nbits_simd[15] = nbits[17];
                bits_simd[15] = bits[17];
            }
        }
        (nbits_simd, bits_simd)
    }
}

#[inline(always)]
fn check_huffman_bits_simd(bits1: u8, nbits1: u8, bits2: u8, nbits2: u8) {
    debug_assert_eq!(nbits1, 8);
    debug_assert_eq!(nbits2, 8);
    debug_assert_eq!(bits2, bits1 | 128);
}

#[inline(always)]
fn floor_log2(v: u32) -> u32 {
    if v != 0 { 31 - v.leading_zeros() } else { 0 }
}

#[inline(always)]
fn add_bits(
    count: u32,
    bits: u64,
    data_buf: &mut [u8],
    bits_in_buffer: &mut usize,
    bit_buffer: &mut u64,
) -> usize {
    *bit_buffer |= bits << (*bits_in_buffer as u32);
    *bits_in_buffer += count as usize;
    data_buf[..8].copy_from_slice(&bit_buffer.to_le_bytes());
    let bytes_in_buffer = *bits_in_buffer / 8;
    *bits_in_buffer -= bytes_in_buffer * 8;
    *bit_buffer >>= bytes_in_buffer * 8;
    bytes_in_buffer
}

/// BitWriter from `enc_fast_lossless.cc`.
#[derive(Default)]
pub(crate) struct FastBitWriter {
    pub(crate) data: Vec<u8>,
    pub(crate) bytes_written: usize,
    pub(crate) bits_in_buffer: usize,
    pub(crate) buffer: u64,
}

impl FastBitWriter {
    pub(crate) fn allocate(&mut self, maximum_bit_size: usize) -> bool {
        debug_assert!(self.data.is_empty());
        let len = maximum_bit_size / 8 + 64;
        if self.data.try_reserve_exact(len).is_err() {
            return false;
        }
        self.data.resize(len, 0);
        true
    }

    fn ensure_extra_bytes(&mut self, extra_bytes: usize) {
        let required = self.bytes_written + extra_bytes + 64;
        if required > self.data.len() {
            self.data.resize(required, 0);
        }
    }

    #[inline(always)]
    pub(crate) fn write(&mut self, count: u32, bits: u64) {
        let added = add_bits(
            count,
            bits,
            &mut self.data[self.bytes_written..],
            &mut self.bits_in_buffer,
            &mut self.buffer,
        );
        self.bytes_written += added;
    }

    #[inline(always)]
    pub(crate) fn zero_pad_to_byte(&mut self) {
        if self.bits_in_buffer != 0 {
            self.write((8 - self.bits_in_buffer) as u32, 0);
        }
    }

    #[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
    #[inline(always)]
    pub(crate) fn write_multiple(&mut self, nbits: &[u64], bits: &[u64]) {
        debug_assert_eq!(nbits.len(), bits.len());
        for (&nb, &b) in nbits.iter().zip(bits) {
            self.buffer |= b << (self.bits_in_buffer as u32);
            self.data[self.bytes_written..self.bytes_written + 8]
                .copy_from_slice(&self.buffer.to_le_bytes());
            let shift = 64 - self.bits_in_buffer;
            self.bits_in_buffer += nb as usize;
            if self.bits_in_buffer >= 64 {
                let next_buffer = if shift >= 64 { 0 } else { b >> shift };
                self.buffer = next_buffer;
                self.bits_in_buffer -= 64;
                self.bytes_written += 8;
            }
        }
        self.data[self.bytes_written..self.bytes_written + 8]
            .copy_from_slice(&self.buffer.to_le_bytes());
        let bytes_in_buffer = self.bits_in_buffer / 8;
        self.bits_in_buffer -= bytes_in_buffer * 8;
        self.buffer >>= bytes_in_buffer * 8;
        self.bytes_written += bytes_in_buffer;
    }
}

fn section_size(group_data: &[FastBitWriter; 4]) -> usize {
    let mut sz = 0usize;
    for writer in group_data {
        sz += writer.bytes_written * 8 + writer.bits_in_buffer;
    }
    sz.div_ceil(8)
}

fn toc_bucket(group_size: usize) -> usize {
    let mut bucket = 0usize;
    while bucket < 3 && group_size >= K_GROUP_SIZE_OFFSET[bucket + 1] {
        bucket += 1;
    }
    bucket
}

fn toc_size(group_sizes: &[usize]) -> usize {
    let mut toc_bits = 0usize;
    for &group_size in group_sizes {
        toc_bits += K_TOC_BITS[toc_bucket(group_size)];
    }
    toc_bits.div_ceil(8)
}

fn frame_header_size(have_alpha: bool, is_last: bool) -> usize {
    let nbits: usize = 28 + if have_alpha { 4 } else { 0 } + if is_last { 0 } else { 2 };
    nbits.div_ceil(8)
}

fn compute_ac_group_data_offset(
    dc_global_size: usize,
    num_dc_groups: usize,
    num_ac_groups: usize,
) -> (usize, usize) {
    let ac_toc_max_bits = num_ac_groups * 24;
    let ac_toc_min_bits = num_ac_groups * 12;
    let max_padding = 1 + (ac_toc_max_bits - ac_toc_min_bits).div_ceil(8);
    let mut min_dc_global_size = dc_global_size;
    let mut dc_global_bucket = toc_bucket(min_dc_global_size);
    while toc_bucket(min_dc_global_size + max_padding) > dc_global_bucket {
        dc_global_bucket = toc_bucket(min_dc_global_size + max_padding);
        min_dc_global_size = K_GROUP_SIZE_OFFSET[dc_global_bucket];
    }
    debug_assert_eq!(toc_bucket(min_dc_global_size), dc_global_bucket);
    debug_assert_eq!(
        toc_bucket(min_dc_global_size + max_padding),
        dc_global_bucket
    );
    let max_toc_bits = K_TOC_BITS[dc_global_bucket] + 12 * (1 + num_dc_groups) + ac_toc_max_bits;
    let max_toc_size = max_toc_bits.div_ceil(8);
    let ac_group_offset = K_MAX_FRAME_HEADER_SIZE + max_toc_size + min_dc_global_size;
    (min_dc_global_size, ac_group_offset)
}

fn compute_dc_global_padding(
    group_sizes: &[usize],
    ac_group_data_offset: usize,
    min_dc_global_size: usize,
    have_alpha: bool,
    is_last: bool,
) -> usize {
    let mut new_group_sizes = group_sizes.to_vec();
    new_group_sizes[0] = min_dc_global_size;
    let t_size = toc_size(&new_group_sizes);
    let actual_offset = frame_header_size(have_alpha, is_last) + t_size + group_sizes[0];
    ac_group_data_offset - actual_offset
}

#[inline(always)]
fn encode_hybrid_uint_lz77(value: u32) -> (u32, u32, u32) {
    let n = floor_log2(value);
    if value < 16 {
        (value, 0, 0)
    } else {
        (16 + n - 4, n, value - (1u32 << n))
    }
}

#[inline(always)]
fn encode_hybrid_uint_000(value: u32) -> (u32, u32, u32) {
    let n = floor_log2(value);
    if value != 0 {
        (n + 1, n, value - (1u32 << n))
    } else {
        (0, 0, 0)
    }
}

#[inline(always)]
const fn pack_signed_fjxl(value: i32) -> u32 {
    ((value as u32) << 1) ^ ((((!value) as u32) >> 31).wrapping_sub(1))
}

#[derive(Clone)]
pub(crate) struct PrefixCode {
    pub(crate) raw_nbits: [u8; K_NUM_RAW_SYMBOLS],
    pub(crate) raw_bits: [u8; K_NUM_RAW_SYMBOLS],
    pub(crate) lz77_nbits: [u8; K_NUM_LZ77],
    pub(crate) lz77_bits: [u16; K_NUM_LZ77],
    pub(crate) lz77_cache_bits: [u64; K_LZ77_CACHE_SIZE],
    pub(crate) lz77_cache_nbits: [u8; K_LZ77_CACHE_SIZE],
    pub(crate) numraw: usize,
}

impl Default for PrefixCode {
    fn default() -> Self {
        Self {
            raw_nbits: [0; K_NUM_RAW_SYMBOLS],
            raw_bits: [0; K_NUM_RAW_SYMBOLS],
            lz77_nbits: [0; K_NUM_LZ77],
            lz77_bits: [0; K_NUM_LZ77],
            lz77_cache_bits: [0; K_LZ77_CACHE_SIZE],
            lz77_cache_nbits: [0; K_LZ77_CACHE_SIZE],
            numraw: 0,
        }
    }
}

impl PrefixCode {
    fn bit_reverse(nbits: usize, bits: u16) -> u16 {
        if nbits == 0 {
            0
        } else {
            bits.reverse_bits() >> (16 - nbits)
        }
    }

    fn compute_canonical_code(
        first_chunk_nbits: &[u8],
        first_chunk_bits: &mut [u8],
        second_chunk_nbits: &[u8],
        second_chunk_bits: &mut [u16],
    ) {
        const MAX_CODE_LENGTH: usize = 15;
        let mut code_length_counts = [0u8; MAX_CODE_LENGTH + 1];
        for &nb in first_chunk_nbits {
            code_length_counts[nb as usize] += 1;
            debug_assert!(nb <= MAX_CODE_LENGTH as u8);
            debug_assert!(nb <= 8);
            debug_assert!(nb > 0);
        }
        for &nb in second_chunk_nbits {
            code_length_counts[nb as usize] += 1;
            debug_assert!(nb <= MAX_CODE_LENGTH as u8);
        }

        let mut next_code = [0u16; MAX_CODE_LENGTH + 1];
        let mut code = 0u16;
        for i in 1..=MAX_CODE_LENGTH {
            code = code
                .wrapping_add(u16::from(code_length_counts[i - 1]))
                .wrapping_shl(1);
            next_code[i] = code;
        }

        for (dst, &nb) in first_chunk_bits.iter_mut().zip(first_chunk_nbits) {
            let c = next_code[nb as usize];
            next_code[nb as usize] = c.wrapping_add(1);
            *dst = Self::bit_reverse(nb as usize, c) as u8;
        }
        for (dst, &nb) in second_chunk_bits.iter_mut().zip(second_chunk_nbits) {
            let c = next_code[nb as usize];
            next_code[nb as usize] = c.wrapping_add(1);
            *dst = Self::bit_reverse(nb as usize, c);
        }
    }

    fn compute_code_lengths_non_zero_u32(
        freqs: &[u64],
        precision: usize,
        infty: u32,
        min_limit: &[u8],
        max_limit: &[u8],
        nbits: &mut [u8],
    ) {
        let n = freqs.len();
        debug_assert!(precision < 15);
        debug_assert!(n <= K_MAX_NUM_SYMBOLS);
        let stride = (1usize << precision) + 1;
        let mut dynp = vec![infty; stride * (n + 1)];
        dynp[0] = 0;
        for sym in 0..n {
            let f = freqs[sym] as u32;
            for bits in u32::from(min_limit[sym])..=u32::from(max_limit[sym]) {
                let off_delta = 1usize << (precision - bits as usize);
                let src_base = sym * stride;
                let dst_base = (sym + 1) * stride;
                let cost = f.wrapping_mul(bits);
                for off in 0..=(1usize << precision) - off_delta {
                    let cand = dynp[src_base + off].wrapping_add(cost);
                    let dst = &mut dynp[dst_base + off + off_delta];
                    if cand < *dst {
                        *dst = cand;
                    }
                }
            }
        }
        let mut sym = n;
        let mut off = 1usize << precision;
        debug_assert_ne!(dynp[sym * stride + off], infty);
        while sym > 0 {
            sym -= 1;
            debug_assert!(off > 0);
            let f = freqs[sym] as u32;
            for bits in usize::from(min_limit[sym])..=usize::from(max_limit[sym]) {
                let off_delta = 1usize << (precision - bits);
                if off_delta <= off
                    && dynp[(sym + 1) * stride + off]
                        == dynp[sym * stride + off - off_delta]
                            .wrapping_add(f.wrapping_mul(bits as u32))
                {
                    off -= off_delta;
                    nbits[sym] = bits as u8;
                    break;
                }
            }
        }
    }

    fn compute_code_lengths_non_zero_u64(
        freqs: &[u64],
        precision: usize,
        infty: u64,
        min_limit: &[u8],
        max_limit: &[u8],
        nbits: &mut [u8],
    ) {
        let n = freqs.len();
        debug_assert!(precision < 15);
        debug_assert!(n <= K_MAX_NUM_SYMBOLS);
        let stride = (1usize << precision) + 1;
        let mut dynp = vec![infty; stride * (n + 1)];
        dynp[0] = 0;
        for sym in 0..n {
            let f = freqs[sym];
            for bits in u64::from(min_limit[sym])..=u64::from(max_limit[sym]) {
                let off_delta = 1usize << (precision - bits as usize);
                let src_base = sym * stride;
                let dst_base = (sym + 1) * stride;
                let cost = f.wrapping_mul(bits);
                for off in 0..=(1usize << precision) - off_delta {
                    let cand = dynp[src_base + off].wrapping_add(cost);
                    let dst = &mut dynp[dst_base + off + off_delta];
                    if cand < *dst {
                        *dst = cand;
                    }
                }
            }
        }
        let mut sym = n;
        let mut off = 1usize << precision;
        debug_assert_ne!(dynp[sym * stride + off], infty);
        while sym > 0 {
            sym -= 1;
            debug_assert!(off > 0);
            let f = freqs[sym];
            for bits in usize::from(min_limit[sym])..=usize::from(max_limit[sym]) {
                let off_delta = 1usize << (precision - bits);
                if off_delta <= off
                    && dynp[(sym + 1) * stride + off]
                        == dynp[sym * stride + off - off_delta]
                            .wrapping_add(f.wrapping_mul(bits as u64))
                {
                    off -= off_delta;
                    nbits[sym] = bits as u8;
                    break;
                }
            }
        }
    }

    fn compute_code_lengths_non_zero(
        freqs: &[u64],
        min_limit: &mut [u8],
        max_limit: &[u8],
        nbits: &mut [u8],
    ) {
        let n = freqs.len();
        let mut precision = 0usize;
        let mut shortest_length = 255usize;
        let mut freqsum = 0u64;
        for i in 0..n {
            debug_assert_ne!(freqs[i], 0);
            freqsum += freqs[i];
            if min_limit[i] < 1 {
                min_limit[i] = 1;
            }
            debug_assert!(min_limit[i] <= max_limit[i]);
            precision = precision.max(usize::from(max_limit[i]));
            shortest_length = shortest_length.min(usize::from(min_limit[i]));
        }
        precision -= shortest_length - 1;
        let infty = freqsum * (precision as u64);
        if infty < u64::from(u32::MAX / 2) {
            Self::compute_code_lengths_non_zero_u32(
                freqs,
                precision,
                infty as u32,
                min_limit,
                max_limit,
                nbits,
            );
        } else {
            Self::compute_code_lengths_non_zero_u64(
                freqs, precision, infty, min_limit, max_limit, nbits,
            );
        }
    }

    fn compute_code_lengths(
        freqs: &[u64],
        min_limit_in: &[u8],
        max_limit_in: &[u8],
        nbits: &mut [u8],
    ) {
        let n = freqs.len();
        debug_assert!(n <= K_MAX_NUM_SYMBOLS);
        let mut compact_freqs = [0u64; K_MAX_NUM_SYMBOLS];
        let mut min_limit = [0u8; K_MAX_NUM_SYMBOLS];
        let mut max_limit = [0u8; K_MAX_NUM_SYMBOLS];
        let mut ni = 0usize;
        for i in 0..n {
            if freqs[i] != 0 {
                compact_freqs[ni] = freqs[i];
                min_limit[ni] = min_limit_in[i];
                max_limit[ni] = max_limit_in[i];
                ni += 1;
            }
        }
        let mut num_bits = [0u8; K_MAX_NUM_SYMBOLS];
        Self::compute_code_lengths_non_zero(
            &compact_freqs[..ni],
            &mut min_limit[..ni],
            &max_limit[..ni],
            &mut num_bits[..ni],
        );
        let mut idx = 0usize;
        for i in 0..n {
            nbits[i] = 0;
            if freqs[i] != 0 {
                nbits[i] = num_bits[idx];
                idx += 1;
            }
        }
    }

    fn build(
        bitdepth: BitDepthSpec,
        raw_counts: &[u64; K_NUM_RAW_SYMBOLS],
        lz77_counts: &[u64; K_NUM_LZ77],
    ) -> Self {
        let mut code = Self::default();
        let mut level1_counts = [0u64; K_NUM_RAW_SYMBOLS + 1];
        level1_counts[..K_NUM_RAW_SYMBOLS].copy_from_slice(raw_counts);
        let mut numraw = K_NUM_RAW_SYMBOLS;
        while numraw > 0 && level1_counts[numraw - 1] == 0 {
            numraw -= 1;
        }
        code.numraw = numraw;

        level1_counts[numraw] = lz77_counts.iter().copied().sum();
        let mut level1_nbits = [0u8; K_NUM_RAW_SYMBOLS + 1];
        Self::compute_code_lengths(
            &level1_counts[..numraw + 1],
            &bitdepth.min_raw_length()[..numraw + 1],
            &bitdepth.max_raw_length()[..numraw + 1],
            &mut level1_nbits[..numraw + 1],
        );

        let mut level2_nbits = [0u8; K_NUM_LZ77];
        let min_lengths = [0u8; K_NUM_LZ77];
        let l = 15 - level1_nbits[numraw];
        let max_lengths = [l; K_NUM_LZ77];
        let mut num_lz77 = K_NUM_LZ77;
        while num_lz77 > 0 && lz77_counts[num_lz77 - 1] == 0 {
            num_lz77 -= 1;
        }
        Self::compute_code_lengths(
            &lz77_counts[..num_lz77],
            &min_lengths[..num_lz77],
            &max_lengths[..num_lz77],
            &mut level2_nbits[..num_lz77],
        );
        code.raw_nbits[..numraw].copy_from_slice(&level1_nbits[..numraw]);
        for i in 0..num_lz77 {
            code.lz77_nbits[i] = if level2_nbits[i] != 0 {
                level1_nbits[numraw] + level2_nbits[i]
            } else {
                0
            };
        }

        Self::compute_canonical_code(
            &code.raw_nbits[..numraw],
            &mut code.raw_bits[..numraw],
            &code.lz77_nbits,
            &mut code.lz77_bits,
        );

        for count in 0..K_LZ77_CACHE_SIZE {
            let (token, nbits, bits) = encode_hybrid_uint_lz77(count as u32);
            let tok = token as usize;
            code.lz77_cache_nbits[count] = code.lz77_nbits[tok] + (nbits as u8) + code.raw_nbits[0];
            code.lz77_cache_bits[count] = (((u64::from(bits) << code.lz77_nbits[tok])
                | u64::from(code.lz77_bits[tok]))
                << code.raw_nbits[0])
                | u64::from(code.raw_bits[0]);
        }

        code
    }

    fn write_to(&self, writer: &mut FastBitWriter) {
        let mut code_length_counts = [0u64; 18];
        code_length_counts[17] = (3 + 2 * (K_NUM_LZ77 - 1)) as u64;
        for &raw_nbit in &self.raw_nbits {
            code_length_counts[raw_nbit as usize] += 1;
        }
        for &lz77_nbit in &self.lz77_nbits {
            code_length_counts[lz77_nbit as usize] += 1;
        }
        let mut code_length_nbits = [0u8; 18];
        let code_length_nbits_min = [0u8; 18];
        let code_length_nbits_max = [5u8; 18];
        Self::compute_code_lengths(
            &code_length_counts,
            &code_length_nbits_min,
            &code_length_nbits_max,
            &mut code_length_nbits,
        );
        writer.write(2, 0b00); // HSKIP = 0

        const CODE_LENGTH_ORDER: [usize; 18] =
            [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        const CODE_LENGTH_LENGTH_NBITS: [u32; 6] = [2, 4, 3, 2, 2, 4];
        const CODE_LENGTH_LENGTH_BITS: [u64; 6] = [0, 7, 3, 2, 1, 15];

        let mut num_code_lengths = 18usize;
        while code_length_nbits[CODE_LENGTH_ORDER[num_code_lengths - 1]] == 0 {
            num_code_lengths -= 1;
        }
        for &idx in &CODE_LENGTH_ORDER[..num_code_lengths] {
            let symbol = code_length_nbits[idx] as usize;
            writer.write(
                CODE_LENGTH_LENGTH_NBITS[symbol],
                CODE_LENGTH_LENGTH_BITS[symbol],
            );
        }

        let mut code_length_bits = [0u16; 18];
        Self::compute_canonical_code(&[], &mut [], &code_length_nbits, &mut code_length_bits);

        for &raw_nbit in &self.raw_nbits {
            let idx = raw_nbit as usize;
            writer.write(
                u32::from(code_length_nbits[idx]),
                u64::from(code_length_bits[idx]),
            );
        }
        let mut num_lz77 = K_NUM_LZ77;
        while num_lz77 > 0 && self.lz77_nbits[num_lz77 - 1] == 0 {
            num_lz77 -= 1;
        }
        // Encode 205 zeros (224 - 19).
        writer.write(
            u32::from(code_length_nbits[17]),
            u64::from(code_length_bits[17]),
        );
        writer.write(3, 0b010); // 5
        writer.write(
            u32::from(code_length_nbits[17]),
            u64::from(code_length_bits[17]),
        );
        writer.write(3, 0b000); // (5 - 2) * 8 + 3 = 27
        writer.write(
            u32::from(code_length_nbits[17]),
            u64::from(code_length_bits[17]),
        );
        writer.write(3, 0b010); // (27 - 2) * 8 + 5 = 205

        for &lz_nbit in &self.lz77_nbits[..num_lz77] {
            let idx = lz_nbit as usize;
            writer.write(
                u32::from(code_length_nbits[idx]),
                u64::from(code_length_bits[idx]),
            );
        }
    }
}

/// Callback kernel executed inside a backend's target-feature attribute context.
pub(crate) trait FastLosslessKernel<B: FastLosslessBackend> {
    type Output;
    fn run(self, backend: B) -> Self::Output;
}

/// Backend operations implemented by `ScalarBackend`, `NeonBackend`, and `Avx2Backend`.
pub(crate) trait FastLosslessBackend: Copy + Sync {
    const CHUNK_SIZE: usize;

    fn run_in_target<K: FastLosslessKernel<Self>>(self, kernel: K) -> K::Output;

    fn fill_row_i16(
        self,
        nb_chans: usize,
        input_bytes: usize,
        big_endian: bool,
        rgba_row: &[u8],
        xs: usize,
        crow: &mut [&mut [i16]],
    );

    fn fill_row_i32(
        self,
        nb_chans: usize,
        big_endian: bool,
        rgba_row: &[u8],
        xs: usize,
        crow: &mut [&mut [i32]],
    );

    fn predict_chunk_i16(
        self,
        row: &[i16],
        row_left: &[i16],
        row_top: &[i16],
        row_topleft: &[i16],
        residuals: &mut [u16],
    ) -> usize;

    fn predict_chunk_i32(
        self,
        row: &[i32],
        row_left: &[i32],
        row_top: &[i32],
        row_topleft: &[i32],
        residuals: &mut [u32],
    ) -> usize;

    #[allow(clippy::too_many_arguments)]
    fn encode_chunk_u16(
        self,
        depth_kind: DepthKind,
        residuals: &[u16],
        n: usize,
        skip: usize,
        code: &PrefixCode,
        raw_nbits_simd: &[u8; 16],
        raw_bits_simd: &[u8; 16],
        output: &mut FastBitWriter,
    );

    #[allow(clippy::too_many_arguments)]
    fn encode_chunk_u32(
        self,
        residuals: &[u32],
        n: usize,
        skip: usize,
        code: &PrefixCode,
        raw_nbits_simd: &[u8; 16],
        raw_bits_simd: &[u8; 16],
        output: &mut FastBitWriter,
    );
}

#[inline(always)]
fn load_le16(ptr: &[u8]) -> u16 {
    u16::from(ptr[0]) | (u16::from(ptr[1]) << 8)
}

#[inline(always)]
fn store_ycocg_scalar_i16(r: u16, g: u16, b: u16, y: &mut i16, co: &mut i16, cg: &mut i16) {
    let r = r as i16;
    let g = g as i16;
    let b = b as i16;
    let co_v = r.wrapping_sub(b);
    let tmp = b.wrapping_add(co_v >> 1);
    let cg_v = g.wrapping_sub(tmp);
    let y_v = tmp.wrapping_add(cg_v >> 1);
    *co = co_v;
    *cg = cg_v;
    *y = y_v;
}

#[inline(always)]
fn store_ycocg_scalar_i32(r: u16, g: u16, b: u16, y: &mut i32, co: &mut i32, cg: &mut i32) {
    let r = i32::from(r);
    let g = i32::from(g);
    let b = i32::from(b);
    let co_v = r - b;
    let tmp = b + (co_v >> 1);
    let cg_v = g - tmp;
    let y_v = tmp + (cg_v >> 1);
    *co = co_v;
    *cg = cg_v;
    *y = y_v;
}

pub(crate) trait ScalarPixel: Copy {
    fn from_u16_sample(v: u16) -> Self;
    fn store_ycocg(r: u16, g: u16, b: u16, y: &mut Self, co: &mut Self, cg: &mut Self);
}

impl ScalarPixel for i16 {
    #[inline(always)]
    fn from_u16_sample(v: u16) -> Self {
        v as i16
    }
    #[inline(always)]
    fn store_ycocg(r: u16, g: u16, b: u16, y: &mut Self, co: &mut Self, cg: &mut Self) {
        store_ycocg_scalar_i16(r, g, b, y, co, cg);
    }
}

impl ScalarPixel for i32 {
    #[inline(always)]
    fn from_u16_sample(v: u16) -> Self {
        i32::from(v)
    }
    #[inline(always)]
    fn store_ycocg(r: u16, g: u16, b: u16, y: &mut Self, co: &mut Self, cg: &mut Self) {
        store_ycocg_scalar_i32(r, g, b, y, co, cg);
    }
}

#[inline(always)]
pub(crate) fn fill_row_g8_tail<P: ScalarPixel>(
    rgba: &[u8],
    oxs: usize,
    start: usize,
    luma: &mut [P],
) {
    for x in start..oxs {
        luma[x] = P::from_u16_sample(u16::from(rgba[x]));
    }
}

#[inline(always)]
pub(crate) fn fill_row_g16_tail<P: ScalarPixel>(
    rgba: &[u8],
    oxs: usize,
    start: usize,
    big_endian: bool,
    luma: &mut [P],
) {
    for x in start..oxs {
        let mut val = load_le16(&rgba[2 * x..]);
        if big_endian {
            val = val.swap_bytes();
        }
        luma[x] = P::from_u16_sample(val);
    }
}

#[inline(always)]
pub(crate) fn fill_row_ga8_tail<P: ScalarPixel>(
    rgba: &[u8],
    oxs: usize,
    start: usize,
    luma: &mut [P],
    alpha: &mut [P],
) {
    for x in start..oxs {
        luma[x] = P::from_u16_sample(u16::from(rgba[2 * x]));
        alpha[x] = P::from_u16_sample(u16::from(rgba[2 * x + 1]));
    }
}

#[inline(always)]
pub(crate) fn fill_row_ga16_tail<P: ScalarPixel>(
    rgba: &[u8],
    oxs: usize,
    start: usize,
    big_endian: bool,
    luma: &mut [P],
    alpha: &mut [P],
) {
    for x in start..oxs {
        let mut l = load_le16(&rgba[4 * x..]);
        let mut a = load_le16(&rgba[4 * x + 2..]);
        if big_endian {
            l = l.swap_bytes();
            a = a.swap_bytes();
        }
        luma[x] = P::from_u16_sample(l);
        alpha[x] = P::from_u16_sample(a);
    }
}

#[inline(always)]
pub(crate) fn fill_row_rgb8_tail<P: ScalarPixel>(
    rgba: &[u8],
    oxs: usize,
    start: usize,
    y: &mut [P],
    co: &mut [P],
    cg: &mut [P],
) {
    for x in start..oxs {
        let r = u16::from(rgba[3 * x]);
        let g = u16::from(rgba[3 * x + 1]);
        let b = u16::from(rgba[3 * x + 2]);
        P::store_ycocg(r, g, b, &mut y[x], &mut co[x], &mut cg[x]);
    }
}

#[inline(always)]
pub(crate) fn fill_row_rgb16_tail<P: ScalarPixel>(
    rgba: &[u8],
    oxs: usize,
    start: usize,
    big_endian: bool,
    y: &mut [P],
    co: &mut [P],
    cg: &mut [P],
) {
    for x in start..oxs {
        let mut r = load_le16(&rgba[6 * x..]);
        let mut g = load_le16(&rgba[6 * x + 2..]);
        let mut b = load_le16(&rgba[6 * x + 4..]);
        if big_endian {
            r = r.swap_bytes();
            g = g.swap_bytes();
            b = b.swap_bytes();
        }
        P::store_ycocg(r, g, b, &mut y[x], &mut co[x], &mut cg[x]);
    }
}

#[inline(always)]
pub(crate) fn fill_row_rgba8_tail<P: ScalarPixel>(
    rgba: &[u8],
    oxs: usize,
    start: usize,
    y: &mut [P],
    co: &mut [P],
    cg: &mut [P],
    alpha: &mut [P],
) {
    for x in start..oxs {
        let r = u16::from(rgba[4 * x]);
        let g = u16::from(rgba[4 * x + 1]);
        let b = u16::from(rgba[4 * x + 2]);
        let a = u16::from(rgba[4 * x + 3]);
        P::store_ycocg(r, g, b, &mut y[x], &mut co[x], &mut cg[x]);
        alpha[x] = P::from_u16_sample(a);
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn fill_row_rgba16_tail<P: ScalarPixel>(
    rgba: &[u8],
    oxs: usize,
    start: usize,
    big_endian: bool,
    y: &mut [P],
    co: &mut [P],
    cg: &mut [P],
    alpha: &mut [P],
) {
    for x in start..oxs {
        let mut r = load_le16(&rgba[8 * x..]);
        let mut g = load_le16(&rgba[8 * x + 2..]);
        let mut b = load_le16(&rgba[8 * x + 4..]);
        let mut a = load_le16(&rgba[8 * x + 6..]);
        if big_endian {
            r = r.swap_bytes();
            g = g.swap_bytes();
            b = b.swap_bytes();
            a = a.swap_bytes();
        }
        P::store_ycocg(r, g, b, &mut y[x], &mut co[x], &mut cg[x]);
        alpha[x] = P::from_u16_sample(a);
    }
}

#[inline(always)]
fn generic_encode_chunk_u16(
    residuals: &[u16],
    n: usize,
    skip: usize,
    code: &PrefixCode,
    output: &mut FastBitWriter,
) {
    for &res in &residuals[skip..n] {
        let (token, nbits, bits) = encode_hybrid_uint_000(u32::from(res));
        let tok = token as usize;
        let raw_nb = u32::from(code.raw_nbits[tok]);
        let raw_b = u64::from(code.raw_bits[tok]);
        output.write(raw_nb + nbits, raw_b | (u64::from(bits) << raw_nb));
    }
}

#[inline(always)]
fn generic_encode_chunk_u32(
    residuals: &[u32],
    n: usize,
    skip: usize,
    code: &PrefixCode,
    output: &mut FastBitWriter,
) {
    for &res in &residuals[skip..n] {
        let (token, nbits, bits) = encode_hybrid_uint_000(res);
        let tok = token as usize;
        let raw_nb = u32::from(code.raw_nbits[tok]);
        let raw_b = u64::from(code.raw_bits[tok]);
        output.write(raw_nb + nbits, raw_b | (u64::from(bits) << raw_nb));
    }
}

/// Scalar backend (`default_implementation` with all `FJXL_ENABLE_*` off,
/// `kLogChunkSize = 3`, `kChunkSize = 8`).
#[derive(Clone, Copy)]
struct ScalarBackend;

impl FastLosslessBackend for ScalarBackend {
    const CHUNK_SIZE: usize = 8;

    #[inline(always)]
    fn run_in_target<K: FastLosslessKernel<Self>>(self, kernel: K) -> K::Output {
        kernel.run(self)
    }

    #[inline(always)]
    fn fill_row_i16(
        self,
        nb_chans: usize,
        input_bytes: usize,
        big_endian: bool,
        rgba_row: &[u8],
        xs: usize,
        crow: &mut [&mut [i16]],
    ) {
        match (nb_chans, input_bytes) {
            (1, 1) => fill_row_g8_tail(rgba_row, xs, 0, crow[0]),
            (1, _) => fill_row_g16_tail(rgba_row, xs, 0, big_endian, crow[0]),
            (2, 1) => {
                let (c0, rest) = crow.split_at_mut(1);
                fill_row_ga8_tail(rgba_row, xs, 0, c0[0], rest[0]);
            }
            (2, _) => {
                let (c0, rest) = crow.split_at_mut(1);
                fill_row_ga16_tail(rgba_row, xs, 0, big_endian, c0[0], rest[0]);
            }
            (3, 1) => {
                let (c0, rest) = crow.split_at_mut(1);
                let (c1, c2) = rest.split_at_mut(1);
                fill_row_rgb8_tail(rgba_row, xs, 0, c0[0], c1[0], c2[0]);
            }
            (3, _) => {
                let (c0, rest) = crow.split_at_mut(1);
                let (c1, c2) = rest.split_at_mut(1);
                fill_row_rgb16_tail(rgba_row, xs, 0, big_endian, c0[0], c1[0], c2[0]);
            }
            (_, 1) => {
                let (c0, rest) = crow.split_at_mut(1);
                let (c1, rest) = rest.split_at_mut(1);
                let (c2, c3) = rest.split_at_mut(1);
                fill_row_rgba8_tail(rgba_row, xs, 0, c0[0], c1[0], c2[0], c3[0]);
            }
            (_, _) => {
                let (c0, rest) = crow.split_at_mut(1);
                let (c1, rest) = rest.split_at_mut(1);
                let (c2, c3) = rest.split_at_mut(1);
                fill_row_rgba16_tail(rgba_row, xs, 0, big_endian, c0[0], c1[0], c2[0], c3[0]);
            }
        }
    }

    #[inline(always)]
    fn fill_row_i32(
        self,
        nb_chans: usize,
        big_endian: bool,
        rgba_row: &[u8],
        xs: usize,
        crow: &mut [&mut [i32]],
    ) {
        match nb_chans {
            1 => fill_row_g16_tail(rgba_row, xs, 0, big_endian, crow[0]),
            2 => {
                let (c0, rest) = crow.split_at_mut(1);
                fill_row_ga16_tail(rgba_row, xs, 0, big_endian, c0[0], rest[0]);
            }
            3 => {
                let (c0, rest) = crow.split_at_mut(1);
                let (c1, c2) = rest.split_at_mut(1);
                fill_row_rgb16_tail(rgba_row, xs, 0, big_endian, c0[0], c1[0], c2[0]);
            }
            _ => {
                let (c0, rest) = crow.split_at_mut(1);
                let (c1, rest) = rest.split_at_mut(1);
                let (c2, c3) = rest.split_at_mut(1);
                fill_row_rgba16_tail(rgba_row, xs, 0, big_endian, c0[0], c1[0], c2[0], c3[0]);
            }
        }
    }

    #[inline(always)]
    fn predict_chunk_i16(
        self,
        row: &[i16],
        row_left: &[i16],
        row_top: &[i16],
        row_topleft: &[i16],
        residuals: &mut [u16],
    ) -> usize {
        let mut prefix_size = 0usize;
        for ix in 0..Self::CHUNK_SIZE {
            let px = row[ix];
            let left = row_left[ix];
            let top = row_top[ix];
            let topleft = row_topleft[ix];
            let ac = left.wrapping_sub(topleft);
            let ab = left.wrapping_sub(top);
            let bc = top.wrapping_sub(topleft);
            let grad = (ac as u16).wrapping_add(top as u16) as i16;
            let d = ab ^ bc;
            let clamp = if d < 0 { top } else { left };
            let s = ac ^ bc;
            let pred = if s < 0 { grad } else { clamp };
            let res = pack_signed_fjxl(i32::from(px) - i32::from(pred)) as u16;
            residuals[ix] = res;
            if prefix_size == ix && res == 0 {
                prefix_size += 1;
            }
        }
        prefix_size
    }

    #[inline(always)]
    fn predict_chunk_i32(
        self,
        row: &[i32],
        row_left: &[i32],
        row_top: &[i32],
        row_topleft: &[i32],
        residuals: &mut [u32],
    ) -> usize {
        let mut prefix_size = 0usize;
        for ix in 0..Self::CHUNK_SIZE {
            let px = row[ix];
            let left = row_left[ix];
            let top = row_top[ix];
            let topleft = row_topleft[ix];
            let ac = left.wrapping_sub(topleft);
            let ab = left.wrapping_sub(top);
            let bc = top.wrapping_sub(topleft);
            let grad = (ac as u32).wrapping_add(top as u32) as i32;
            let d = ab ^ bc;
            let clamp = if d < 0 { top } else { left };
            let s = ac ^ bc;
            let pred = if s < 0 { grad } else { clamp };
            let res = pack_signed_fjxl(px.wrapping_sub(pred));
            residuals[ix] = res;
            if prefix_size == ix && res == 0 {
                prefix_size += 1;
            }
        }
        prefix_size
    }

    #[inline(always)]
    fn encode_chunk_u16(
        self,
        _depth_kind: DepthKind,
        residuals: &[u16],
        n: usize,
        skip: usize,
        code: &PrefixCode,
        _raw_nbits_simd: &[u8; 16],
        _raw_bits_simd: &[u8; 16],
        output: &mut FastBitWriter,
    ) {
        generic_encode_chunk_u16(residuals, n, skip, code, output);
    }

    #[inline(always)]
    fn encode_chunk_u32(
        self,
        residuals: &[u32],
        n: usize,
        skip: usize,
        code: &PrefixCode,
        _raw_nbits_simd: &[u8; 16],
        _raw_bits_simd: &[u8; 16],
        output: &mut FastBitWriter,
    ) {
        generic_encode_chunk_u32(residuals, n, skip, code, output);
    }
}

#[inline(always)]
fn encode_rle(count: usize, code: &PrefixCode, output: &mut FastBitWriter) {
    if count == 0 {
        return;
    }
    let count = count - (K_LZ77_MIN_LENGTH + 1);
    if count < K_LZ77_CACHE_SIZE {
        output.write(
            u32::from(code.lz77_cache_nbits[count]),
            code.lz77_cache_bits[count],
        );
    } else {
        let (token, nbits, bits) = encode_hybrid_uint_lz77(count as u32);
        let tok = token as usize;
        let mut wbits = u64::from(bits);
        wbits = (wbits << code.lz77_nbits[tok]) | u64::from(code.lz77_bits[tok]);
        wbits = (wbits << code.raw_nbits[0]) | u64::from(code.raw_bits[0]);
        output.write(
            u32::from(code.lz77_nbits[tok]) + nbits + u32::from(code.raw_nbits[0]),
            wbits,
        );
    }
}

trait ChunkSinkU16<B: FastLosslessBackend> {
    fn chunk(&mut self, backend: B, run: usize, residuals: &[u16], skip: usize, n: usize);
    fn finalize(&mut self, run: usize);
}

trait ChunkSinkU32<B: FastLosslessBackend> {
    fn chunk(&mut self, backend: B, run: usize, residuals: &[u32], skip: usize, n: usize);
    fn finalize(&mut self, run: usize);
}

struct ChunkEncoderU16<'a> {
    depth_kind: DepthKind,
    code: &'a PrefixCode,
    output: &'a mut FastBitWriter,
    raw_nbits_simd: [u8; 16],
    raw_bits_simd: [u8; 16],
}

impl<'a> ChunkEncoderU16<'a> {
    fn new(
        depth_kind: DepthKind,
        bitdepth: BitDepthSpec,
        code: &'a PrefixCode,
        output: &'a mut FastBitWriter,
    ) -> Self {
        let (raw_nbits_simd, raw_bits_simd) =
            bitdepth.prepare_for_simd(&code.raw_nbits, &code.raw_bits, code.numraw);
        Self {
            depth_kind,
            code,
            output,
            raw_nbits_simd,
            raw_bits_simd,
        }
    }
}

impl<B: FastLosslessBackend> ChunkSinkU16<B> for ChunkEncoderU16<'_> {
    #[inline(always)]
    fn chunk(&mut self, backend: B, run: usize, residuals: &[u16], skip: usize, n: usize) {
        encode_rle(run, self.code, self.output);
        backend.encode_chunk_u16(
            self.depth_kind,
            residuals,
            n,
            skip,
            self.code,
            &self.raw_nbits_simd,
            &self.raw_bits_simd,
            self.output,
        );
    }

    #[inline(always)]
    fn finalize(&mut self, run: usize) {
        encode_rle(run, self.code, self.output);
    }
}

struct ChunkEncoderU32<'a> {
    code: &'a PrefixCode,
    output: &'a mut FastBitWriter,
    raw_nbits_simd: [u8; 16],
    raw_bits_simd: [u8; 16],
}

impl<'a> ChunkEncoderU32<'a> {
    fn new(bitdepth: BitDepthSpec, code: &'a PrefixCode, output: &'a mut FastBitWriter) -> Self {
        let (raw_nbits_simd, raw_bits_simd) =
            bitdepth.prepare_for_simd(&code.raw_nbits, &code.raw_bits, code.numraw);
        Self {
            code,
            output,
            raw_nbits_simd,
            raw_bits_simd,
        }
    }
}

impl<B: FastLosslessBackend> ChunkSinkU32<B> for ChunkEncoderU32<'_> {
    #[inline(always)]
    fn chunk(&mut self, backend: B, run: usize, residuals: &[u32], skip: usize, n: usize) {
        encode_rle(run, self.code, self.output);
        backend.encode_chunk_u32(
            residuals,
            n,
            skip,
            self.code,
            &self.raw_nbits_simd,
            &self.raw_bits_simd,
            self.output,
        );
    }

    #[inline(always)]
    fn finalize(&mut self, run: usize) {
        encode_rle(run, self.code, self.output);
    }
}

struct ChunkSampleCollector<'a> {
    raw_counts: &'a mut [u64; K_NUM_RAW_SYMBOLS],
    lz77_counts: &'a mut [u64; K_NUM_LZ77],
}

impl ChunkSampleCollector<'_> {
    #[inline(always)]
    fn rle(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        self.raw_counts[0] += 1;
        let count = count - (K_LZ77_MIN_LENGTH + 1);
        let (token, _, _) = encode_hybrid_uint_lz77(count as u32);
        self.lz77_counts[token as usize] += 1;
    }
}

impl<B: FastLosslessBackend> ChunkSinkU16<B> for ChunkSampleCollector<'_> {
    #[inline(always)]
    fn chunk(&mut self, _backend: B, run: usize, residuals: &[u16], skip: usize, n: usize) {
        self.rle(run);
        for &res in &residuals[skip..n] {
            let (token, _, _) = encode_hybrid_uint_000(u32::from(res));
            self.raw_counts[token as usize] += 1;
        }
    }

    #[inline(always)]
    fn finalize(&mut self, _run: usize) {}
}

impl<B: FastLosslessBackend> ChunkSinkU32<B> for ChunkSampleCollector<'_> {
    #[inline(always)]
    fn chunk(&mut self, _backend: B, run: usize, residuals: &[u32], skip: usize, n: usize) {
        self.rle(run);
        for &res in &residuals[skip..n] {
            let (token, _, _) = encode_hybrid_uint_000(res);
            self.raw_counts[token as usize] += 1;
        }
    }

    #[inline(always)]
    fn finalize(&mut self, _run: usize) {}
}

struct ChannelRowProcessor<S> {
    sink: S,
    run: usize,
}

impl<S> ChannelRowProcessor<S> {
    fn new(sink: S) -> Self {
        Self { sink, run: 0 }
    }

    #[inline(always)]
    fn process_row_i16<B: FastLosslessBackend>(
        &mut self,
        backend: B,
        row: &[i16],
        row_left: &[i16],
        row_top: &[i16],
        row_topleft: &[i16],
        xs: usize,
    ) where
        S: ChunkSinkU16<B>,
    {
        let mut residuals = [0u16; 16];
        let mut x = 0usize;
        while x < xs {
            let n = B::CHUNK_SIZE.min(xs - x);
            let raw_prefix = backend.predict_chunk_i16(
                &row[x..],
                &row_left[x..],
                &row_top[x..],
                &row_topleft[x..],
                &mut residuals[..B::CHUNK_SIZE],
            );
            let prefix_size = n.min(raw_prefix);
            if prefix_size == n && (self.run > 0 || prefix_size > K_LZ77_MIN_LENGTH) {
                self.run += prefix_size;
            } else if prefix_size + self.run > K_LZ77_MIN_LENGTH {
                self.sink.chunk(
                    backend,
                    self.run + prefix_size,
                    &residuals[..B::CHUNK_SIZE],
                    prefix_size,
                    n,
                );
                self.run = 0;
            } else {
                self.sink
                    .chunk(backend, 0, &residuals[..B::CHUNK_SIZE], 0, n);
            }
            x += B::CHUNK_SIZE;
        }
    }

    #[inline(always)]
    fn process_row_i32<B: FastLosslessBackend>(
        &mut self,
        backend: B,
        row: &[i32],
        row_left: &[i32],
        row_top: &[i32],
        row_topleft: &[i32],
        xs: usize,
    ) where
        S: ChunkSinkU32<B>,
    {
        let mut residuals = [0u32; 16];
        let mut x = 0usize;
        while x < xs {
            let n = B::CHUNK_SIZE.min(xs - x);
            let raw_prefix = backend.predict_chunk_i32(
                &row[x..],
                &row_left[x..],
                &row_top[x..],
                &row_topleft[x..],
                &mut residuals[..B::CHUNK_SIZE],
            );
            let prefix_size = n.min(raw_prefix);
            if prefix_size == n && (self.run > 0 || prefix_size > K_LZ77_MIN_LENGTH) {
                self.run += prefix_size;
            } else if prefix_size + self.run > K_LZ77_MIN_LENGTH {
                self.sink.chunk(
                    backend,
                    self.run + prefix_size,
                    &residuals[..B::CHUNK_SIZE],
                    prefix_size,
                    n,
                );
                self.run = 0;
            } else {
                self.sink
                    .chunk(backend, 0, &residuals[..B::CHUNK_SIZE], 0, n);
            }
            x += B::CHUNK_SIZE;
        }
    }

    #[inline(always)]
    fn finalize_u16<B: FastLosslessBackend>(&mut self)
    where
        S: ChunkSinkU16<B>,
    {
        self.sink.finalize(self.run);
    }

    #[inline(always)]
    fn finalize_u32<B: FastLosslessBackend>(&mut self)
    where
        S: ChunkSinkU32<B>,
    {
        self.sink.finalize(self.run);
    }
}

#[inline(always)]
fn pixel_hash(p: u32) -> usize {
    (p.wrapping_mul(K_HASH_MULTIPLIER) >> (32 - K_HASH_EXP)) as usize
}

fn fill_row_palette(inrow: &[u8], xs: usize, lookup: &[i16], nb_chans: usize, out: &mut [i16]) {
    for (x, dst) in out[..xs].iter_mut().enumerate() {
        let mut p = 0u32;
        for i in 0..nb_chans {
            p |= u32::from(inrow[x * nb_chans + i]) << (8 * i);
        }
        *dst = lookup[pixel_hash(p)];
    }
}

fn detect_palette(row: &[u8], width: usize, nb_chans: usize, palette: &mut [u32]) -> bool {
    let mut collided = false;
    for x in 0..width {
        let mut p = 0u32;
        for i in 0..nb_chans {
            p |= u32::from(row[x * nb_chans + i]) << (8 * i);
        }
        let index = pixel_hash(p);
        collided |= palette[index] != 0 && p != palette[index];
        palette[index] = p;
    }
    collided
}

#[inline(always)]
fn palette_luma(p: u32, nb_chans: usize) -> f32 {
    let r = (p & 0xFF) as f32;
    let g = ((p >> 8) & 0xFF) as f32;
    let b = ((p >> 16) & 0xFF) as f32;
    #[cfg(target_arch = "aarch64")]
    let y = 0.114f32.mul_add(b, 0.587f32.mul_add(g, 0.299f32 * r)) + 0.01f32;
    #[cfg(not(target_arch = "aarch64"))]
    let y = 0.299f32 * r + 0.587f32 * g + 0.114f32 * b + 0.01f32;
    if nb_chans == 4 {
        y * (((p >> 24) & 0xFF) as f32)
    } else {
        y
    }
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn process_image_area_i16<B: FastLosslessBackend, S: ChunkSinkU16<B>>(
    backend: B,
    rgba: &[u8],
    x0: usize,
    y0: usize,
    xs: usize,
    yskip: usize,
    ys: usize,
    row_stride: usize,
    input_bytes: usize,
    nb_chans: usize,
    big_endian: bool,
    processors: &mut [ChannelRowProcessor<S>],
) {
    const ROW_LEN: usize = 256 + K_PADDING * 2;
    let mut group_data = vec![[[0i16; ROW_LEN]; 2]; nb_chans];

    for y in 0..ys {
        let row_off = row_stride * (y0 + y) + x0 * nb_chans * input_bytes;
        let rgba_row = &rgba[row_off..];
        let cur = y & 1;
        let prev = cur ^ 1;

        {
            let mut crow_slices: [&mut [i16]; 4] = [&mut [], &mut [], &mut [], &mut []];
            for (c, chan) in group_data.iter_mut().enumerate() {
                crow_slices[c] = &mut chan[cur][K_PADDING..];
            }
            backend.fill_row_i16(
                nb_chans,
                input_bytes,
                big_endian,
                rgba_row,
                xs,
                &mut crow_slices[..nb_chans],
            );
        }

        for chan in &mut group_data {
            let edge = if y > 0 { chan[prev][K_PADDING] } else { 0 };
            chan[cur][K_PADDING - 1] = edge;
            chan[prev][K_PADDING - 1] = edge;
        }
        if y < yskip {
            continue;
        }
        for (c, chan) in group_data.iter().enumerate() {
            let row = &chan[cur][K_PADDING..];
            let row_left = &chan[cur][K_PADDING - 1..];
            let row_top = if y == 0 {
                row_left
            } else {
                &chan[prev][K_PADDING..]
            };
            let row_topleft = if y == 0 {
                row_left
            } else {
                &chan[prev][K_PADDING - 1..]
            };
            processors[c].process_row_i16(backend, row, row_left, row_top, row_topleft, xs);
        }
    }
    for proc in processors.iter_mut().take(nb_chans) {
        proc.finalize_u16::<B>();
    }
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn process_image_area_i32<B: FastLosslessBackend, S: ChunkSinkU32<B>>(
    backend: B,
    rgba: &[u8],
    x0: usize,
    y0: usize,
    xs: usize,
    yskip: usize,
    ys: usize,
    row_stride: usize,
    nb_chans: usize,
    big_endian: bool,
    processors: &mut [ChannelRowProcessor<S>],
) {
    const ROW_LEN: usize = 256 + K_PADDING * 2;
    let mut group_data = vec![[[0i32; ROW_LEN]; 2]; nb_chans];

    for y in 0..ys {
        let row_off = row_stride * (y0 + y) + x0 * nb_chans * 2;
        let rgba_row = &rgba[row_off..];
        let cur = y & 1;
        let prev = cur ^ 1;

        {
            let mut crow_slices: [&mut [i32]; 4] = [&mut [], &mut [], &mut [], &mut []];
            for (c, chan) in group_data.iter_mut().enumerate() {
                crow_slices[c] = &mut chan[cur][K_PADDING..];
            }
            backend.fill_row_i32(
                nb_chans,
                big_endian,
                rgba_row,
                xs,
                &mut crow_slices[..nb_chans],
            );
        }

        for chan in &mut group_data {
            let edge = if y > 0 { chan[prev][K_PADDING] } else { 0 };
            chan[cur][K_PADDING - 1] = edge;
            chan[prev][K_PADDING - 1] = edge;
        }
        if y < yskip {
            continue;
        }
        for (c, chan) in group_data.iter().enumerate() {
            let row = &chan[cur][K_PADDING..];
            let row_left = &chan[cur][K_PADDING - 1..];
            let row_top = if y == 0 {
                row_left
            } else {
                &chan[prev][K_PADDING..]
            };
            let row_topleft = if y == 0 {
                row_left
            } else {
                &chan[prev][K_PADDING - 1..]
            };
            processors[c].process_row_i32(backend, row, row_left, row_top, row_topleft, xs);
        }
    }
    for proc in processors.iter_mut().take(nb_chans) {
        proc.finalize_u32::<B>();
    }
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn process_image_area_palette<B: FastLosslessBackend, S: ChunkSinkU16<B>>(
    backend: B,
    rgba: &[u8],
    x0: usize,
    y0: usize,
    xs: usize,
    _yskip: usize,
    ys: usize,
    row_stride: usize,
    lookup: &[i16],
    nb_chans: usize,
    row_encoder: &mut ChannelRowProcessor<S>,
) {
    // Note: matching upstream enc_fast_lossless.cc (`ProcessImageAreaPalette`),
    // `yskip` is intentionally not checked inside the row loop.
    const ROW_LEN: usize = 256 + K_PADDING * 2;
    let mut group_data = [[0i16; ROW_LEN]; 2];

    for y in 0..ys {
        let inrow = &rgba[row_stride * (y0 + y) + x0 * nb_chans..];
        let cur = y & 1;
        let prev = cur ^ 1;
        fill_row_palette(
            inrow,
            xs,
            lookup,
            nb_chans,
            &mut group_data[cur][K_PADDING..],
        );
        let edge = if y > 0 {
            group_data[prev][K_PADDING]
        } else {
            0
        };
        group_data[cur][K_PADDING - 1] = edge;
        group_data[prev][K_PADDING - 1] = edge;

        let row = &group_data[cur][K_PADDING..];
        let row_left = &group_data[cur][K_PADDING - 1..];
        let row_top = if y == 0 {
            row_left
        } else {
            &group_data[prev][K_PADDING..]
        };
        let row_topleft = if y == 0 {
            row_left
        } else {
            &group_data[prev][K_PADDING - 1..]
        };
        row_encoder.process_row_i16(backend, row, row_left, row_top, row_topleft, xs);
    }
    row_encoder.finalize_u16::<B>();
}

fn prepare_dc_global_common(
    is_single_group: bool,
    width: usize,
    height: usize,
    max_encoded_bits_per_sample: usize,
    code: &[PrefixCode; 4],
    output: &mut FastBitWriter,
) -> bool {
    let num_samples = if is_single_group { width * height } else { 0 };
    if !output.allocate(100_000 + num_samples * max_encoded_bits_per_sample) {
        return false;
    }
    output.write(1, 1); // default DC dequantization factors
    output.write(1, 1); // use global tree / histograms
    output.write(1, 0); // no lz77 for the tree

    output.write(1, 1); // simple code for the tree's context map
    output.write(2, 0); // all contexts clustered together
    output.write(1, 1); // use prefix code for tree
    output.write(4, 0); // 000 hybrid uint
    output.write(6, 0b100011); // Alphabet size is 4 (var16)
    output.write(2, 1); // simple prefix code
    output.write(2, 3); // with 4 symbols
    output.write(2, 0);
    output.write(2, 1);
    output.write(2, 2);
    output.write(2, 3);
    output.write(1, 0); // First tree encoding option

    const SYMBOL_BITS: [u64; 6] = [0b00, 0b10, 0b001, 0b101, 0b0011, 0b0111];
    const SYMBOL_NBITS: [u32; 6] = [2, 2, 3, 3, 4, 4];
    const TREE_SYMS: [usize; 26] = [
        1, 2, 1, 4, 1, 0, 0, 5, 0, 0, 0, 0, 5, 0, 0, 0, 0, 5, 0, 0, 0, 0, 5, 0, 0, 0,
    ];
    for v in TREE_SYMS {
        output.write(SYMBOL_NBITS[v], SYMBOL_BITS[v]);
    }

    output.write(1, 1); // Enable lz77 for the main bitstream
    output.write(2, 0b00); // lz77 offset 224
    output.write(4, 0b1010); // lz77 min length 7
    // 400 hybrid uint config for lz77
    output.write(4, 4);
    output.write(3, 0);
    output.write(3, 0);

    output.write(1, 1); // simple code for the context map
    output.write(2, 3); // 3 bits per entry
    output.write(3, 4); // channel 3
    output.write(3, 3); // channel 2
    output.write(3, 2); // channel 1
    output.write(3, 1); // channel 0
    output.write(3, 0); // distance histogram first

    output.write(1, 1); // use prefix codes
    output.write(4, 0); // 000 hybrid uint config for distances
    for _ in 0..4 {
        output.write(4, 0); // 000 hybrid uint config for symbols
    }

    // Distance alphabet size: 2
    output.write(5, 0b00001);
    // Symbol + LZ77 alphabet size: 512
    for _ in 0..4 {
        output.write(1, 1);
        output.write(4, 8);
        output.write(8, 256);
    }

    // Distance histogram: simple prefix code with one symbol (1)
    output.write(2, 1);
    output.write(2, 0);
    output.write(1, 1);

    for c in code {
        c.write_to(output);
    }

    // Group header for global modular image.
    output.write(1, 1); // Global tree
    output.write(1, 1); // All default wp
    true
}

fn prepare_dc_global(
    is_single_group: bool,
    width: usize,
    height: usize,
    max_encoded_bits_per_sample: usize,
    nb_chans: usize,
    code: &[PrefixCode; 4],
    output: &mut FastBitWriter,
) -> bool {
    if !prepare_dc_global_common(
        is_single_group,
        width,
        height,
        max_encoded_bits_per_sample,
        code,
        output,
    ) {
        return false;
    }
    if nb_chans > 2 {
        output.write(2, 0b01); // 1 transform
        output.write(2, 0b00); // RCT
        output.write(5, 0b00000); // Starting from ch 0
        output.write(2, 0b00); // YCoCg
    } else {
        output.write(2, 0b00); // no transforms
    }
    if !is_single_group {
        output.zero_pad_to_byte();
    }
    true
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn prepare_dc_global_palette_body<B: FastLosslessBackend>(
    backend: B,
    is_single_group: bool,
    width: usize,
    height: usize,
    max_encoded_bits_per_sample: usize,
    nb_chans: usize,
    code: &[PrefixCode; 4],
    palette: &[u32],
    pcolors: usize,
    output: &mut FastBitWriter,
) -> bool {
    if !prepare_dc_global_common(
        is_single_group,
        width,
        height,
        max_encoded_bits_per_sample,
        code,
        output,
    ) {
        return false;
    }
    output.write(2, 0b01); // 1 transform
    output.write(2, 0b01); // Palette
    output.write(5, 0b00000); // Starting from ch 0
    if nb_chans == 1 {
        output.write(2, 0b00); // 1-channel palette (Gray)
    } else if nb_chans == 3 {
        output.write(2, 0b01); // 3-channel palette (RGB)
    } else if nb_chans == 4 {
        output.write(2, 0b10); // 4-channel palette (RGBA)
    } else {
        output.write(2, 0b11);
        output.write(13, (nb_chans - 1) as u64);
    }
    if pcolors < 256 {
        output.write(2, 0b00);
        output.write(8, pcolors as u64);
    } else {
        output.write(2, 0b01);
        output.write(10, (pcolors - 256) as u64);
    }
    output.write(2, 0b00); // nb_deltas == 0
    output.write(4, 0); // Zero predictor for delta palette

    let encoder = ChunkEncoderU16::new(DepthKind::UpTo8, BitDepthSpec::UpTo8(8), &code[0], output);
    let mut row_encoder = ChannelRowProcessor::new(encoder);

    let mut p = vec![[0i16; 32 + 1024]; 4];
    let have_zero = 1usize;
    for i in 0..pcolors {
        let entry = palette[i];
        p[0][16 + i + have_zero] = (entry & 0xFF) as i16;
        p[1][16 + i + have_zero] = ((entry >> 8) & 0xFF) as i16;
        p[2][16 + i + have_zero] = ((entry >> 16) & 0xFF) as i16;
        p[3][16 + i + have_zero] = ((entry >> 24) & 0xFF) as i16;
    }
    p[0][15] = 0;
    row_encoder.process_row_i16(
        backend,
        &p[0][16..],
        &p[0][15..],
        &p[0][15..],
        &p[0][15..],
        pcolors,
    );
    p[1][15] = p[0][16];
    p[0][15] = p[0][16];
    if nb_chans > 1 {
        row_encoder.process_row_i16(
            backend,
            &p[1][16..],
            &p[1][15..],
            &p[0][16..],
            &p[0][15..],
            pcolors,
        );
    }
    p[2][15] = p[1][16];
    p[1][15] = p[1][16];
    if nb_chans > 2 {
        row_encoder.process_row_i16(
            backend,
            &p[2][16..],
            &p[2][15..],
            &p[1][16..],
            &p[1][15..],
            pcolors,
        );
    }
    p[3][15] = p[2][16];
    p[2][15] = p[2][16];
    if nb_chans > 3 {
        row_encoder.process_row_i16(
            backend,
            &p[3][16..],
            &p[3][15..],
            &p[2][16..],
            &p[2][15..],
            pcolors,
        );
    }
    row_encoder.finalize_u16::<B>();
    if !is_single_group {
        output.zero_pad_to_byte();
    }
    true
}

struct PrepareDcGlobalPaletteKernel<'a> {
    is_single_group: bool,
    width: usize,
    height: usize,
    max_encoded_bits_per_sample: usize,
    nb_chans: usize,
    code: &'a [PrefixCode; 4],
    palette: &'a [u32],
    pcolors: usize,
    output: &'a mut FastBitWriter,
}

impl<B: FastLosslessBackend> FastLosslessKernel<B> for PrepareDcGlobalPaletteKernel<'_> {
    type Output = bool;
    #[inline(always)]
    fn run(self, backend: B) -> bool {
        prepare_dc_global_palette_body(
            backend,
            self.is_single_group,
            self.width,
            self.height,
            self.max_encoded_bits_per_sample,
            self.nb_chans,
            self.code,
            self.palette,
            self.pcolors,
            self.output,
        )
    }
}

struct CollectSamplesKernel<'a> {
    rgba: &'a [u8],
    x0: usize,
    y0: usize,
    xs: usize,
    row_stride: usize,
    row_count: usize,
    raw_counts: &'a mut [[u64; K_NUM_RAW_SYMBOLS]; 4],
    lz77_counts: &'a mut [[u64; K_NUM_LZ77]; 4],
    is_single_group: bool,
    palette: bool,
    bitdepth: BitDepthSpec,
    nb_chans: usize,
    big_endian: bool,
    lookup: &'a [i16],
}

impl<B: FastLosslessBackend> FastLosslessKernel<B> for CollectSamplesKernel<'_> {
    type Output = ();
    #[inline(always)]
    fn run(self, backend: B) {
        if self.palette {
            let idx = usize::from(self.is_single_group);
            let collector = ChunkSampleCollector {
                raw_counts: &mut self.raw_counts[idx],
                lz77_counts: &mut self.lz77_counts[idx],
            };
            let mut proc = ChannelRowProcessor::new(collector);
            process_image_area_palette(
                backend,
                self.rgba,
                self.x0,
                self.y0,
                self.xs,
                1,
                1 + self.row_count,
                self.row_stride,
                self.lookup,
                self.nb_chans,
                &mut proc,
            );
        } else {
            let mut raw_iter = self.raw_counts.iter_mut();
            let mut lz_iter = self.lz77_counts.iter_mut();
            let mut procs: Vec<ChannelRowProcessor<ChunkSampleCollector<'_>>> = (0..self.nb_chans)
                .map(|_| {
                    ChannelRowProcessor::new(ChunkSampleCollector {
                        raw_counts: raw_iter.next().unwrap(),
                        lz77_counts: lz_iter.next().unwrap(),
                    })
                })
                .collect();
            match self.bitdepth {
                BitDepthSpec::UpTo8(_) | BitDepthSpec::From9To13(_) | BitDepthSpec::Exactly14 => {
                    process_image_area_i16(
                        backend,
                        self.rgba,
                        self.x0,
                        self.y0,
                        self.xs,
                        1,
                        1 + self.row_count,
                        self.row_stride,
                        self.bitdepth.input_bytes(),
                        self.nb_chans,
                        self.big_endian,
                        &mut procs,
                    );
                }
                BitDepthSpec::MoreThan14(_) => {
                    process_image_area_i32(
                        backend,
                        self.rgba,
                        self.x0,
                        self.y0,
                        self.xs,
                        1,
                        1 + self.row_count,
                        self.row_stride,
                        self.nb_chans,
                        self.big_endian,
                        &mut procs,
                    );
                }
            }
        }
    }
}

struct WriteAcSectionKernel<'a> {
    rgba: &'a [u8],
    x0: usize,
    y0: usize,
    xs: usize,
    ys: usize,
    row_stride: usize,
    is_single_group: bool,
    bitdepth: BitDepthSpec,
    nb_chans: usize,
    big_endian: bool,
    code: &'a [PrefixCode; 4],
    output: &'a mut [FastBitWriter; 4],
}

impl<B: FastLosslessBackend> FastLosslessKernel<B> for WriteAcSectionKernel<'_> {
    type Output = bool;
    #[inline(always)]
    fn run(self, backend: B) -> bool {
        let max_bits = self.bitdepth.max_encoded_bits_per_sample();
        for (i, writer) in self.output.iter_mut().enumerate().take(self.nb_chans) {
            if self.is_single_group && i == 0 {
                continue;
            }
            if !writer.allocate(self.xs * self.ys * max_bits + 4) {
                return false;
            }
        }
        if !self.is_single_group {
            self.output[0].write(1, 1); // Global tree
            self.output[0].write(1, 1); // All default wp
            self.output[0].write(2, 0b00); // 0 transforms
        }

        let mut out_iter = self.output.iter_mut();
        match self.bitdepth {
            BitDepthSpec::UpTo8(_) | BitDepthSpec::From9To13(_) | BitDepthSpec::Exactly14 => {
                let depth_kind = match self.bitdepth {
                    BitDepthSpec::UpTo8(_) => DepthKind::UpTo8,
                    BitDepthSpec::From9To13(_) => DepthKind::From9To13,
                    BitDepthSpec::Exactly14 => DepthKind::Exactly14,
                    BitDepthSpec::MoreThan14(_) => unreachable!(),
                };
                let mut procs: Vec<ChannelRowProcessor<ChunkEncoderU16<'_>>> = (0..self.nb_chans)
                    .map(|c| {
                        ChannelRowProcessor::new(ChunkEncoderU16::new(
                            depth_kind,
                            self.bitdepth,
                            &self.code[c],
                            out_iter.next().unwrap(),
                        ))
                    })
                    .collect();
                process_image_area_i16(
                    backend,
                    self.rgba,
                    self.x0,
                    self.y0,
                    self.xs,
                    0,
                    self.ys,
                    self.row_stride,
                    self.bitdepth.input_bytes(),
                    self.nb_chans,
                    self.big_endian,
                    &mut procs,
                );
            }
            BitDepthSpec::MoreThan14(_) => {
                let mut procs: Vec<ChannelRowProcessor<ChunkEncoderU32<'_>>> = (0..self.nb_chans)
                    .map(|c| {
                        ChannelRowProcessor::new(ChunkEncoderU32::new(
                            self.bitdepth,
                            &self.code[c],
                            out_iter.next().unwrap(),
                        ))
                    })
                    .collect();
                process_image_area_i32(
                    backend,
                    self.rgba,
                    self.x0,
                    self.y0,
                    self.xs,
                    0,
                    self.ys,
                    self.row_stride,
                    self.nb_chans,
                    self.big_endian,
                    &mut procs,
                );
            }
        }
        true
    }
}

struct WriteAcSectionPaletteKernel<'a> {
    rgba: &'a [u8],
    x0: usize,
    y0: usize,
    xs: usize,
    ys: usize,
    row_stride: usize,
    is_single_group: bool,
    code: &'a [PrefixCode; 4],
    lookup: &'a [i16],
    nb_chans: usize,
    output: &'a mut FastBitWriter,
}

impl<B: FastLosslessBackend> FastLosslessKernel<B> for WriteAcSectionPaletteKernel<'_> {
    type Output = bool;
    #[inline(always)]
    fn run(self, backend: B) -> bool {
        if !self.is_single_group {
            if !self.output.allocate(16 * self.xs * self.ys + 4) {
                return false;
            }
            self.output.write(1, 1); // Global tree
            self.output.write(1, 1); // All default wp
            self.output.write(2, 0b00); // 0 transforms
        }
        let code_idx = usize::from(self.is_single_group);
        let encoder = ChunkEncoderU16::new(
            DepthKind::UpTo8,
            BitDepthSpec::UpTo8(8),
            &self.code[code_idx],
            self.output,
        );
        let mut row_encoder = ChannelRowProcessor::new(encoder);
        process_image_area_palette(
            backend,
            self.rgba,
            self.x0,
            self.y0,
            self.xs,
            0,
            self.ys,
            self.row_stride,
            self.lookup,
            self.nb_chans,
            &mut row_encoder,
        );
        true
    }
}

/// Intermediate state of a fast-lossless frame (`JxlFastLosslessFrameState`).
pub struct JxlFastLosslessFrameState {
    input_callbacks: Option<JxlChunkedFrameInputSource>,
    width: usize,
    height: usize,
    num_groups_x: usize,
    num_groups_y: usize,
    num_dc_groups_x: usize,
    num_dc_groups_y: usize,
    nb_chans: usize,
    bitdepth: usize,
    big_endian: bool,
    #[allow(dead_code)]
    effort: i32,
    collided: bool,
    hcode: [PrefixCode; 4],
    lookup: Vec<i16>,
    header: FastBitWriter,
    group_data: Vec<[FastBitWriter; 4]>,
    group_sizes: Vec<usize>,
    ac_group_data_offset: usize,
    min_dc_global_size: usize,
    current_bit_writer: usize,
    bit_writer_byte_pos: usize,
    bits_in_buffer: usize,
    bit_buffer: u64,
    process_done: bool,
}

impl Default for JxlFastLosslessFrameState {
    fn default() -> Self {
        Self {
            input_callbacks: None,
            width: 0,
            height: 0,
            num_groups_x: 0,
            num_groups_y: 0,
            num_dc_groups_x: 0,
            num_dc_groups_y: 0,
            nb_chans: 0,
            bitdepth: 0,
            big_endian: false,
            effort: 0,
            collided: true,
            hcode: std::array::from_fn(|_| PrefixCode::default()),
            lookup: Vec::new(),
            header: FastBitWriter::default(),
            group_data: Vec::new(),
            group_sizes: Vec::new(),
            ac_group_data_offset: 0,
            min_dc_global_size: 0,
            current_bit_writer: 0,
            bit_writer_byte_pos: 0,
            bits_in_buffer: 0,
            bit_buffer: 0,
            process_done: false,
        }
    }
}

pub fn jxl_fast_lossless_output_size(frame: &JxlFastLosslessFrameState) -> usize {
    let total_size_groups: usize = frame.group_data.iter().map(section_size).sum();
    frame.header.bytes_written + total_size_groups
}

pub fn jxl_fast_lossless_max_required_output(frame: &JxlFastLosslessFrameState) -> usize {
    jxl_fast_lossless_output_size(frame) + 32
}

pub fn jxl_fast_lossless_prepare_header(
    frame: &mut JxlFastLosslessFrameState,
    add_image_header: bool,
    is_last: bool,
) -> bool {
    debug_assert!(!add_image_header);
    let output = &mut frame.header;
    if !output.allocate(1000 + frame.group_sizes.len() * 32) {
        return false;
    }
    let have_alpha = frame.nb_chans == 2 || frame.nb_chans == 4;

    // Handcrafted frame header.
    output.write(1, 0); // all_default
    output.write(2, 0b00); // regular frame
    output.write(1, 1); // modular
    output.write(2, 0b00); // default flags
    output.write(1, 0); // not YCbCr
    output.write(2, 0b00); // no upsampling
    if have_alpha {
        output.write(2, 0b00); // no alpha upsampling
    }
    output.write(2, 0b01); // default group size
    output.write(2, 0b00); // exactly one pass
    output.write(1, 0); // no custom size or origin
    output.write(2, 0b00); // kReplace blending mode
    if have_alpha {
        output.write(2, 0b00); // kReplace blending mode for alpha channel
    }
    output.write(1, u64::from(is_last)); // is_last
    if !is_last {
        output.write(2, 0b00); // can not be saved as reference
    }
    output.write(2, 0b00); // a frame has no name
    output.write(1, 0); // loop filter is not all_default
    output.write(1, 0); // no gaborish
    output.write(2, 0); // 0 EPF iters
    output.write(2, 0b00); // No LF extensions
    output.write(2, 0b00); // No FH extensions

    output.write(1, 0); // No TOC permutation
    output.zero_pad_to_byte(); // TOC is byte-aligned.
    debug_assert!(output.bytes_written <= K_MAX_FRAME_HEADER_SIZE);
    for &group_size in &frame.group_sizes {
        let bucket = toc_bucket(group_size);
        output.write(2, bucket as u64);
        output.write(
            (K_TOC_BITS[bucket] - 2) as u32,
            (group_size - K_GROUP_SIZE_OFFSET[bucket]) as u64,
        );
    }
    output.zero_pad_to_byte(); // Groups are byte-aligned.
    true
}

fn jxl_fast_lossless_output_aligned_section(
    bw: &FastBitWriter,
    output_processor: &mut JxlEncoderOutputProcessorWrapper,
) -> Status {
    debug_assert_eq!(bw.bits_in_buffer, 0);
    let data = &bw.data[..bw.bytes_written];
    let mut offset = 0usize;
    while offset < data.len() {
        let remaining = data.len() - offset;
        let mut buffer = output_processor.get_buffer(1, remaining)?;
        let n = buffer.size().min(remaining);
        if n == 0 {
            break;
        }
        buffer.append(&data[offset..offset + n])?;
        offset += n;
    }
    Ok(())
}

fn jxl_fast_lossless_output_headers(
    frame_state: &JxlFastLosslessFrameState,
    output_processor: &mut JxlEncoderOutputProcessorWrapper,
) -> Status {
    jxl_fast_lossless_output_aligned_section(&frame_state.header, output_processor)?;
    jxl_fast_lossless_output_aligned_section(&frame_state.group_data[0][0], output_processor)?;
    Ok(())
}

pub fn jxl_fast_lossless_write_output(
    frame: &mut JxlFastLosslessFrameState,
    output: &mut [u8],
) -> usize {
    debug_assert!(output.len() >= 32);
    let mut out_pos = 0usize;
    let total_len = output.len();

    loop {
        let nbc = frame.nb_chans;
        if frame.current_bit_writer > frame.group_data.len() * nbc {
            return out_pos;
        }
        let output_size = total_len - out_pos;
        if output_size <= 9 {
            return out_pos;
        }
        let writer = if frame.current_bit_writer == 0 {
            &frame.header
        } else {
            let idx = frame.current_bit_writer - 1;
            &frame.group_data[idx / nbc][idx % nbc]
        };
        let bw_pos = frame.bit_writer_byte_pos;
        let full_byte_count = (output_size - 9).min(writer.bytes_written - bw_pos);
        if frame.bits_in_buffer == 0 {
            output[out_pos..out_pos + full_byte_count]
                .copy_from_slice(&writer.data[bw_pos..bw_pos + full_byte_count]);
        } else {
            let mut i = 0usize;
            while i + 8 < full_byte_count {
                let chunk =
                    u64::from_le_bytes(writer.data[bw_pos + i..bw_pos + i + 8].try_into().unwrap());
                let out_word = frame.bit_buffer | (chunk << (frame.bits_in_buffer as u32));
                output[out_pos + i..out_pos + i + 8].copy_from_slice(&out_word.to_le_bytes());
                frame.bit_buffer = chunk >> (64 - frame.bits_in_buffer);
                i += 8;
            }
            while i < full_byte_count {
                add_bits(
                    8,
                    u64::from(writer.data[bw_pos + i]),
                    &mut output[out_pos + i..],
                    &mut frame.bits_in_buffer,
                    &mut frame.bit_buffer,
                );
                i += 1;
            }
        }
        out_pos += full_byte_count;
        frame.bit_writer_byte_pos += full_byte_count;
        if frame.bit_writer_byte_pos == writer.bytes_written {
            let trail_nbits = writer.bits_in_buffer;
            let trail_bits = writer.buffer;
            if trail_nbits != 0 {
                let n = add_bits(
                    trail_nbits as u32,
                    trail_bits,
                    &mut output[out_pos..],
                    &mut frame.bits_in_buffer,
                    &mut frame.bit_buffer,
                );
                out_pos += n;
            }
            frame.bit_writer_byte_pos = 0;
            frame.current_bit_writer += 1;
            if (frame.current_bit_writer - 1).is_multiple_of(nbc) && frame.bits_in_buffer != 0 {
                let pad = (8 - frame.bits_in_buffer) as u32;
                let n = add_bits(
                    pad,
                    0,
                    &mut output[out_pos..],
                    &mut frame.bits_in_buffer,
                    &mut frame.bit_buffer,
                );
                out_pos += n;
            }
        }
    }
}

pub fn jxl_fast_lossless_output_frame(
    frame_state: &mut JxlFastLosslessFrameState,
    output_processor: &mut JxlEncoderOutputProcessorWrapper,
) -> Status {
    let fl_size = jxl_fast_lossless_output_size(frame_state);
    let mut written = 0usize;
    while written < fl_size {
        let mut buffer = output_processor.get_buffer(32, fl_size - written)?;
        let n = jxl_fast_lossless_write_output(frame_state, buffer.as_mut_slice());
        if n == 0 {
            break;
        }
        buffer.advance(n)?;
        written += n;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn ll_prepare<B: FastLosslessBackend>(
    backend: B,
    input: InputSource<'_, '_>,
    width: usize,
    height: usize,
    bitdepth: BitDepthSpec,
    nb_chans: usize,
    big_endian: bool,
    effort: i32,
    oneshot: bool,
) -> Option<Box<JxlFastLosslessFrameState>> {
    assert!(width != 0);
    assert!(height != 0);

    let mut palette = vec![0u32; K_HASH_SIZE];
    let mut lookup = vec![0i16; K_HASH_SIZE];
    lookup[0] = 0;
    let mut pcolors = 0usize;
    let mut collided = effort < 2 || bitdepth.bitdepth() != 8 || !oneshot;

    let mut y0 = 0usize;
    while y0 < height && !collided {
        let ys = (height - y0).min(256);
        let mut x0 = 0usize;
        while x0 < width && !collided {
            let xs = (width - x0).min(256);
            let mut stride = 0usize;
            let buf = input.get_color_buffer(x0, y0, xs, ys, &mut stride);
            if buf.is_null() {
                return None;
            }
            // SAFETY: `buf` is nonnull and matches the `(xs, ys)` rectangle requested above.
            let rgba = unsafe { buf.bytes(ys, stride, xs * nb_chans) };
            for y in 0..ys {
                if collided {
                    break;
                }
                let row = &rgba[stride * y..];
                collided = detect_palette(row, xs, nb_chans, &mut palette);
            }
            x0 += 256;
        }
        y0 += 256;
    }

    let mut nb_entries = 0usize;
    if !collided {
        pcolors = 1; // always have all-zero as a palette color
        let mut have_color = false;
        let mut min_g = 255u8;
        let mut max_g = 0u8;
        for k in 0..K_HASH_SIZE {
            let entry = palette[k];
            if entry == 0 {
                continue;
            }
            let p = entry.to_le_bytes();
            palette[nb_entries] = entry;
            if p[0] != p[1] || p[0] != p[2] {
                have_color = true;
            }
            if p[1] < min_g {
                min_g = p[1];
            }
            if p[1] > max_g {
                max_g = p[1];
            }
            nb_entries += 1;
            if nb_entries + pcolors > K_MAX_COLORS {
                collided = true;
                break;
            }
        }
        if !have_color
            && ((i32::from(max_g) - i32::from(min_g)) as f32) < (nb_entries as f32) * 1.4f32
        {
            collided = true;
        }
    }
    if !collided {
        libcpp_sort(&mut palette[..nb_entries], |&ap, &bp| {
            if ap == 0 {
                return false;
            }
            if bp == 0 {
                return true;
            }
            palette_luma(ap, nb_chans) < palette_luma(bp, nb_chans)
        });
        for &entry in &palette[..nb_entries] {
            if entry == 0 {
                break;
            }
            lookup[pixel_hash(entry)] = pcolors as i16;
            pcolors += 1;
        }
    }

    let num_groups_x = width.div_ceil(256);
    let num_groups_y = height.div_ceil(256);
    let num_dc_groups_x = width.div_ceil(2048);
    let num_dc_groups_y = height.div_ceil(2048);

    let mut raw_counts = [[0u64; K_NUM_RAW_SYMBOLS]; 4];
    let mut lz77_counts = [[0u64; K_NUM_LZ77]; 4];
    let onegroup = num_groups_x == 1 && num_groups_y == 1;

    let mut sample_rows = |xg: usize, yg: usize, num_rows: usize| -> bool {
        let y0 = yg * 256;
        let x0 = xg * 256;
        let ys = (height - y0).min(256);
        let xs = (width - x0).min(256);
        let mut stride = 0usize;
        let buf = input.get_color_buffer(x0, y0, xs, ys, &mut stride);
        if buf.is_null() {
            return false;
        }
        // SAFETY: `buf` is nonnull and matches the `(xs, ys)` rectangle requested above.
        let rgba = unsafe { buf.bytes(ys, stride, xs * nb_chans * bitdepth.input_bytes()) };
        let y_begin_group = (ys.saturating_sub(num_rows)) / 2;
        let y_count = num_rows.min(ys.saturating_sub(y_begin_group + 1));
        let x_max = (xs / B::CHUNK_SIZE) * B::CHUNK_SIZE;
        backend.run_in_target(CollectSamplesKernel {
            rgba,
            x0: 0,
            y0: y_begin_group,
            xs: x_max,
            row_stride: stride,
            row_count: y_count,
            raw_counts: &mut raw_counts,
            lz77_counts: &mut lz77_counts,
            is_single_group: onegroup,
            palette: !collided,
            bitdepth,
            nb_chans,
            big_endian,
            lookup: &lookup,
        });
        true
    };

    if oneshot || effort >= 64 {
        for g in 0..num_groups_y * num_groups_x {
            let xg = g % num_groups_x;
            let yg = g / num_groups_x;
            let y0 = yg * 256;
            let ys = (height - y0).min(256);
            let num_rows = 2 * (effort as usize) * ys / 256;
            if !sample_rows(xg, yg, num_rows) {
                return None;
            }
        }
    } else if !sample_rows(
        (num_groups_x - 1) / 2,
        (num_groups_y - 1) / 2,
        2 * (effort as usize) * num_groups_x * num_groups_y,
    ) {
        return None;
    }

    let mut base_raw_counts: [u64; K_NUM_RAW_SYMBOLS] = [
        3843, 852, 1270, 1214, 1014, 727, 481, 300, 159, 51, 5, 1, 1, 1, 1, 1, 1, 1, 1,
    ];
    let doing_ycocg = nb_chans > 2 && collided;
    let large_palette = !collided || pcolors >= 256;
    let sym_end = bitdepth.num_symbols(doing_ycocg || large_palette);
    for count in &mut base_raw_counts[sym_end..] {
        *count = 0;
    }
    for channel_counts in &mut raw_counts {
        for (dst, &base) in channel_counts.iter_mut().zip(&base_raw_counts) {
            *dst = (*dst << 8) + base;
        }
    }
    if !collided {
        let (token, _, _) = encode_hybrid_uint_000(pack_signed_fjxl((pcolors as i32) - 1));
        let tok = token as usize;
        for count in &mut raw_counts[0][..=tok] {
            *count = (*count).max(1);
        }
        for count in raw_counts[0].iter_mut().take(10).skip(tok + 1) {
            *count = 1;
        }
    }

    const BASE_LZ77_COUNTS: [u64; K_NUM_LZ77] = [
        29, 27, 25, 23, 21, 21, 19, 18, 21, 17, 16, 15, 15, 14, 13, 13, 137, 98, 61, 34, 1, 1, 1,
        1, 1, 1, 1, 1, 0, 0, 0, 0, 0,
    ];
    for channel_counts in &mut lz77_counts {
        for (dst, &base) in channel_counts.iter_mut().zip(&BASE_LZ77_COUNTS) {
            *dst = (*dst << 8) + base;
        }
    }

    let mut frame_state = Box::new(JxlFastLosslessFrameState::default());
    for i in 0..4 {
        frame_state.hcode[i] = PrefixCode::build(bitdepth, &raw_counts[i], &lz77_counts[i]);
    }

    let num_dc_groups = num_dc_groups_x * num_dc_groups_y;
    let num_ac_groups = num_groups_x * num_groups_y;
    let num_groups = if onegroup {
        1
    } else {
        2 + num_dc_groups + num_ac_groups
    };
    frame_state.input_callbacks = input.callbacks();
    frame_state.width = width;
    frame_state.height = height;
    frame_state.num_groups_x = num_groups_x;
    frame_state.num_groups_y = num_groups_y;
    frame_state.num_dc_groups_x = num_dc_groups_x;
    frame_state.num_dc_groups_y = num_dc_groups_y;
    frame_state.nb_chans = nb_chans;
    frame_state.bitdepth = bitdepth.bitdepth();
    frame_state.big_endian = big_endian;
    frame_state.effort = effort;
    frame_state.collided = collided;
    frame_state.lookup = lookup;
    frame_state.group_data = (0..num_groups)
        .map(|_| std::array::from_fn(|_| FastBitWriter::default()))
        .collect();
    frame_state.group_sizes = vec![0; num_groups];

    let dc_ok = if collided {
        prepare_dc_global(
            onegroup,
            width,
            height,
            bitdepth.max_encoded_bits_per_sample(),
            nb_chans,
            &frame_state.hcode,
            &mut frame_state.group_data[0][0],
        )
    } else {
        backend.run_in_target(PrepareDcGlobalPaletteKernel {
            is_single_group: onegroup,
            width,
            height,
            max_encoded_bits_per_sample: bitdepth.max_encoded_bits_per_sample(),
            nb_chans,
            code: &frame_state.hcode,
            palette: &palette,
            pcolors,
            output: &mut frame_state.group_data[0][0],
        })
    };
    if !dc_ok {
        return None;
    }

    frame_state.group_sizes[0] = section_size(&frame_state.group_data[0]);
    if !onegroup {
        let (min_dc_global_size, ac_group_data_offset) =
            compute_ac_group_data_offset(frame_state.group_sizes[0], num_dc_groups, num_ac_groups);
        frame_state.min_dc_global_size = min_dc_global_size;
        frame_state.ac_group_data_offset = ac_group_data_offset;
    }

    Some(frame_state)
}

/// Wrapper certifying that `InputSource` is safe to invoke concurrently across
/// `ThreadPool` worker threads during `LLProcess`, matching `encode.h`'s
/// thread-safety contract for `JxlChunkedFrameInputSource`.
#[derive(Clone, Copy)]
struct SyncInputSource<'s, 'a>(InputSource<'s, 'a>);
// SAFETY: Buffer-mode adapters are read-only slices, and chunked input
// callbacks are contractually thread-safe for concurrent disjoint tile reads
// in `JxlChunkedFrameInputSource` (encode.h), as used by upstream `LLProcess`.
unsafe impl Sync for SyncInputSource<'_, '_> {}

impl<'s> SyncInputSource<'s, '_> {
    fn get_color_buffer(
        &self,
        xpos: usize,
        ypos: usize,
        xsize: usize,
        ysize: usize,
        row_offset: &mut usize,
    ) -> super::encode_internal::ScopedInputBuffer<'s> {
        self.0
            .get_color_buffer(xpos, ypos, xsize, ysize, row_offset)
    }
}

fn ll_process<B: FastLosslessBackend>(
    backend: B,
    frame_state: &mut JxlFastLosslessFrameState,
    input_override: Option<InputSource<'_, '_>>,
    is_last: bool,
    bitdepth: BitDepthSpec,
    pool: Option<&ThreadPool>,
    mut output_processor: Option<&mut JxlEncoderOutputProcessorWrapper>,
) -> Status {
    if frame_state.process_done {
        if !jxl_fast_lossless_prepare_header(frame_state, false, is_last) {
            return Err(StatusCode::GenericError);
        }
        if let Some(op) = output_processor {
            jxl_fast_lossless_output_frame(frame_state, op)?;
        }
        return Ok(());
    }

    let input = match input_override {
        Some(src) => src,
        // SAFETY: `frame_state.input_callbacks` was captured from a validated `InputSource`.
        None => unsafe {
            InputSource::from_callbacks(
                frame_state
                    .input_callbacks
                    .expect("streaming fast-lossless frame must retain input callbacks"),
            )
        },
    };
    let sync_input = SyncInputSource(input);

    let onegroup = frame_state.group_sizes.len() == 1;
    let streaming = !onegroup && output_processor.is_some();
    let total_groups = frame_state.num_groups_x * frame_state.num_groups_y;
    let max_groups = if streaming {
        K_MAX_LOCAL_GROUPS
    } else {
        total_groups
    };

    let mut start_pos = 0usize;
    if streaming {
        let op = output_processor.as_deref_mut().expect("streaming");
        start_pos = op.current_position();
        op.seek(start_pos + frame_state.ac_group_data_offset)?;
    }

    let num_dc_groups = frame_state.num_dc_groups_x * frame_state.num_dc_groups_y;
    let runner_has_error = AtomicU32::new(0);

    let mut offset = 0usize;
    while offset < total_groups {
        let num_groups = max_groups.min(total_groups - offset);
        let has_error = AtomicU32::new(0);

        if onegroup {
            // Single-group: group 0 appends directly to `frame_state.group_data[0]`,
            // which already contains the DC global header in channel 0.
            let width = frame_state.width;
            let height = frame_state.height;
            let nb_chans = frame_state.nb_chans;
            let big_endian = frame_state.big_endian;
            let collided = frame_state.collided;
            let hcode = &frame_state.hcode;
            let lookup = &frame_state.lookup;
            let gd_cell = Mutex::new(&mut frame_state.group_data[0]);
            let group_size_cell = Mutex::new(0usize);

            let run_res = run_on_pool(pool, 0, 1, &|_| Ok(()), &|_i, _| {
                let mut stride = 0usize;
                let buf = sync_input.get_color_buffer(0, 0, width, height, &mut stride);
                if buf.is_null() {
                    has_error.store(1, Ordering::Relaxed);
                    return Ok(());
                }
                // SAFETY: `buf` is nonnull and matches the `(width, height)` rectangle requested above.
                let rgba =
                    unsafe { buf.bytes(height, stride, width * nb_chans * bitdepth.input_bytes()) };
                let mut gd = gd_cell.lock().unwrap();
                let ok = if collided {
                    backend.run_in_target(WriteAcSectionKernel {
                        rgba,
                        x0: 0,
                        y0: 0,
                        xs: width,
                        ys: height,
                        row_stride: stride,
                        is_single_group: true,
                        bitdepth,
                        nb_chans,
                        big_endian,
                        code: hcode,
                        output: &mut gd,
                    })
                } else {
                    backend.run_in_target(WriteAcSectionPaletteKernel {
                        rgba,
                        x0: 0,
                        y0: 0,
                        xs: width,
                        ys: height,
                        row_stride: stride,
                        is_single_group: true,
                        code: hcode,
                        lookup,
                        nb_chans,
                        output: &mut gd[0],
                    })
                };
                if ok {
                    *group_size_cell.lock().unwrap() = section_size(&gd);
                } else {
                    has_error.store(1, Ordering::Relaxed);
                }
                Ok(())
            });
            if run_res.is_err() {
                runner_has_error.store(1, Ordering::Relaxed);
            }
            if has_error.load(Ordering::Relaxed) != 0 {
                return Err(StatusCode::GenericError);
            }
            if runner_has_error.load(Ordering::Relaxed) == 0 {
                frame_state.group_sizes[0] = *group_size_cell.lock().unwrap();
            }
        } else {
            // Multi-group: every AC group encodes into its own fresh `[FastBitWriter; 4]`
            // in parallel with zero contention.
            type GroupResult = ([FastBitWriter; 4], usize);
            let results: Vec<Mutex<Option<GroupResult>>> =
                (0..num_groups).map(|_| Mutex::new(None)).collect();
            let width = frame_state.width;
            let height = frame_state.height;
            let num_groups_x = frame_state.num_groups_x;
            let nb_chans = frame_state.nb_chans;
            let big_endian = frame_state.big_endian;
            let collided = frame_state.collided;
            let hcode = &frame_state.hcode;
            let lookup = &frame_state.lookup;

            let run_res = run_on_pool(pool, 0, num_groups as u32, &|_| Ok(()), &|task, _| {
                let i = task as usize;
                let g = offset + i;
                let xg = g % num_groups_x;
                let yg = g / num_groups_x;
                let xs = (width - xg * 256).min(256);
                let ys = (height - yg * 256).min(256);
                let x0 = xg * 256;
                let y0 = yg * 256;
                let mut stride = 0usize;
                let buf = sync_input.get_color_buffer(x0, y0, xs, ys, &mut stride);
                if buf.is_null() {
                    has_error.store(1, Ordering::Relaxed);
                    return Ok(());
                }
                // SAFETY: `buf` is nonnull and matches the `(xs, ys)` rectangle requested above.
                let rgba = unsafe { buf.bytes(ys, stride, xs * nb_chans * bitdepth.input_bytes()) };
                let mut gd: [FastBitWriter; 4] = std::array::from_fn(|_| FastBitWriter::default());
                let ok = if collided {
                    backend.run_in_target(WriteAcSectionKernel {
                        rgba,
                        x0: 0,
                        y0: 0,
                        xs,
                        ys,
                        row_stride: stride,
                        is_single_group: false,
                        bitdepth,
                        nb_chans,
                        big_endian,
                        code: hcode,
                        output: &mut gd,
                    })
                } else {
                    backend.run_in_target(WriteAcSectionPaletteKernel {
                        rgba,
                        x0: 0,
                        y0: 0,
                        xs,
                        ys,
                        row_stride: stride,
                        is_single_group: false,
                        code: hcode,
                        lookup,
                        nb_chans,
                        output: &mut gd[0],
                    })
                };
                if ok {
                    let sz = section_size(&gd);
                    *results[i].lock().unwrap() = Some((gd, sz));
                } else {
                    has_error.store(1, Ordering::Relaxed);
                }
                Ok(())
            });
            if run_res.is_err() {
                runner_has_error.store(1, Ordering::Relaxed);
            }
            if has_error.load(Ordering::Relaxed) != 0 {
                return Err(StatusCode::GenericError);
            }

            if streaming {
                let mut local_frame_state = JxlFastLosslessFrameState {
                    nb_chans: frame_state.nb_chans,
                    current_bit_writer: 1,
                    group_data: Vec::with_capacity(num_groups),
                    ..JxlFastLosslessFrameState::default()
                };
                for (i, slot) in results.into_iter().enumerate() {
                    let group_id = 2 + num_dc_groups + offset + i;
                    if let Some((gd, sz)) = slot.into_inner().unwrap() {
                        frame_state.group_sizes[group_id] = sz;
                        local_frame_state.group_data.push(gd);
                    } else {
                        local_frame_state
                            .group_data
                            .push(std::array::from_fn(|_| FastBitWriter::default()));
                    }
                }
                let op = output_processor.as_deref_mut().expect("streaming");
                jxl_fast_lossless_output_frame(&mut local_frame_state, op)?;
            } else {
                for (i, slot) in results.into_iter().enumerate() {
                    let group_id = 2 + num_dc_groups + offset + i;
                    if let Some((gd, sz)) = slot.into_inner().unwrap() {
                        frame_state.group_sizes[group_id] = sz;
                        frame_state.group_data[group_id] = gd;
                    }
                }
            }
        }

        offset += max_groups;
    }

    if streaming {
        let op = output_processor.as_deref_mut().expect("streaming");
        let end_pos = op.current_position();
        op.seek(start_pos)?;
        frame_state.group_data.truncate(1);
        let have_alpha = frame_state.nb_chans == 2 || frame_state.nb_chans == 4;
        let padding = compute_dc_global_padding(
            &frame_state.group_sizes,
            frame_state.ac_group_data_offset,
            frame_state.min_dc_global_size,
            have_alpha,
            is_last,
        );
        frame_state.group_data[0][0].ensure_extra_bytes(padding);
        for _ in 0..padding {
            frame_state.group_data[0][0].write(8, 0);
        }
        frame_state.group_sizes[0] += padding;
        if !jxl_fast_lossless_prepare_header(frame_state, false, is_last) {
            return Err(StatusCode::GenericError);
        }
        debug_assert_eq!(
            frame_state.ac_group_data_offset,
            jxl_fast_lossless_output_size(frame_state)
        );
        jxl_fast_lossless_output_headers(frame_state, op)?;
        op.seek(end_pos)?;
    } else if let Some(op) = output_processor {
        debug_assert!(onegroup);
        if !jxl_fast_lossless_prepare_header(frame_state, false, is_last) {
            return Err(StatusCode::GenericError);
        }
        jxl_fast_lossless_output_frame(frame_state, op)?;
    }

    frame_state.process_done = true;
    if runner_has_error.load(Ordering::Relaxed) != 0 {
        return Err(StatusCode::GenericError);
    }
    Ok(())
}

/// `JxlFastLosslessPrepareFrame` from `lib/jxl/enc_fast_lossless.cc`.
#[allow(clippy::too_many_arguments)]
pub fn jxl_fast_lossless_prepare_frame(
    input: InputSource<'_, '_>,
    width: usize,
    height: usize,
    nb_chans: usize,
    bitdepth: usize,
    big_endian: bool,
    effort: i32,
    oneshot: bool,
) -> Option<Box<JxlFastLosslessFrameState>> {
    assert!(bitdepth > 0);
    assert!(nb_chans <= 4 && nb_chans != 0);
    let spec = BitDepthSpec::from_bitdepth(bitdepth);
    match encoder_target() {
        #[cfg(target_arch = "aarch64")]
        Some(Target::Neon(_)) => ll_prepare(
            super::enc_fast_lossless_simd::neon::NeonBackend,
            input,
            width,
            height,
            spec,
            nb_chans,
            big_endian,
            effort,
            oneshot,
        ),
        #[cfg(target_arch = "x86_64")]
        Some(Target::Avx2(_)) => {
            if let Some(avx2) = super::enc_fast_lossless_simd::avx2::Avx2Backend::new() {
                ll_prepare(
                    avx2, input, width, height, spec, nb_chans, big_endian, effort, oneshot,
                )
            } else {
                ll_prepare(
                    ScalarBackend,
                    input,
                    width,
                    height,
                    spec,
                    nb_chans,
                    big_endian,
                    effort,
                    oneshot,
                )
            }
        }
        _ => ll_prepare(
            ScalarBackend,
            input,
            width,
            height,
            spec,
            nb_chans,
            big_endian,
            effort,
            oneshot,
        ),
    }
}

/// `JxlFastLosslessProcessFrame` from `lib/jxl/enc_fast_lossless.cc`, paired
/// with `FastLosslessRunnerAdapter` (`encode.cc`).
pub fn jxl_fast_lossless_process_frame(
    frame_state: &mut JxlFastLosslessFrameState,
    input_override: Option<InputSource<'_, '_>>,
    is_last: bool,
    pool: Option<&ThreadPool>,
    output_processor: Option<&mut JxlEncoderOutputProcessorWrapper>,
) -> Status {
    let spec = BitDepthSpec::from_bitdepth(frame_state.bitdepth);
    match encoder_target() {
        #[cfg(target_arch = "aarch64")]
        Some(Target::Neon(_)) => ll_process(
            super::enc_fast_lossless_simd::neon::NeonBackend,
            frame_state,
            input_override,
            is_last,
            spec,
            pool,
            output_processor,
        ),
        #[cfg(target_arch = "x86_64")]
        Some(Target::Avx2(_)) => {
            if let Some(avx2) = super::enc_fast_lossless_simd::avx2::Avx2Backend::new() {
                ll_process(
                    avx2,
                    frame_state,
                    input_override,
                    is_last,
                    spec,
                    pool,
                    output_processor,
                )
            } else {
                ll_process(
                    ScalarBackend,
                    frame_state,
                    input_override,
                    is_last,
                    spec,
                    pool,
                    output_processor,
                )
            }
        }
        _ => ll_process(
            ScalarBackend,
            frame_state,
            input_override,
            is_last,
            spec,
            pool,
            output_processor,
        ),
    }
}
