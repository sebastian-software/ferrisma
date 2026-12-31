/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated from upstream/aom/av1/encoder/x86/cnn_avx2.c (ADR 0056, ADR 0058).
// Upstream compiles it with -mavx2. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
// The two statement macros of the file (PERFORM_CONVOLVE_FOR_3_5X5_BLOCKS,
// PERFORM_CONVOLVE_FOR_1_5X5_BLOCK) were expanded with the C preprocessor
// before printing; their `do { ... } while (0)` stays a loop that runs once.
// Each `_mm*_mul_ps` and `_mm*_add_ps` and each scalar `*` and `+` is a
// separate rounding, as in the original built with -ffp-contract=off
// (ADR 0024); Rust never contracts.
//
// Translation notes:
// - Every function carries `avx2`, the flag upstream compiles the file with.
//   The RTCD specializations are exported under their upstream names.
// - Pointer and array parameters stay raw pointers; local arrays are Rust
//   arrays and start zeroed. DECLARE_ALIGNED arrays keep their alignment
//   through `Aligned16`/`Aligned32`.
// - C integer conversions are explicit (`as`); `assert` becomes
//   `debug_assert!`. Immediate operands become const generics; shift counts
//   that are run-time `int` values use the count-register intrinsics, which is
//   what GCC and Clang emit for a non-constant count.
// - Scalar accesses through cast pointers (`*(int *)p`) are unaligned reads
//   and writes, as x86 compilers emit them.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    unused_assignments,
    unused_mut,
    unused_parens
)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::av1::encoder::cnn::av1_cnn_convolve_no_maxpool_padding_valid_c;
use crate::av1::encoder::types::CNN_LAYER_CONFIG;
use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use core::arch::x86_64::*;

#[repr(C, align(16))]
struct Aligned16<T>(T);
#[repr(C, align(32))]
struct Aligned32<T>(T);

// This mask rearranges source pixels in the order shown below.
// shuffle_src_layer0[0][8]: applied on source pixels 0 to 7.
// shuffle_src_layer0[1][8]: applied on source pixels 7 to 14.
// This shuffling is needed to process 3 5x5 blocks which need
// source pixels in the following order.
// 1st 5x5 block: source pixels needed are 0 to 4,
// 2nd 5x5 block: source pixels needed are 4 to 8,
// 3rd 5x5 block: source pixels needed are 8 to 12.
// Source pixels are loaded like mentioned below.
// load_src0 : 0, 1, 2, 3, 4, 5, 6, 7
// load_src1 : 7, 8, 9, 10, 11, 12, 13, 14
// After applying masks, source bytes will be in the order:
// load_src0 : 0, 1, 2, 3, 4, 4, 5, 6
//             consists 5 pixels needed for 1st 5x5 block and
//             first 3 pixels needed for 2nd 5x5 block.
// load_src1 : 7, 8, 8, 9, 10, 11, 12, x
//             consists last 2 pixels needed for 2nd 5x5 block and
//             5 pixels needed for 3rd 5x5 block.
static shuffle_src_layer0: Aligned32<[[u32; 8]; 2]> =
    Aligned32([[0, 1, 2, 3, 4, 4, 5, 6], [0, 1, 1, 2, 3, 4, 5, 0]]);

// This mask rearrange the weights to match shuffled source pixels order.
static shuffle_weight_layer0: Aligned32<[[u32; 8]; 2]> =
    Aligned32([[0, 1, 2, 3, 4, 0, 1, 2], [3, 4, 0, 1, 2, 3, 4, 0]]);

// Shuffle mask used to rearrange weights corresponding to layer 1 and layer 2.
// For layer 1 and layer 2, convolution happens at 2x2 as filter_width and
// filter_height are equal to 2. So rearranging the weights in the
// order shown below to match source pixels. Basically this mask replicates
// the weights across the width of 2.
static shuffle_weight_layer_1_and_2: Aligned32<[[u32; 8]; 2]> =
    Aligned32([[0, 1, 0, 1, 0, 1, 0, 1], [2, 3, 2, 3, 2, 3, 2, 3]]);

// After the stages of multiplication and accumulation, the output values
// in the register will be jumbled. In order to store register into
// output buffer in a proper way, the following mask is applied on output
// register.
static shuffle_output_layer_1_and_2: Aligned32<[u32; 8]> = Aligned32([0, 1, 4, 5, 2, 3, 6, 7]);

