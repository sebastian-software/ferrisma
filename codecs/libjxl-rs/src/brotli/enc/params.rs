// Copyright 2016, 2017 Google Inc. All Rights Reserved.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.
// Mechanical translation of pinned Brotli c/enc/params.h, c/enc/quality.h,
// and encoder constants from c/include/brotli/encode.h.

#![forbid(unsafe_code)]

use super::super::constants::{
    BROTLI_LARGE_MAX_DISTANCE_BITS, BROTLI_MAX_ALLOWED_DISTANCE, BROTLI_MAX_DISTANCE,
    BROTLI_MAX_DISTANCE_BITS, brotli_calculate_distance_code_limit, brotli_distance_alphabet_size,
};

pub const BROTLI_MIN_WINDOW_BITS: i32 = 10;
pub const BROTLI_MAX_WINDOW_BITS: i32 = 24;
pub const BROTLI_LARGE_MAX_WINDOW_BITS: i32 = 30;
pub const BROTLI_MIN_INPUT_BLOCK_BITS: i32 = 16;
pub const BROTLI_MAX_INPUT_BLOCK_BITS: i32 = 24;
pub const BROTLI_MIN_QUALITY: i32 = 0;
pub const BROTLI_MAX_QUALITY: i32 = 11;

pub const BROTLI_DEFAULT_QUALITY: i32 = 11;
pub const BROTLI_DEFAULT_WINDOW: i32 = 22;

pub(crate) const FAST_ONE_PASS_COMPRESSION_QUALITY: i32 = 0;
pub(crate) const FAST_TWO_PASS_COMPRESSION_QUALITY: i32 = 1;
pub(crate) const ZOPFLIFICATION_QUALITY: i32 = 10;
pub(crate) const HQ_ZOPFLIFICATION_QUALITY: i32 = 11;

pub(crate) const MAX_QUALITY_FOR_STATIC_ENTROPY_CODES: i32 = 2;
pub(crate) const MIN_QUALITY_FOR_BLOCK_SPLIT: i32 = 4;
pub(crate) const MIN_QUALITY_FOR_NONZERO_DISTANCE_PARAMS: i32 = 4;
pub(crate) const MIN_QUALITY_FOR_OPTIMIZE_HISTOGRAMS: i32 = 4;
pub(crate) const MIN_QUALITY_FOR_EXTENSIVE_REFERENCE_SEARCH: i32 = 5;
pub(crate) const MIN_QUALITY_FOR_CONTEXT_MODELING: i32 = 5;
pub(crate) const MIN_QUALITY_FOR_HQ_CONTEXT_MODELING: i32 = 7;
pub(crate) const MIN_QUALITY_FOR_HQ_BLOCK_SPLITTING: i32 = 10;

pub(crate) const MAX_NUM_DELAYED_SYMBOLS: usize = 0x2FFF;

pub(crate) const MAX_ZOPFLI_LEN_QUALITY_10: usize = 150;
pub(crate) const MAX_ZOPFLI_LEN_QUALITY_11: usize = 325;
pub(crate) const BROTLI_LONG_COPY_QUICK_STEP: usize = 16384;

/// Matches `BROTLI_MAX_SIMD_QUALITY` in `c/common/platform.h`.
#[cfg(all(
    target_pointer_width = "64",
    target_env = "msvc",
    target_arch = "x86_64"
))]
pub(crate) const MAX_SIMD_QUALITY: Option<i32> = Some(7);

/// Matches `BROTLI_MAX_SIMD_QUALITY` in `c/common/platform.h`.
#[cfg(all(
    target_pointer_width = "64",
    not(all(target_env = "msvc", target_arch = "x86_64"))
))]
pub(crate) const MAX_SIMD_QUALITY: Option<i32> = Some(6);

/// Matches `BROTLI_MAX_SIMD_QUALITY` (undefined on 32-bit) in `c/common/platform.h`.
#[cfg(not(target_pointer_width = "64"))]
pub(crate) const MAX_SIMD_QUALITY: Option<i32> = None;

/// Options for `BROTLI_PARAM_MODE`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum BrotliEncoderMode {
    Generic = 0,
    Text = 1,
    Font = 2,
}

/// Operations for `BrotliEncoderCompressStream`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum BrotliEncoderOperation {
    Process = 0,
    Flush = 1,
    Finish = 2,
    EmitMetadata = 3,
}

