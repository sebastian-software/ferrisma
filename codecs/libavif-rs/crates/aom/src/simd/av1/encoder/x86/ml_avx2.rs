/*
 * Copyright (c) 2023, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated from upstream/aom/av1/encoder/x86/ml_avx2.c (ADR 0056, ADR 0058).
// Upstream compiles it with -mavx2. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
// Each `_mm*_mul_ps` and `_mm*_add_ps` and each scalar `*` and `+` is a
// separate rounding, as in the original built with -ffp-contract=off
// (ADR 0024); `float` literals stay single precision.
// The statement macro CALC_OUTPUT_FOR_2ROWS was expanded with the C
// preprocessor before printing; AOMMAX(bias_val, 0) is written out.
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

use crate::av1::encoder::ml::av1_nn_output_prec_reduce;
use crate::av1::encoder::types::NN_CONFIG;
use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use crate::simd::av1__encoder__x86__ml_sse3::{
    av1_nn_propagate_4to1_sse3, av1_nn_propagate_4to4_sse3, av1_nn_propagate_4to8_sse3,
};
use core::arch::x86_64::*;

// av1/encoder/ml.h
const NN_MAX_NODES_PER_LAYER: i32 = 128;

#[inline]
#[target_feature(enable = "avx2")]
fn nn_propagate_8to1_body(
    (num_inputs_to_process, tot_num_inputs, num_outputs, is_clip_required): (i32, i32, i32, i32),
    _op0: impl Fn(isize) -> f32,
    _op1: impl Fn(isize) -> __m256,
    _op2: impl Fn(isize) -> __m256,
    mut _op3: impl FnMut(isize, f32),
) {
    // Process one output row at a time.
    for out in 0..num_outputs {
        let mut in_result: __m256 = _mm256_setzero_ps();
        let mut bias_val: f32 = _op0(out as isize);
        for in_ in (0..num_inputs_to_process).step_by(8) {
            let inputs256: __m256 = _op1(in_ as isize);
            let weight_idx: i32 = in_ + out * tot_num_inputs;
            let weight0: __m256 = _op2(weight_idx as isize);
            let mul0: __m256 = _mm256_mul_ps(inputs256, weight0);
            in_result = _mm256_add_ps(in_result, mul0);
        }
        let low_128: __m128 = _mm256_castps256_ps128(in_result);
        let high_128: __m128 = _mm256_extractf128_ps::<1>(in_result);
        let sum_par_0: __m128 = _mm_add_ps(low_128, high_128);
        let sum_par_1: __m128 = _mm_hadd_ps(sum_par_0, sum_par_0);
        let sum_tot: __m128 = _mm_add_ps(_mm_shuffle_ps::<0x99>(sum_par_1, sum_par_1), sum_par_1);
        bias_val += _mm_cvtss_f32(sum_tot);
        if is_clip_required != 0 {
            bias_val = if bias_val > 0 as f32 {
                bias_val
            } else {
                0 as f32
            };
        }
        _op3(out as isize, bias_val);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn nn_propagate_8to4_body(
    (num_inputs_to_process, tot_num_inputs, num_outputs, is_clip_required): (i32, i32, i32, i32),
    _op0: impl Fn(isize) -> __m128,
    _op1: impl Fn(isize) -> __m256,
    _op2: impl Fn(isize) -> __m256,
    mut _op3: impl FnMut(isize, __m128),
) {
    let mut hadd: [__m256; 2] = [_mm256_setzero_ps(); 2];
    for out in (0..num_outputs).step_by(4) {
        let mut bias_reg: __m128 = _op0(out as isize);
        let mut in_result: __m128 = _mm_setzero_ps();
        for in_ in (0..num_inputs_to_process).step_by(8) {
            let inputs256: __m256 = _op1(in_ as isize);
            let weight_idx: i32 = in_ + out * tot_num_inputs;
            // Process two output row at a time.
            for i in 0..2 {
                let index: i32 = weight_idx + 2 * i * tot_num_inputs;
                let weight0: __m256 = _op2(index as isize);
                let weight1: __m256 = _op2((index + tot_num_inputs) as isize);
                let mul0: __m256 = _mm256_mul_ps(inputs256, weight0);
                let mul1: __m256 = _mm256_mul_ps(inputs256, weight1);
                hadd[i as usize] = _mm256_hadd_ps(mul0, mul1);
            }
            let sum_par: __m256 = _mm256_hadd_ps(hadd[0], hadd[1]);
            let low_128: __m128 = _mm256_castps256_ps128(sum_par);
            let high_128: __m128 = _mm256_extractf128_ps::<1>(sum_par);
            let result: __m128 = _mm_add_ps(low_128, high_128);
            in_result = _mm_add_ps(in_result, result);
        }
        in_result = _mm_add_ps(in_result, bias_reg);
        if is_clip_required != 0 {
            in_result = _mm_max_ps(in_result, _mm_setzero_ps());
        }
        _op3(out as isize, in_result);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn nn_propagate_8to8_body(
    (num_inputs_to_process, tot_num_inputs, num_outputs, is_clip_required): (i32, i32, i32, i32),
    _op0: impl Fn(isize) -> __m256,
    _op1: impl Fn(isize) -> __m256,
    _op2: impl Fn(isize) -> __m256,
    mut _op3: impl FnMut(isize, __m256),
) {
    let mut hadd: [__m256; 4] = [_mm256_setzero_ps(); 4];
    for out in (0..num_outputs).step_by(8) {
        let mut bias_reg: __m256 = _op0(out as isize);
        let mut in_result: __m256 = _mm256_setzero_ps();
        for in_ in (0..num_inputs_to_process).step_by(8) {
            let inputs256: __m256 = _op1(in_ as isize);
            let weight_idx: i32 = in_ + out * tot_num_inputs;
            // Process two output rows at a time.
            for i in 0..4 {
                let index: i32 = weight_idx + 2 * i * tot_num_inputs;
                let weight0: __m256 = _op2(index as isize);
                let weight1: __m256 = _op2((index + tot_num_inputs) as isize);
                let mul0: __m256 = _mm256_mul_ps(inputs256, weight0);
                let mul1: __m256 = _mm256_mul_ps(inputs256, weight1);
                hadd[i as usize] = _mm256_hadd_ps(mul0, mul1);
            }
            let hh0: __m256 = _mm256_hadd_ps(hadd[0], hadd[1]);
            let hh1: __m256 = _mm256_hadd_ps(hadd[2], hadd[3]);
            let mut ht_0: __m256 = _mm256_permute2f128_ps::<0x20>(hh0, hh1);
            let mut ht_1: __m256 = _mm256_permute2f128_ps::<0x31>(hh0, hh1);
            let mut result: __m256 = _mm256_add_ps(ht_0, ht_1);
            in_result = _mm256_add_ps(in_result, result);
        }
        in_result = _mm256_add_ps(in_result, bias_reg);
        if is_clip_required != 0 {
            in_result = _mm256_max_ps(in_result, _mm256_setzero_ps());
        }
        _op3(out as isize, in_result);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn nn_propagate_input_multiple_of_8_body(
    (num_inputs_to_process, tot_num_inputs, is_output_layer, num_outputs): (i32, i32, bool, i32),
    _op0: impl Fn(isize) -> __m256,
    _op1: impl Fn(isize) -> __m256,
    _op2: impl Fn(isize) -> __m256,
    _op3: impl Fn(isize, __m256),
    _op4: impl Fn(isize) -> __m128,
    _op5: impl Fn(isize, __m128),
    _op6: impl Fn(isize) -> f32,
    _op7: impl Fn(isize, f32),
) {
    // The saturation of output is considered for hidden layer which is not equal
    // to final hidden layer.
    let is_clip_required: i32 =
        (!is_output_layer && num_inputs_to_process == tot_num_inputs) as i32;
    if num_outputs % 8 == 0 {
        nn_propagate_8to8_body(
            (
                num_inputs_to_process,
                tot_num_inputs,
                num_outputs,
                is_clip_required,
            ),
            &_op0,
            &_op1,
            &_op2,
            &_op3,
        );
    } else if num_outputs % 4 == 0 {
        nn_propagate_8to4_body(
            (
                num_inputs_to_process,
                tot_num_inputs,
                num_outputs,
                is_clip_required,
            ),
            &_op4,
            &_op1,
            &_op2,
            &_op5,
        );
    } else {
        nn_propagate_8to1_body(
            (
                num_inputs_to_process,
                tot_num_inputs,
                num_outputs,
                is_clip_required,
            ),
            &_op6,
            &_op1,
            &_op2,
            &_op7,
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_nn_predict_avx2_body<
    _F0: Fn(usize, isize) -> __m256,
    _F1: Fn(usize, isize) -> __m128,
    _F2: Fn((bool, isize), __m128),
    _F3: Fn(usize, isize, __m256),
    _F4: Fn(usize, isize, __m128),
    _F5: Fn((bool, isize), f32),
>(
    (_op2, nn_config): (_F0, &NN_CONFIG),
    (_op13, reduce_prec): (_F1, i32),
    _op0: impl Fn(usize, isize) -> __m256,
    _op5: impl Fn(usize, isize) -> __m128,
    _op8: impl Fn(usize, isize) -> f32,
    (_op14, _op3): (_F2, _F3),
    (_op6, _op16): (_F4, _F5),
    _op9: impl Fn(usize, isize, f32),
    _op1: impl Fn((u8, isize)) -> __m256,
    _op11: impl Fn((u8, isize), usize) -> __m128,
    _op12: impl Fn((u8, isize)) -> __m128,
    _op15: impl Fn((u8, isize), usize) -> __m128,
    _op17: impl Fn((u8, isize)) -> __m128,
    _op18: impl Fn(usize, isize) -> __m128,
    _op19: impl Fn(isize, i32),
) {
    let mut input_nodes: (u8, isize) = (0, 0);
    let mut buf_index: i32 = 0;
    let mut num_inputs: i32 = nn_config.num_inputs;
    debug_assert!(num_inputs > 0 && num_inputs <= NN_MAX_NODES_PER_LAYER);
    for layer in 0..=nn_config.num_hidden_layers {
        let _layer_weights_si: usize = layer as usize;
        let mut layer_weights: isize = 0_isize;
        let _layer_bias_si: usize = layer as usize;
        let mut layer_bias: isize = 0_isize;
        let mut is_output_layer: bool = layer == nn_config.num_hidden_layers;
        let mut output_nodes: (bool, isize) = if is_output_layer {
            (false, 0_isize)
        } else {
            (
                true,
                (buf_index as isize) * (((NN_MAX_NODES_PER_LAYER) as usize) as isize),
            )
        };
        let num_outputs: i32 = if is_output_layer {
            nn_config.num_outputs
        } else {
            nn_config.num_hidden_nodes[layer as usize]
        };
        debug_assert!(num_outputs > 0 && num_outputs <= NN_MAX_NODES_PER_LAYER);
        // Process input multiple of 8 using AVX2 intrinsic.
        if num_inputs % 8 == 0 {
            nn_propagate_input_multiple_of_8_body(
                (
                    num_inputs,
                    num_inputs,
                    is_output_layer as i32 != 0,
                    num_outputs,
                ),
                |o| _op0(_layer_bias_si, (layer_bias) + o),
                |o| {
                    let _p = input_nodes;
                    _op1((_p.0, _p.1 + o))
                },
                |o| _op2(_layer_weights_si, (layer_weights) + o),
                |o, v| {
                    if output_nodes.0 {
                        _op3(1, (output_nodes.1) + o, v)
                    } else {
                        _op3(0, (output_nodes.1) + o, v)
                    }
                },
                |o| _op5(_layer_bias_si, (layer_bias) + o),
                |o, v| {
                    if output_nodes.0 {
                        _op6(1, (output_nodes.1) + o, v)
                    } else {
                        _op6(0, (output_nodes.1) + o, v)
                    }
                },
                |o| _op8(_layer_bias_si, (layer_bias) + o),
                |o, v| {
                    if output_nodes.0 {
                        _op9(1, (output_nodes.1) + o, v)
                    } else {
                        _op9(0, (output_nodes.1) + o, v)
                    }
                },
            );
        } else {
            // When number of inputs is not multiple of 8, use hybrid approach of AVX2
            // and SSE3 based on the need.
            let in_mul_8: i32 = num_inputs / 8;
            let num_inputs_to_process: i32 = in_mul_8 * 8;
            let mut bias_is_considered: i32 = 0;
            if in_mul_8 != 0 {
                nn_propagate_input_multiple_of_8_body(
                    (
                        num_inputs_to_process,
                        num_inputs,
                        is_output_layer as i32 != 0,
                        num_outputs,
                    ),
                    |o| _op0(_layer_bias_si, (layer_bias) + o),
                    |o| {
                        let _p = input_nodes;
                        _op1((_p.0, _p.1 + o))
                    },
                    |o| _op2(_layer_weights_si, (layer_weights) + o),
                    |o, v| {
                        if output_nodes.0 {
                            _op3(1, (output_nodes.1) + o, v)
                        } else {
                            _op3(0, (output_nodes.1) + o, v)
                        }
                    },
                    |o| _op5(_layer_bias_si, (layer_bias) + o),
                    |o, v| {
                        if output_nodes.0 {
                            _op6(1, (output_nodes.1) + o, v)
                        } else {
                            _op6(0, (output_nodes.1) + o, v)
                        }
                    },
                    |o| _op8(_layer_bias_si, (layer_bias) + o),
                    |o, v| {
                        if output_nodes.0 {
                            _op9(1, (output_nodes.1) + o, v)
                        } else {
                            _op9(0, (output_nodes.1) + o, v)
                        }
                    },
                );
                bias_is_considered = 1;
            }
            let mut out_temp: (u8, isize) = if bias_is_considered != 0 {
                let _p = output_nodes;
                (if _p.0 { 1_u8 } else { 0_u8 }, _p.1)
            } else {
                (2_u8, layer_bias)
            };
            let input_remaining: i32 = num_inputs % 8;
            if input_remaining % 4 == 0 && num_outputs % 8 == 0 {
                for out in (0..num_outputs).step_by(8) {
                    let mut out_h: __m128 = _op11(
                        {
                            let _p = out_temp;
                            (_p.0, _p.1 + ((out + 4) as isize))
                        },
                        _layer_bias_si,
                    );
                    let mut out_l: __m128 = _op11(
                        {
                            let _p = out_temp;
                            (_p.0, _p.1 + (out as isize))
                        },
                        _layer_bias_si,
                    );
                    for in_ in (in_mul_8 * 8..num_inputs).step_by(4) {
                        crate::simd::av1__encoder__x86__ml_sse3::av1_nn_propagate_4to8_sse3_body(
                            (&mut out_h, &mut out_l, num_inputs),
                            |o| {
                                let _p = {
                                    let _p = input_nodes;
                                    (_p.0, _p.1 + (in_ as isize))
                                };
                                _op12((_p.0, _p.1 + o))
                            },
                            |o| {
                                _op13(
                                    _layer_weights_si,
                                    (layer_weights + ((out * num_inputs + in_) as isize)) + o,
                                )
                            },
                        );
                    }
                    if !is_output_layer {
                        let zero: __m128 = _mm_setzero_ps();
                        out_h = _mm_max_ps(out_h, zero);
                        out_l = _mm_max_ps(out_l, zero);
                    }
                    _op14(
                        {
                            let _p = output_nodes;
                            (_p.0, _p.1 + ((out + 4) as isize))
                        },
                        out_h,
                    );
                    _op14(
                        {
                            let _p = output_nodes;
                            (_p.0, _p.1 + (out as isize))
                        },
                        out_l,
                    );
                }
            } else if input_remaining % 4 == 0 && num_outputs % 4 == 0 {
                for out in (0..num_outputs).step_by(4) {
                    let mut outputs: __m128 = _op11(
                        {
                            let _p = out_temp;
                            (_p.0, _p.1 + (out as isize))
                        },
                        _layer_bias_si,
                    );
                    for in_ in (in_mul_8 * 8..num_inputs).step_by(4) {
                        crate::simd::av1__encoder__x86__ml_sse3::av1_nn_propagate_4to4_sse3_body(
                            (&mut outputs, num_inputs),
                            |o| {
                                let _p = {
                                    let _p = input_nodes;
                                    (_p.0, _p.1 + (in_ as isize))
                                };
                                _op12((_p.0, _p.1 + o))
                            },
                            |o| {
                                _op13(
                                    _layer_weights_si,
                                    (layer_weights + ((out * num_inputs + in_) as isize)) + o,
                                )
                            },
                        );
                    }
                    if !is_output_layer {
                        outputs = _mm_max_ps(outputs, _mm_setzero_ps());
                    }
                    _op14(
                        {
                            let _p = output_nodes;
                            (_p.0, _p.1 + (out as isize))
                        },
                        outputs,
                    );
                }
            } else if input_remaining % 4 == 0 {
                for out in 0..num_outputs {
                    let mut outputs: __m128 = _op15(
                        {
                            let _p = out_temp;
                            (_p.0, _p.1 + (out as isize))
                        },
                        _layer_bias_si,
                    );
                    for in_ in (in_mul_8 * 8..num_inputs).step_by(4) {
                        crate::simd::av1__encoder__x86__ml_sse3::av1_nn_propagate_4to1_sse3_body(
                            &mut outputs,
                            |o| {
                                let _p = {
                                    let _p = input_nodes;
                                    (_p.0, _p.1 + (in_ as isize))
                                };
                                _op12((_p.0, _p.1 + o))
                            },
                            |o| {
                                _op13(
                                    _layer_weights_si,
                                    (layer_weights + ((out * num_inputs + in_) as isize)) + o,
                                )
                            },
                        );
                    }
                    if !is_output_layer {
                        outputs = _mm_max_ps(outputs, _mm_setzero_ps());
                    }
                    _op16(
                        {
                            let _p = output_nodes;
                            (_p.0, _p.1 + (out as isize))
                        },
                        _mm_cvtss_f32(outputs),
                    );
                }
            } else {
                // Use SSE instructions for scalar operations to avoid the latency
                // of swapping between SIMD and FPU modes.
                for out in 0..num_outputs {
                    let mut outputs: __m128 = _op15(
                        {
                            let _p = out_temp;
                            (_p.0, _p.1 + (out as isize))
                        },
                        _layer_bias_si,
                    );
                    for in_node in in_mul_8 * 8..num_inputs {
                        let mut input: __m128 = _op17({
                            let _p = input_nodes;
                            (_p.0, _p.1 + (in_node as isize))
                        });
                        let mut weight: __m128 = _op18(
                            _layer_weights_si,
                            layer_weights + ((num_inputs * out + in_node) as isize),
                        );
                        outputs = _mm_add_ps(outputs, _mm_mul_ps(input, weight));
                    }
                    if !is_output_layer {
                        outputs = _mm_max_ps(outputs, _mm_setzero_ps());
                    }
                    _op16(
                        {
                            let _p = output_nodes;
                            (_p.0, _p.1 + (out as isize))
                        },
                        _mm_cvtss_f32(outputs),
                    );
                }
            }
        }
        // Before processing the next layer, treat the output of current layer as
        // input to next layer.
        input_nodes = {
            let _p = output_nodes;
            (if _p.0 { 2_u8 } else { 1_u8 }, _p.1)
        };
        num_inputs = num_outputs;
        buf_index = 1 - buf_index;
    }
    if reduce_prec != 0 {
        _op19(0_isize, nn_config.num_outputs);
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_nn_predict_avx2(
    mut input_nodes: *const f32,
    nn_config: *const NN_CONFIG,
    reduce_prec: i32,
    output: *mut f32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input_nodes`, `nn_config`, `output`) are valid for the region and alignment accessed by `av1_nn_predict_avx2`.
    let mut buf = [[0.0; (NN_MAX_NODES_PER_LAYER) as usize]; 2];
    let _p_buf = buf.as_mut_ptr() as *mut f32;
    let _s0 = |(t, o): (u8, isize), si: usize| unsafe {
        match t {
            0 => output.offset(o) as *const f32,
            1 => _p_buf.offset(o) as *const f32,
            _ => (*nn_config.offset(0)).bias[si].offset(o) as *const f32,
        }
    };
    let _s1 = |(t, o): (u8, isize)| unsafe {
        [input_nodes, output as *const f32, _p_buf as *const f32][t as usize].offset(o)
    };
    av1_nn_predict_avx2_body(
        (_rdu_tab(&raw const (*nn_config).weights), &*nn_config),
        (_rdu_tab(&raw const (*nn_config).weights), reduce_prec),
        _rdu_tab(&raw const (*nn_config).bias),
        _rdu_tab(&raw const (*nn_config).bias),
        _rd_tab(&raw const (*nn_config).bias),
        (_wru_sel([output, _p_buf]), _wru_n([output, _p_buf])),
        (_wru_n([output, _p_buf]), _w_sel([output, _p_buf])),
        _wr_n([output, _p_buf]),
        _rdu_sel3([input_nodes, output.cast_const(), _p_buf.cast_const()]),
        |p0, si0| unsafe { _mm_loadu_ps(_s0(p0, si0)) },
        _rdu_sel3([input_nodes, output.cast_const(), _p_buf.cast_const()]),
        |p0, si0| unsafe { _mm_load1_ps(_s0(p0, si0)) },
        |p0| unsafe { _mm_load1_ps(_s1(p0)) },
        |si0, o0| unsafe { _mm_load1_ps((*nn_config.offset(0)).weights[si0].offset(o0)) },
        |o0, a1| unsafe { av1_nn_output_prec_reduce(output.offset(o0), a1) },
    );
}