// Load weights needed for layer 0 (for 5x5 block processing),
// and fill the registers appropriately to match source pixel mapping.
#[inline]
#[target_feature(enable = "avx2")]
fn prepare_weights_for_5x5_convolve_ref_body(
    (mut off, cstep, shuffle_weight, weight_mask_0, weight_mask_1): (
        i32,
        i32,
        &mut [__m256; 10],
        __m256i,
        __m256i,
    ),
    _op0: impl Fn(isize) -> f32,
    _op1: impl Fn(isize, f32),
    _op2: impl Fn(isize) -> __m256,
) {
    for row in 0..5 {
        for col in 0..5 {
            _op1(
                (row as isize) * ((8) as isize) + (col as isize),
                _op0(off as isize),
            );
            off += cstep;
        }
    }
    shuffle_weight[0] = _op2((0 as isize) * ((8) as isize));
    shuffle_weight[1] = _op2((1 as isize) * ((8) as isize));
    shuffle_weight[2] = _op2((2 as isize) * ((8) as isize));
    shuffle_weight[3] = _op2((3 as isize) * ((8) as isize));
    shuffle_weight[4] = _op2((4 as isize) * ((8) as isize));
    shuffle_weight[0] = _mm256_permutevar8x32_ps(shuffle_weight[0], weight_mask_0);
    shuffle_weight[1] = _mm256_permutevar8x32_ps(shuffle_weight[1], weight_mask_0);
    shuffle_weight[2] = _mm256_permutevar8x32_ps(shuffle_weight[2], weight_mask_0);
    shuffle_weight[3] = _mm256_permutevar8x32_ps(shuffle_weight[3], weight_mask_0);
    shuffle_weight[4] = _mm256_permutevar8x32_ps(shuffle_weight[4], weight_mask_0);
    shuffle_weight[5] = _mm256_permutevar8x32_ps(shuffle_weight[0], weight_mask_1);
    shuffle_weight[6] = _mm256_permutevar8x32_ps(shuffle_weight[1], weight_mask_1);
    shuffle_weight[7] = _mm256_permutevar8x32_ps(shuffle_weight[2], weight_mask_1);
    shuffle_weight[8] = _mm256_permutevar8x32_ps(shuffle_weight[3], weight_mask_1);
    shuffle_weight[9] = _mm256_permutevar8x32_ps(shuffle_weight[4], weight_mask_1);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn prepare_weights_for_5x5_convolve_ref(
    layer_config_weights: *const f32,
    mut off: i32,
    weight: *mut [f32; 8],
    cstep: i32,
    shuffle_weight: &mut [__m256; 10],
    weight_mask_0: __m256i,
    weight_mask_1: __m256i,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`layer_config_weights`, `weight`) are valid for the region and alignment accessed by `prepare_weights_for_5x5_convolve_ref`.
    prepare_weights_for_5x5_convolve_ref_body(
        (off, cstep, shuffle_weight, weight_mask_0, weight_mask_1),
        _rd(layer_config_weights),
        _wr(weight.cast::<f32>()),
        _rdu(weight.cast::<f32>().cast_const()),
    );
}

// For each row, loads source pixels 0 to 7(load_src_0), 7 to 14(load_src_1) and
// arranges them appropriately to process 3 blocks.
// Load masks needed for shuffling of output and weights.
#[inline]
#[target_feature(enable = "avx2")]
fn load_shuffle_masks_for_2x2_convolve_core(
    output_mask: &mut __m256i,
    weight_mask: &mut [__m256i; 2],
) {
    // Load shuffle buffer needed to sort the output.
    *output_mask = _mm256_setr_epi32(
        shuffle_output_layer_1_and_2.0[0] as i32,
        shuffle_output_layer_1_and_2.0[1] as i32,
        shuffle_output_layer_1_and_2.0[2] as i32,
        shuffle_output_layer_1_and_2.0[3] as i32,
        shuffle_output_layer_1_and_2.0[4] as i32,
        shuffle_output_layer_1_and_2.0[5] as i32,
        shuffle_output_layer_1_and_2.0[6] as i32,
        shuffle_output_layer_1_and_2.0[7] as i32,
    );
    // Load shuffle buffers needed for weight.
    weight_mask[0] = {
        let _a = &shuffle_weight_layer_1_and_2.0[0];
        _mm256_setr_epi32(
            _a[0] as i32,
            _a[1] as i32,
            _a[2] as i32,
            _a[3] as i32,
            _a[4] as i32,
            _a[5] as i32,
            _a[6] as i32,
            _a[7] as i32,
        )
    };
    weight_mask[1] = {
        let _a = &shuffle_weight_layer_1_and_2.0[1];
        _mm256_setr_epi32(
            _a[0] as i32,
            _a[1] as i32,
            _a[2] as i32,
            _a[3] as i32,
            _a[4] as i32,
            _a[5] as i32,
            _a[6] as i32,
            _a[7] as i32,
        )
    };
}

// Load weights needed for layer 1 and 2 (for 2x2 block processing),
// and fill the registers appropriately to match source pixel mapping.
#[inline]
#[target_feature(enable = "avx2")]
fn prepare_weights_for_2x2_convolve_ref_body<
    _F0: Fn(isize) -> __m128,
    _F1: Fn(isize) -> f32,
    _F2: Fn(isize, f32),
>(
    (_op2, shuffle_weight, cstep): (_F0, &mut [__m256; 2], i32),
    (_op0, _op1, weight_mask): (_F1, _F2, &[__m256i; 2]),
    mut off: i32,
) {
    // Weights needed for 2x2 block.
    for i in 0..4 {
        _op1(i as isize, _op0(off as isize));
        off += cstep;
    }
    let weight_vec: __m256 = _mm256_castps128_ps256(_op2(0_isize));
    shuffle_weight[0] = _mm256_permutevar8x32_ps(weight_vec, weight_mask[0]);
    shuffle_weight[1] = _mm256_permutevar8x32_ps(weight_vec, weight_mask[1]);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn prepare_weights_for_2x2_convolve_ref(
    layer_config_weights: *const f32,
    mut off: i32,
    cstep: i32,
    shuffle_weight: &mut [__m256; 2],
    weight_mask: &[__m256i; 2],
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`layer_config_weights`) are valid for the region and alignment accessed by `prepare_weights_for_2x2_convolve_ref`.
    let mut weight = [0.0; 4];
    let _p_weight = weight.as_mut_ptr();
    prepare_weights_for_2x2_convolve_ref_body(
        (_rdu(_p_weight.cast_const()), shuffle_weight, cstep),
        (_rd(layer_config_weights), _wr(_p_weight), weight_mask),
        off,
    );
}