/// Parameter selectors for `BrotliEncoderSetParameter`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum BrotliEncoderParameter {
    Mode = 0,
    Quality = 1,
    LgWin = 2,
    LgBlock = 3,
    DisableLiteralContextModeling = 4,
    SizeHint = 5,
    LargeWindow = 6,
    NPostfix = 7,
    NDirect = 8,
    StreamOffset = 9,
}

impl BrotliEncoderParameter {
    pub fn from_u32(value: u32) -> Option<Self> {
        match value {
            0 => Some(Self::Mode),
            1 => Some(Self::Quality),
            2 => Some(Self::LgWin),
            3 => Some(Self::LgBlock),
            4 => Some(Self::DisableLiteralContextModeling),
            5 => Some(Self::SizeHint),
            6 => Some(Self::LargeWindow),
            7 => Some(Self::NPostfix),
            8 => Some(Self::NDirect),
            9 => Some(Self::StreamOffset),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BrotliHasherParams {
    pub(crate) hasher_type: i32,
    pub(crate) bucket_bits: i32,
    pub(crate) block_bits: i32,
    pub(crate) num_last_distances_to_check: i32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BrotliDistanceParams {
    pub(crate) distance_postfix_bits: u32,
    pub(crate) num_direct_distance_codes: u32,
    pub(crate) alphabet_size_max: u32,
    pub(crate) alphabet_size_limit: u32,
    pub(crate) max_distance: usize,
}

impl Default for BrotliDistanceParams {
    fn default() -> Self {
        let alphabet_size_max = brotli_distance_alphabet_size(0, 0, BROTLI_MAX_DISTANCE_BITS);
        Self {
            distance_postfix_bits: 0,
            num_direct_distance_codes: 0,
            alphabet_size_max,
            alphabet_size_limit: alphabet_size_max,
            max_distance: BROTLI_MAX_DISTANCE as usize,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BrotliEncoderParams {
    pub(crate) mode_raw: u32,
    pub(crate) quality: i32,
    pub(crate) lgwin: i32,
    pub(crate) lgblock: i32,
    pub(crate) stream_offset: usize,
    pub(crate) size_hint: usize,
    pub(crate) disable_literal_context_modeling: bool,
    pub(crate) large_window: bool,
    pub(crate) hasher: BrotliHasherParams,
    pub(crate) dist: BrotliDistanceParams,
}

impl Default for BrotliEncoderParams {
    fn default() -> Self {
        Self {
            mode_raw: BrotliEncoderMode::Generic as u32,
            quality: BROTLI_DEFAULT_QUALITY,
            lgwin: BROTLI_DEFAULT_WINDOW,
            lgblock: 0,
            stream_offset: 0,
            size_hint: 0,
            disable_literal_context_modeling: false,
            large_window: false,
            hasher: BrotliHasherParams::default(),
            dist: BrotliDistanceParams::default(),
        }
    }
}

#[inline]
pub(crate) fn max_hash_table_size(quality: i32) -> usize {
    if quality == FAST_ONE_PASS_COMPRESSION_QUALITY {
        1 << 15
    } else {
        1 << 17
    }
}

#[inline]
pub(crate) fn max_zopfli_len(params: &BrotliEncoderParams) -> usize {
    if params.quality <= 10 {
        MAX_ZOPFLI_LEN_QUALITY_10
    } else {
        MAX_ZOPFLI_LEN_QUALITY_11
    }
}

#[inline]
pub(crate) fn max_zopfli_candidates(params: &BrotliEncoderParams) -> usize {
    if params.quality <= 10 { 1 } else { 5 }
}

pub(crate) fn sanitize_params(params: &mut BrotliEncoderParams) {
    params.quality = params.quality.clamp(BROTLI_MIN_QUALITY, BROTLI_MAX_QUALITY);
    if params.quality <= MAX_QUALITY_FOR_STATIC_ENTROPY_CODES {
        params.large_window = false;
    }
    if params.lgwin < BROTLI_MIN_WINDOW_BITS {
        params.lgwin = BROTLI_MIN_WINDOW_BITS;
    } else {
        let max_lgwin = if params.large_window {
            BROTLI_LARGE_MAX_WINDOW_BITS
        } else {
            BROTLI_MAX_WINDOW_BITS
        };
        if params.lgwin > max_lgwin {
            params.lgwin = max_lgwin;
        }
    }
}

pub(crate) fn compute_lg_block(params: &BrotliEncoderParams) -> i32 {
    let mut lgblock = params.lgblock;
    if params.quality == FAST_ONE_PASS_COMPRESSION_QUALITY
        || params.quality == FAST_TWO_PASS_COMPRESSION_QUALITY
    {
        lgblock = params.lgwin;
    } else if params.quality < MIN_QUALITY_FOR_BLOCK_SPLIT {
        lgblock = 14;
    } else if lgblock == 0 {
        lgblock = 16;
        if params.quality >= 9 && params.lgwin > lgblock {
            lgblock = 18.min(params.lgwin);
        }
    } else {
        lgblock = lgblock.clamp(BROTLI_MIN_INPUT_BLOCK_BITS, BROTLI_MAX_INPUT_BLOCK_BITS);
    }
    lgblock
}

#[inline]
pub(crate) fn compute_rb_bits(params: &BrotliEncoderParams) -> i32 {
    1 + params.lgwin.max(params.lgblock)
}

#[inline]
pub(crate) fn max_metablock_size(params: &BrotliEncoderParams) -> usize {
    let bits = compute_rb_bits(params).min(BROTLI_MAX_INPUT_BLOCK_BITS);
    1usize << bits
}

#[inline]
pub(crate) fn literal_spree_length_for_sparse_search(params: &BrotliEncoderParams) -> usize {
    if params.quality < 9 { 64 } else { 512 }
}

pub(crate) fn choose_hasher(params: &BrotliEncoderParams, hparams: &mut BrotliHasherParams) {
    if params.quality > 9 {
        hparams.hasher_type = 10;
    } else if params.quality == 4 && params.size_hint >= (1 << 20) {
        hparams.hasher_type = 54;
    } else if params.quality < 5 {
        hparams.hasher_type = params.quality;
    } else if params.lgwin <= 16 {
        hparams.hasher_type = if params.quality < 7 {
            40
        } else if params.quality < 9 {
            41
        } else {
            42
        };
    } else if params.size_hint >= (1 << 20) && params.lgwin >= 19 {
        hparams.hasher_type = match MAX_SIMD_QUALITY {
            Some(max_simd) if params.quality <= max_simd => 68,
            _ => 6,
        };
        hparams.block_bits = params.quality - 1;
        hparams.bucket_bits = 15;
        hparams.num_last_distances_to_check = if params.quality < 7 {
            4
        } else if params.quality < 9 {
            10
        } else {
            16
        };
    } else {
        hparams.hasher_type = match MAX_SIMD_QUALITY {
            Some(max_simd) if params.quality <= max_simd => 58,
            _ => 5,
        };
        hparams.block_bits = params.quality - 1;
        hparams.bucket_bits = if params.quality < 7 { 14 } else { 15 };
        hparams.num_last_distances_to_check = if params.quality < 7 {
            4
        } else if params.quality < 9 {
            10
        } else {
            16
        };
    }

    if params.lgwin > 24 {
        if hparams.hasher_type == 3 {
            hparams.hasher_type = 35;
        }
        if hparams.hasher_type == 54 {
            hparams.hasher_type = 55;
        }
        if hparams.hasher_type == 6 || hparams.hasher_type == 68 {
            hparams.hasher_type = 65;
        }
    }
}

pub(crate) fn brotli_init_distance_params(
    dist_params: &mut BrotliDistanceParams,
    npostfix: u32,
    ndirect: u32,
    large_window: bool,
) {
    dist_params.distance_postfix_bits = npostfix;
    dist_params.num_direct_distance_codes = ndirect;

    let mut alphabet_size_max =
        brotli_distance_alphabet_size(npostfix, ndirect, BROTLI_MAX_DISTANCE_BITS);
    let mut alphabet_size_limit = alphabet_size_max;
    let mut max_distance = ndirect
        .wrapping_add(1u32 << (BROTLI_MAX_DISTANCE_BITS + npostfix + 2))
        .wrapping_sub(1u32 << (npostfix + 2));

    if large_window {
        let limit =
            brotli_calculate_distance_code_limit(BROTLI_MAX_ALLOWED_DISTANCE, npostfix, ndirect);
        alphabet_size_max =
            brotli_distance_alphabet_size(npostfix, ndirect, BROTLI_LARGE_MAX_DISTANCE_BITS);
        alphabet_size_limit = limit.max_alphabet_size;
        max_distance = limit.max_distance;
    }

    dist_params.alphabet_size_max = alphabet_size_max;
    dist_params.alphabet_size_limit = alphabet_size_limit;
    dist_params.max_distance = max_distance as usize;
}