// Do convolution of one 5x5 block.
// Do convolution on 8 horizontal 2x2 blocks.
#[inline]
#[target_feature(enable = "avx2")]
fn perform_convolve_for_8h_2x2_blocks_body(
    (in_stride, shuffle_output_mask): (i32, __m256i),
    _op0: impl Fn(isize) -> __m256,
    _op1: impl Fn(isize) -> __m256,
    _op2: impl Fn(isize) -> __m256,
    _op3: impl Fn(isize, __m256),
) {
    let mut load_src: [__m256; 4] = [_mm256_setzero_ps(); 4];
    // Load input into source registers.
    load_src[0] = _op0(0_isize);
    load_src[1] = _op0(8_isize);
    load_src[2] = _op0(in_stride as isize);
    load_src[3] = _op0((in_stride as isize) + 8_isize);
    // Multiply the loaded input with corresponding weights.
    load_src[0] = _mm256_mul_ps(load_src[0], _op1(0_isize));
    load_src[1] = _mm256_mul_ps(load_src[1], _op1(0_isize));
    load_src[2] = _mm256_mul_ps(load_src[2], _op1(1_isize));
    load_src[3] = _mm256_mul_ps(load_src[3], _op1(1_isize));
    // Accumulate across 2x2 blocks.
    load_src[0] = _mm256_add_ps(load_src[0], load_src[2]);
    load_src[1] = _mm256_add_ps(load_src[1], load_src[3]);
    load_src[0] = _mm256_hadd_ps(load_src[0], load_src[1]);
    // Sort the output in order to store into output buffer.
    load_src[0] = _mm256_permutevar8x32_ps(load_src[0], shuffle_output_mask);
    _op3(0_isize, _mm256_add_ps(_op2(0_isize), load_src[0]));
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn perform_convolve_for_8h_2x2_blocks(
    input_ptr: *const f32,
    in_stride: i32,
    weight: *mut __m256,
    out_accum: *mut __m256,
    shuffle_output_mask: __m256i,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input_ptr`, `weight`, `out_accum`) are valid for the region and alignment accessed by `perform_convolve_for_8h_2x2_blocks`.
    perform_convolve_for_8h_2x2_blocks_body(
        (in_stride, shuffle_output_mask),
        _rdu(input_ptr),
        _rd(weight.cast_const()),
        _rd(out_accum.cast_const()),
        _wr(out_accum),
    );
}

// Do convolution on 8 (4 horizontal x 2 vertical) 2x2 blocks.
#[inline]
#[target_feature(enable = "avx2")]
fn perform_convolve_for_4hx2v_2x2_blocks_body(
    (in_stride, shuffle_output_mask): (i32, __m256i),
    _op0: impl Fn(isize) -> __m256,
    _op1: impl Fn(isize) -> __m256,
    _op2: impl Fn(isize) -> __m256,
    _op3: impl Fn(isize, __m256),
) {
    let mut load_src: [__m256; 4] = [_mm256_setzero_ps(); 4];
    // Load input into source registers.
    load_src[0] = _op0(0_isize);
    load_src[1] = _op0(in_stride as isize);
    load_src[2] = _op0((in_stride * 2) as isize);
    load_src[3] = _op0((in_stride * 3) as isize);
    // Multiply the loaded input with corresponding weights.
    load_src[0] = _mm256_mul_ps(load_src[0], _op1(0_isize));
    load_src[1] = _mm256_mul_ps(load_src[1], _op1(1_isize));
    load_src[2] = _mm256_mul_ps(load_src[2], _op1(0_isize));
    load_src[3] = _mm256_mul_ps(load_src[3], _op1(1_isize));
    // Accumulate across 2x2 blocks.
    load_src[0] = _mm256_add_ps(load_src[0], load_src[1]);
    load_src[2] = _mm256_add_ps(load_src[2], load_src[3]);
    load_src[0] = _mm256_hadd_ps(load_src[0], load_src[2]);
    // Sort the output in order to store into output buffer.
    load_src[0] = _mm256_permutevar8x32_ps(load_src[0], shuffle_output_mask);
    _op3(0_isize, _mm256_add_ps(_op2(0_isize), load_src[0]));
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn perform_convolve_for_4hx2v_2x2_blocks(
    input_ptr: *const f32,
    in_stride: i32,
    weight: *mut __m256,
    out_accum: *mut __m256,
    shuffle_output_mask: __m256i,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input_ptr`, `weight`, `out_accum`) are valid for the region and alignment accessed by `perform_convolve_for_4hx2v_2x2_blocks`.
    perform_convolve_for_4hx2v_2x2_blocks_body(
        (in_stride, shuffle_output_mask),
        _rdu(input_ptr),
        _rd(weight.cast_const()),
        _rd(out_accum.cast_const()),
        _wr(out_accum),
    );
}

// AVX2 variant of av1_cnn_convolve_no_maxpool_padding_valid_c(), when
// filter_width and filter_height are equal to 5.
// CNN convolve parsing is based on av1_intra_mode_cnn_partition_cnn_config.
// Based on the configuration set for each layer, the current encoder
// always chooses the case of no_maxpool_padding_valid.
// And also for layer 0 convolution happens at 5x5 level as the
// filter_width and filter_height are set as 5.
#[inline]
#[target_feature(enable = "avx2")]
fn cnn_convolve_no_maxpool_padding_valid_5x5_avx2_body<_F0: Fn(isize) -> f32>(
    (_op12, channel_step, out_stride): (_F0, i32, i32),
    (in_height, in_stride, start_idx, in_width, cstep): (i32, i32, i32, i32, i32),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize) -> i32,
    _op2: impl Fn(isize) -> i32,
    _op3: impl Fn(isize) -> i32,
    _op4: impl Fn(isize) -> i32,
    _op5: impl Fn(isize, isize) -> f32,
    _op6: impl Fn(isize) -> i32,
    _op7: impl Fn(isize, i32, isize, i32, &mut [__m256; 10], __m256i, __m256i),
    _op8: impl Fn(isize, isize) -> __m256,
    _op9: impl Fn(isize, isize, f32),
    _op10: impl Fn(isize, isize) -> __m128,
    _op11: impl Fn(isize, isize) -> f32,
) {
    let kFilterWidth: i32 = 5;
    let kFilterHeight: i32 = 5;
    let kSkipWidth: i32 = 4;
    let kSkipHeight: i32 = 4;
    debug_assert!(_op0(0_isize) == kFilterWidth && _op1(0_isize) == kFilterHeight);
    debug_assert!(_op2(0_isize) == kSkipWidth && _op3(0_isize) == kSkipHeight);
    // Load shuffle buffers needed for source.
    let block0_1: __m256i = {
        let _a = &shuffle_src_layer0.0[0];
        _mm256_setr_epi32(
            _a[0] as i32,
            _a[1] as i32,
            _a[2] as i32,
            _a[3] as i32,
            _a[4] as i32,
            _a[5] as i32,
            _a[6] as i32,
            _a[7] as i32,
        )
    };
    let block1_2: __m256i = {
        let _a = &shuffle_src_layer0.0[1];
        _mm256_setr_epi32(
            _a[0] as i32,
            _a[1] as i32,
            _a[2] as i32,
            _a[3] as i32,
            _a[4] as i32,
            _a[5] as i32,
            _a[6] as i32,
            _a[7] as i32,
        )
    };
    // Load shuffle buffers needed for weight.
    let weight_mask_0: __m256i = {
        let _a = &shuffle_weight_layer0.0[0];
        _mm256_setr_epi32(
            _a[0] as i32,
            _a[1] as i32,
            _a[2] as i32,
            _a[3] as i32,
            _a[4] as i32,
            _a[5] as i32,
            _a[6] as i32,
            _a[7] as i32,
        )
    };
    let weight_mask_1: __m256i = {
        let _a = &shuffle_weight_layer0.0[1];
        _mm256_setr_epi32(
            _a[0] as i32,
            _a[1] as i32,
            _a[2] as i32,
            _a[3] as i32,
            _a[4] as i32,
            _a[5] as i32,
            _a[6] as i32,
            _a[7] as i32,
        )
    };
    // Width needs to be moved to go to next iteration of processing 3 5x5 blocks.
    let kSkipWidthForNextIter: i32 = kSkipWidth * 3;
    // Minimum width required to process 3 5x5 blocks at a time.
    // min width (for processing 3 5x5 block) = 2*skip_width + filter_width
    // Here, skip_width specifies how much width we should move while processing
    // next block convolution and filter_width specifies for how many pixels
    // filter needs to be applied.
    let kMinWidthFor3_5x5Blocks: i32 = kSkipWidth * 2 + kFilterWidth;
    {
        let mut i: i32 = start_idx;
        while i < _op4(0_isize) {
            let out_ch_bias: f32 = _op5(0_isize, i as isize);
            for k in 0.._op6(0_isize) {
                let mut shuffle_weight: [__m256; 10] = [_mm256_setzero_ps(); 10];
                // Weights needed are 5x5, for SIMD purpose made this array as 5x8.
                let mut off: i32 = k * _op4(0_isize) + i;
                // In layer 0, the convolution process happens at 5x5.
                // The weights needed for 5x5 block are same across the in-channels,
                // which is why the load of weights happens once for each in-channel.
                _op7(
                    0_isize,
                    off,
                    0_isize,
                    cstep,
                    &mut shuffle_weight,
                    weight_mask_0,
                    weight_mask_1,
                );
                {
                    let mut h: i32 = 0;
                    let mut u: i32 = 0;
                    while h < in_height - kFilterHeight + 1 {
                        let out_h: i32 = u * out_stride;
                        let mut v: i32 = 0;
                        let mut w: i32 = 0;
                        let mut rem_width: i32 = in_width;
                        // Processing 3 5x5 blocks at a time, if sufficient width is present.
                        while rem_width >= kMinWidthFor3_5x5Blocks {
                            let mut load_src_0: __m256;
                            let mut load_src_1: __m256;
                            let mut accum_src_0: __m256 = _mm256_setzero_ps();
                            let mut accum_src_1: __m256 = _mm256_setzero_ps();
                            let _input_ptr_di: isize = k as isize;
                            let mut input_ptr: isize = (h * in_stride + w) as isize;
                            loop {
                                for row in 0..5 {
                                    load_src_0 = _op8(_input_ptr_di, input_ptr);
                                    load_src_1 = _op8(_input_ptr_di, input_ptr + 7_isize);
                                    load_src_0 = _mm256_permutevar8x32_ps(load_src_0, block0_1);
                                    load_src_1 = _mm256_permutevar8x32_ps(load_src_1, block1_2);
                                    load_src_0 = _mm256_mul_ps(
                                        load_src_0,
                                        shuffle_weight[(0 + row) as usize],
                                    );
                                    load_src_1 = _mm256_mul_ps(
                                        load_src_1,
                                        shuffle_weight[(5 + row) as usize],
                                    );
                                    accum_src_0 = _mm256_add_ps(load_src_0, accum_src_0);
                                    accum_src_1 = _mm256_add_ps(load_src_1, accum_src_1);
                                    input_ptr = input_ptr + (in_stride as isize);
                                }
                                if !(0 != 0) {
                                    break;
                                }
                            }
                            // Accumulate across column.
                            let mut accum: __m256 = _mm256_hadd_ps(accum_src_0, accum_src_1);
                            let mut tmp_reg_0: __m128 = _mm256_extractf128_ps::<1>(accum_src_0);
                            let mut tmp_reg_1: __m128 = _mm256_extractf128_ps::<1>(accum_src_1);
                            let mut accum_l: __m128 = _mm256_castps256_ps128(accum);
                            let mut accum_h: __m128 = _mm256_extractf128_ps::<1>(accum);
                            let mut tmp_reg_2: __m128 = _mm_add_ps(accum_l, tmp_reg_0);
                            let mut tmp_reg_3: __m128 = _mm_add_ps(tmp_reg_0, accum_h);
                            let mut tmp_reg_4: __m128 = _mm_add_ps(tmp_reg_1, accum_h);
                            // 1st 5x5 block output.
                            _op9(
                                i as isize,
                                (out_h + v) as isize,
                                out_ch_bias
                                    + _mm_cvtss_f32(tmp_reg_2)
                                    + _mm_cvtss_f32(_mm_shuffle_ps::<1>(accum_l, accum_l)),
                            );
                            // 2nd 5x5 block output.
                            _op9(
                                i as isize,
                                (out_h + v + 1) as isize,
                                out_ch_bias
                                    + _mm_cvtss_f32(_mm_shuffle_ps::<1>(tmp_reg_3, tmp_reg_3))
                                    + _mm_cvtss_f32(_mm_shuffle_ps::<2>(accum_l, accum_l)),
                            );
                            // 3rd 5x5 block output.
                            _op9(
                                i as isize,
                                (out_h + v + 2) as isize,
                                out_ch_bias
                                    + _mm_cvtss_f32(_mm_shuffle_ps::<2>(tmp_reg_4, tmp_reg_4))
                                    + _mm_cvtss_f32(_mm_shuffle_ps::<3>(accum_l, accum_l)),
                            );
                            v += 3;
                            w += kSkipWidthForNextIter;
                            rem_width -= kSkipWidthForNextIter;
                        }
                        // Process remaining blocks as single 5x5 block at a time.
                        while rem_width >= kFilterWidth {
                            let mut last_column_sum: f32 = 0 as f32;
                            let mut accum: __m128 = _mm_setzero_ps();
                            let _input_ptr_di: isize = k as isize;
                            let mut input_ptr: isize = (h * in_stride + w) as isize;
                            loop {
                                let mut load_src: [__m128; 5] = [_mm_setzero_ps(); 5];
                                load_src[0] = _op10(_input_ptr_di, input_ptr);
                                last_column_sum += _op11(_input_ptr_di, input_ptr + 4_isize)
                                    * _op12((0 as isize) * ((8) as isize) + 4_isize);
                                input_ptr = input_ptr + (in_stride as isize);
                                load_src[1] = _op10(_input_ptr_di, input_ptr);
                                last_column_sum += _op11(_input_ptr_di, input_ptr + 4_isize)
                                    * _op12((1 as isize) * ((8) as isize) + 4_isize);
                                input_ptr = input_ptr + (in_stride as isize);
                                load_src[2] = _op10(_input_ptr_di, input_ptr);
                                last_column_sum += _op11(_input_ptr_di, input_ptr + 4_isize)
                                    * _op12((2 as isize) * ((8) as isize) + 4_isize);
                                input_ptr = input_ptr + (in_stride as isize);
                                load_src[3] = _op10(_input_ptr_di, input_ptr);
                                last_column_sum += _op11(_input_ptr_di, input_ptr + 4_isize)
                                    * _op12((3 as isize) * ((8) as isize) + 4_isize);
                                input_ptr = input_ptr + (in_stride as isize);
                                load_src[4] = _op10(_input_ptr_di, input_ptr);
                                last_column_sum += _op11(_input_ptr_di, input_ptr + 4_isize)
                                    * _op12((4 as isize) * ((8) as isize) + 4_isize);
                                load_src[0] = _mm_mul_ps(
                                    load_src[0],
                                    _mm256_castps256_ps128(shuffle_weight[0]),
                                );
                                load_src[1] = _mm_mul_ps(
                                    load_src[1],
                                    _mm256_castps256_ps128(shuffle_weight[1]),
                                );
                                load_src[2] = _mm_mul_ps(
                                    load_src[2],
                                    _mm256_castps256_ps128(shuffle_weight[2]),
                                );
                                load_src[3] = _mm_mul_ps(
                                    load_src[3],
                                    _mm256_castps256_ps128(shuffle_weight[3]),
                                );
                                load_src[4] = _mm_mul_ps(
                                    load_src[4],
                                    _mm256_castps256_ps128(shuffle_weight[4]),
                                );
                                accum = _mm_add_ps(load_src[0], accum);
                                load_src[1] = _mm_add_ps(load_src[1], load_src[2]);
                                load_src[3] = _mm_add_ps(load_src[3], load_src[4]);
                                load_src[1] = _mm_add_ps(load_src[1], load_src[3]);
                                accum = _mm_add_ps(accum, load_src[1]);
                                if !(0 != 0) {
                                    break;
                                }
                            }
                            // Accumulate across column.
                            accum = _mm_hadd_ps(accum, accum);
                            _op9(
                                i as isize,
                                (out_h + v) as isize,
                                out_ch_bias
                                    + last_column_sum
                                    + _mm_cvtss_f32(accum)
                                    + _mm_cvtss_f32(_mm_shuffle_ps::<1>(accum, accum)),
                            );
                            v += 1;
                            w += kSkipWidth;
                            rem_width -= kSkipWidth;
                        }
                        h += kSkipHeight;
                        u += 1;
                    }
                }
            }
            i += channel_step;
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn cnn_convolve_no_maxpool_padding_valid_5x5_avx2(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    start_idx: i32,
    cstep: i32,
    channel_step: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `layer_config`, `output`) are valid for the region and alignment accessed by `cnn_convolve_no_maxpool_padding_valid_5x5_avx2`.
    let mut weight = [[0.0; 8]; 5];
    let _p_weight = weight.as_mut_ptr() as *mut f32;
    cnn_convolve_no_maxpool_padding_valid_5x5_avx2_body(
        (_rd(_p_weight.cast_const()), channel_step, out_stride),
        (in_height, in_stride, start_idx, in_width, cstep),
        |o| unsafe { (*layer_config.offset(o)).filter_width },
        |o| unsafe { (*layer_config.offset(o)).filter_height },
        |o| unsafe { (*layer_config.offset(o)).skip_width },
        |o| unsafe { (*layer_config.offset(o)).skip_height },
        |o| unsafe { (*layer_config.offset(o)).out_channels },
        |o, i| unsafe { *(*layer_config.offset(o)).bias.offset(i) },
        |o| unsafe { (*layer_config.offset(o)).in_channels },
        |o0, a1, o2, a3, a4, a5, a6| unsafe {
            prepare_weights_for_5x5_convolve_ref(
                (*layer_config.offset(0)).weights.offset(o0),
                a1,
                _p_weight.offset(o2) as *mut _,
                a3,
                a4,
                a5,
                a6,
            )
        },
        |di0, o0| unsafe { _mm256_loadu_ps((*input.offset(di0)).offset(o0)) },
        |di, o, v| unsafe { *((*output.offset(di)).offset(o)) = v },
        |di0, o0| unsafe { _mm_loadu_ps((*input.offset(di0)).offset(o0)) },
        |di, o| unsafe { *(*input.offset(di)).offset(o) },
    );
}

// AVX2 implementation for layer 1.
#[inline]
#[target_feature(enable = "avx2")]
fn cnn_convolve_no_maxpool_padding_valid_layer1_avx2_body(
    (channel_step, out_stride, in_stride, start_idx, cstep): (i32, i32, i32, i32, i32),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize, isize) -> f32,
    _op2: impl Fn(isize) -> i32,
    _op3: impl Fn(isize, i32, i32, &mut [__m256; 2], &[__m256i; 2]),
    _op4: impl Fn(isize, isize, i32, &mut [__m256], isize, &mut [__m256], isize, __m256i),
    _op5: impl Fn(isize, isize, __m256),
) {
    let mut weight_mask: [__m256i; 2] = [_mm256_setzero_si256(); 2];
    let mut shuffle_output_mask: __m256i = _mm256_setzero_si256();
    load_shuffle_masks_for_2x2_convolve_core(&mut shuffle_output_mask, &mut weight_mask);
    let kInHeight: i32 = 16;
    let kFilterHeight: i32 = 2;
    let kSkipHeight: i32 = 2;
    {
        let mut i: i32 = start_idx;
        while i < _op0(0_isize) {
            let mut bias_reg: __m256 = _mm256_set1_ps(_op1(0_isize, i as isize));
            // out_accum registers are used to store the 2x2 convolve outputs
            // (calculated over input block size), which are accumulated across the
            // in_channels. As per the design, each iteration of for loop processes 8
            // (horizontal) 2x2 blocks and stores in corresponding out_accum register
            // (as input size is 16x16, a total of 64 2x2 blocks are present and 8
            // out_accum registers are enough to store the outputs).
            // Hence for loops corresponding to 'j' and 'h', below, run over the number
            // of out_accum registers.
            let mut out_accum: [__m256; 8] = [_mm256_setzero_ps(); 8];
            for j in 0..8 {
                out_accum[j as usize] = bias_reg;
            }
            for k in 0.._op2(0_isize) {
                let mut shuffle_weight: [__m256; 2] = [_mm256_setzero_ps(); 2];
                let mut off: i32 = k * _op0(0_isize) + i;
                // In layer 1, the convolution process happens at 2x2.
                // The weights needed for 2x2 block are same across the in-channels,
                // which is why the load of weights happens once for each in-channel.
                _op3(0_isize, off, cstep, &mut shuffle_weight, &weight_mask);
                {
                    let mut h: i32 = 0;
                    let mut u: i32 = 0;
                    while h < kInHeight - kFilterHeight + 1 {
                        let _input_ptr_di: isize = k as isize;
                        let mut input_ptr: isize = (h * in_stride) as isize;
                        _op4(
                            _input_ptr_di,
                            input_ptr,
                            in_stride,
                            &mut shuffle_weight[..],
                            0_isize,
                            &mut out_accum[..],
                            u as isize,
                            shuffle_output_mask,
                        );
                        h += kSkipHeight;
                        u += 1;
                    }
                }
            }
            // Store output of layer 1.
            for j in 0..8 {
                _op5(i as isize, (j * out_stride) as isize, out_accum[j as usize]);
            }
            i += channel_step;
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn cnn_convolve_no_maxpool_padding_valid_layer1_avx2(
    input: *mut *const f32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    start_idx: i32,
    cstep: i32,
    channel_step: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `layer_config`, `output`) are valid for the region and alignment accessed by `cnn_convolve_no_maxpool_padding_valid_layer1_avx2`.
    cnn_convolve_no_maxpool_padding_valid_layer1_avx2_body(
        (channel_step, out_stride, in_stride, start_idx, cstep),
        |o| unsafe { (*layer_config.offset(o)).out_channels },
        |o, i| unsafe { *(*layer_config.offset(o)).bias.offset(i) },
        |o| unsafe { (*layer_config.offset(o)).in_channels },
        |o0, a1, a2, a3, a4| unsafe {
            prepare_weights_for_2x2_convolve_ref(
                (*layer_config.offset(0)).weights.offset(o0),
                a1,
                a2,
                a3,
                a4,
            )
        },
        |di0, o0, a1, a2, o2, a3, o3, a4| unsafe {
            perform_convolve_for_8h_2x2_blocks(
                (*input.offset(di0)).offset(o0),
                a1,
                a2.as_mut_ptr().offset(o2),
                a3.as_mut_ptr().offset(o3),
                a4,
            )
        },
        |di0, o0, a1| unsafe { _mm256_storeu_ps((*output.offset(di0)).offset(o0), a1) },
    );
}

// AVX2 implementation for layer 2.
#[inline]
#[target_feature(enable = "avx2")]
fn cnn_convolve_no_maxpool_padding_valid_layer2_avx2_body(
    (channel_step, out_stride, in_stride, start_idx, cstep): (i32, i32, i32, i32, i32),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize, isize) -> f32,
    _op2: impl Fn(isize) -> i32,
    _op3: impl Fn(isize, i32, i32, &mut [__m256; 2], &[__m256i; 2]),
    _op4: impl Fn(isize, isize, i32, &mut [__m256], isize, &mut [__m256], isize, __m256i),
    _op5: impl Fn(isize, isize, __m256),
) {
    let mut weight_mask: [__m256i; 2] = [_mm256_setzero_si256(); 2];
    let mut shuffle_output_mask: __m256i = _mm256_setzero_si256();
    load_shuffle_masks_for_2x2_convolve_core(&mut shuffle_output_mask, &mut weight_mask);
    let kInHeight: i32 = 8;
    let kFilterHeight: i32 = 2;
    let kSkipHeight: i32 = 2;
    {
        let mut i: i32 = start_idx;
        while i < _op0(0_isize) {
            let mut bias_reg: __m256 = _mm256_set1_ps(_op1(0_isize, i as isize));
            // out_accum registers are used to store the 2x2 convolve outputs
            // (calculated over input block size), which are accumulated across the
            // in_channels. As per the design, each iteration of for loop processes 8
            // (4 horizontal x 2 vertical) 2x2 blocks and stores in corresponding
            // out_accum register (as input size is 8x8, a total of 16 2x2 blocks are
            // present and 2 out_accum registers are enough to store the outputs).
            // Hence for loops corresponding to 'j' and 'h', below, run over the number
            // of out_accum registers.
            let mut out_accum: [__m256; 2] = [_mm256_setzero_ps(); 2];
            // Height needs to be moved to go to next iteration of processing
            // while processing 2 2x2 blocks vertically.
            let kSkipHeightForNextIter: i32 = kSkipHeight * 2;
            for j in 0..2 {
                out_accum[j as usize] = bias_reg;
            }
            for k in 0.._op2(0_isize) {
                let mut shuffle_weight: [__m256; 2] = [_mm256_setzero_ps(); 2];
                let mut off: i32 = k * _op0(0_isize) + i;
                // In layer 2, the convolution process happens at 2x2.
                // The weights needed for 2x2 block are same across the in-channels,
                // which is why the load of weights happens once for each in-channel.
                _op3(0_isize, off, cstep, &mut shuffle_weight, &weight_mask);
                {
                    let mut h: i32 = 0;
                    let mut u: i32 = 0;
                    while h < kInHeight - kFilterHeight + 1 {
                        let _input_ptr_di: isize = k as isize;
                        let mut input_ptr: isize = (h * in_stride) as isize;
                        _op4(
                            _input_ptr_di,
                            input_ptr,
                            in_stride,
                            &mut shuffle_weight[..],
                            0_isize,
                            &mut out_accum[..],
                            u as isize,
                            shuffle_output_mask,
                        );
                        h += kSkipHeightForNextIter;
                        u += 1;
                    }
                }
            }
            // Store output of layer 2.
            for j in 0..2 {
                _op5(
                    i as isize,
                    (j * out_stride * 2) as isize,
                    out_accum[j as usize],
                );
            }
            i += channel_step;
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn cnn_convolve_no_maxpool_padding_valid_layer2_avx2(
    input: *mut *const f32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    start_idx: i32,
    cstep: i32,
    channel_step: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `layer_config`, `output`) are valid for the region and alignment accessed by `cnn_convolve_no_maxpool_padding_valid_layer2_avx2`.
    cnn_convolve_no_maxpool_padding_valid_layer2_avx2_body(
        (channel_step, out_stride, in_stride, start_idx, cstep),
        |o| unsafe { (*layer_config.offset(o)).out_channels },
        |o, i| unsafe { *(*layer_config.offset(o)).bias.offset(i) },
        |o| unsafe { (*layer_config.offset(o)).in_channels },
        |o0, a1, a2, a3, a4| unsafe {
            prepare_weights_for_2x2_convolve_ref(
                (*layer_config.offset(0)).weights.offset(o0),
                a1,
                a2,
                a3,
                a4,
            )
        },
        |di0, o0, a1, a2, o2, a3, o3, a4| unsafe {
            perform_convolve_for_4hx2v_2x2_blocks(
                (*input.offset(di0)).offset(o0),
                a1,
                a2.as_mut_ptr().offset(o2),
                a3.as_mut_ptr().offset(o3),
                a4,
            )
        },
        |di0, o0, a1| unsafe { _mm256_storeu_ps((*output.offset(di0)).offset(o0), a1) },
    );
}

// AVX2 variant of av1_cnn_convolve_no_maxpool_padding_valid_c(), when
// filter_width and filter_height are equal to 2.
// As per the layer config set by av1_intra_mode_cnn_partition_cnn_config,
// the filter_width and filter_height are equal to 2 for layer >= 1. So
// convolution happens at 2x2 for layer >= 1.
#[inline]
#[target_feature(enable = "avx2")]
unsafe fn cnn_convolve_no_maxpool_padding_valid_2x2_avx2(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    start_idx: i32,
    cstep: i32,
    channel_step: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `layer_config`, `output`) are valid for the region and alignment accessed by `cnn_convolve_no_maxpool_padding_valid_2x2_avx2`.
    debug_assert!((*layer_config).filter_width == 2 && (*layer_config).filter_height == 2);
    debug_assert!((*layer_config).skip_width == 2 && (*layer_config).skip_height == 2);
    if in_width == 16 && in_height == 16 {
        // This case of in_width and in_height equal to 16 corresponds to layer 1.
        // The output size of this layer is 8x8.
        cnn_convolve_no_maxpool_padding_valid_layer1_avx2(
            input,
            in_stride,
            layer_config,
            output,
            out_stride,
            start_idx,
            cstep,
            channel_step,
        );
    } else if in_width == 8 && in_height == 8 {
        // This case of in_width and in_height equal to 8 corresponds to layer 2.
        // The output size of this layer is 4x4.
        cnn_convolve_no_maxpool_padding_valid_layer2_avx2(
            input,
            in_stride,
            layer_config,
            output,
            out_stride,
            start_idx,
            cstep,
            channel_step,
        );
    } else {
        // For layer equal to 3 and 4, the input is of size 4x4 and 2x2
        // respectively. Implementing SIMD for these cases might not be optimal,
        // which is why we call C path for layer >= 3.
        av1_cnn_convolve_no_maxpool_padding_valid_c(
            input,
            in_width,
            in_height,
            in_stride,
            layer_config,
            output,
            out_stride,
            start_idx,
            cstep,
            channel_step,
        );
    }
}

// AVX2 variant of av1_cnn_convolve_no_maxpool_padding_valid_c().
// As per the current encoder, av1_cnn_convolve function gets called for
// block size equal to 64x64. av1_cnn_convolve() uses layer config values
// set by av1_intra_mode_cnn_partition_cnn_config. The following are a few
// details related to each layer's config parameters.
// Layer_Number in_size out_size filter_wd filter_ht skip_wd skip_ht
//     0         64x64    16x16      5         5         4       4
//     1         16x16    8x8        2         2         2       2
//     2         8x8      4x4        2         2         2       2
//     3         4x4      2x2        2         2         2       2
//     4         2x2      1x1        2         2         2       2
// Here,
// filter_wd = filter_width and filter_ht = filter_height,
// skip_wd = skip_width and skip_ht = skip_height.
#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_cnn_convolve_no_maxpool_padding_valid_avx2(
    input: *mut *const f32,
    in_width: i32,
    in_height: i32,
    in_stride: i32,
    layer_config: *const CNN_LAYER_CONFIG,
    output: *mut *mut f32,
    out_stride: i32,
    start_idx: i32,
    cstep: i32,
    channel_step: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `layer_config`, `output`) are valid for the region and alignment accessed by `av1_cnn_convolve_no_maxpool_padding_valid_avx2`.
    if (*layer_config).filter_width == 5
        && (*layer_config).filter_height == 5
        && (*layer_config).skip_width == 4
        && (*layer_config).skip_height == 4
    {
        cnn_convolve_no_maxpool_padding_valid_5x5_avx2(
            input,
            in_width,
            in_height,
            in_stride,
            layer_config,
            output,
            out_stride,
            start_idx,
            cstep,
            channel_step,
        );
    } else if (*layer_config).filter_width == 2
        && (*layer_config).filter_height == 2
        && (*layer_config).skip_width == 2
        && (*layer_config).skip_height == 2
    {
        cnn_convolve_no_maxpool_padding_valid_2x2_avx2(
            input,
            in_width,
            in_height,
            in_stride,
            layer_config,
            output,
            out_stride,
            start_idx,
            cstep,
            channel_step,
        );
    } else {
        av1_cnn_convolve_no_maxpool_padding_valid_c(
            input,
            in_width,
            in_height,
            in_stride,
            layer_config,
            output,
            out_stride,
            start_idx,
            cstep,
            channel_step,
        );
    }
}
