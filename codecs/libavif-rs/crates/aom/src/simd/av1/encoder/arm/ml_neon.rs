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

// Translated by hand from upstream/aom/av1/encoder/arm/ml_neon.c (ADR 0056).
// Function names, helper structure and intrinsic sequences follow the
// original; only the AOM_ARCH_AARCH64 branches are retained. `vmlaq_f32` is a
// separate multiply and add in both languages (the original is built with
// -ffp-contract=off, ADR 0024; Rust never contracts), and each scalar `*` and
// `+` rounds on its own as in C. CLAMP_0 assigns its operand, as the C macro
// does. The hidden-layer buffers start zeroed (uninitialized in C; every
// element read is written first).
#![allow(unused_mut, clippy::all)]

use crate::av1::encoder::ml::av1_nn_output_prec_reduce;
use crate::av1::encoder::types::NN_CONFIG;
use crate::simd::av1__encoder__arm__txfm_neon::{array_mut, array_ref, load_f32x4};
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

// av1/encoder/ml.h
const NN_MAX_NODES_PER_LAYER: usize = 128;
const NN_MAX_HIDDEN_LAYERS: usize = 10;

trait F32Slot: Sized {
    fn write_f32(&mut self, v: f32);
}

impl F32Slot for f32 {
    #[inline(always)]
    fn write_f32(&mut self, v: f32) {
        *self = v;
    }
}

impl F32Slot for MaybeUninit<f32> {
    #[inline(always)]
    fn write_f32(&mut self, v: f32) {
        self.write(v);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn store_f32x4_slot<S: F32Slot>(dst: &mut [S; 4], v: float32x4_t) {
    dst[0].write_f32(vgetq_lane_f32::<0>(v));
    dst[1].write_f32(vgetq_lane_f32::<1>(v));
    dst[2].write_f32(vgetq_lane_f32::<2>(v));
    dst[3].write_f32(vgetq_lane_f32::<3>(v));
}

#[inline]
#[target_feature(enable = "neon")]
fn nn_activate8(out_h: &mut float32x4_t, out_l: &mut float32x4_t, zero: float32x4_t) {
    *out_h = vmaxq_f32(*out_h, zero);
    *out_l = vmaxq_f32(*out_l, zero);
}

#[inline]
#[target_feature(enable = "neon")]
fn nn_activate4(x: &mut float32x4_t, zero: float32x4_t) {
    *x = vmaxq_f32(*x, zero);
}

// #define CLAMP_0(x) (x = x > 0 ? x : 0)
macro_rules! clamp_0 {
    ($x:expr) => {{
        $x = if $x > 0.0 { $x } else { 0.0 };
        $x
    }};
}

#[inline]
#[target_feature(enable = "neon")]
fn nn_propagate_8to1(
    inputs: &[f32],
    weights: &[f32],
    bias: f32,
    output_layer: bool,
) -> f32 {
    let zero: float32x4_t = vdupq_n_f32(0.0);
    let mut vadd: float32x4_t = zero;
    let mut total: f32 = bias;

    let (in_chunks, _) = inputs.as_chunks::<8>();
    let (w_chunks, _) = weights[..inputs.len()].as_chunks::<8>();
    for (i8, w8) in in_chunks.iter().zip(w_chunks.iter()) {
        let inputs_h: float32x4_t = load_f32x4(array_ref(i8, 4));
        let inputs_l: float32x4_t = load_f32x4(array_ref(i8, 0));
        let weights_h: float32x4_t = load_f32x4(array_ref(w8, 4));
        let weights_l: float32x4_t = load_f32x4(array_ref(w8, 0));

        vadd = vmlaq_f32(vadd, inputs_h, weights_h);
        vadd = vmlaq_f32(vadd, inputs_l, weights_l);
    }
    total += vaddvq_f32(vadd);

    if !output_layer {
        clamp_0!(total);
    }
    total
}

#[inline]
#[target_feature(enable = "neon")]
fn nn_propagate_xto1(inputs: &[f32], weights: &[f32], bias: f32) -> f32 {
    let mut vadd: float32x4_t = vdupq_n_f32(0.0);
    let mut total: f32 = bias;

    let (in_chunks, in_rem) = inputs.as_chunks::<8>();
    let (w_chunks, w_rem) = weights[..inputs.len()].as_chunks::<8>();
    for (i8, w8) in in_chunks.iter().zip(w_chunks.iter()) {
        let inputs_h: float32x4_t = load_f32x4(array_ref(i8, 4));
        let inputs_l: float32x4_t = load_f32x4(array_ref(i8, 0));
        let weights_h: float32x4_t = load_f32x4(array_ref(w8, 4));
        let weights_l: float32x4_t = load_f32x4(array_ref(w8, 0));

        vadd = vmlaq_f32(vadd, inputs_h, weights_h);
        vadd = vmlaq_f32(vadd, inputs_l, weights_l);
    }

    total += vaddvq_f32(vadd);
    for (&w, &inp) in w_rem.iter().zip(in_rem.iter()) {
        total += w * inp;
    }

    clamp_0!(total)
}

#[inline]
#[target_feature(enable = "neon")]
fn nn_propagate_xsto1(inputs: &[f32], weights: &[f32], bias: f32) -> f32 {
    let mut total: f32 = bias;
    let (in4, in_rem) = inputs.split_first_chunk::<4>().unwrap();
    let (w4, w_rem) = weights[..inputs.len()].split_first_chunk::<4>().unwrap();
    let v_inputs: float32x4_t = load_f32x4(in4);
    let v_weights: float32x4_t = load_f32x4(w4);
    let vadd: float32x4_t = vmulq_f32(v_inputs, v_weights);
    total += vaddvq_f32(vadd);
    for (&w, &inp) in w_rem.iter().zip(in_rem.iter()) {
        total += w * inp;
    }

    clamp_0!(total)
}

#[inline]
#[target_feature(enable = "neon")]
fn nn_propagate_4to1(
    inputs: &[f32],
    weights: &[f32],
    bias: f32,
    output_layer: bool,
) -> f32 {
    let zero: float32x4_t = vdupq_n_f32(0.0);
    let mut vadd: float32x4_t = zero;
    let mut total: f32 = bias;

    let (in_chunks, _) = inputs.as_chunks::<4>();
    let (w_chunks, _) = weights[..inputs.len()].as_chunks::<4>();
    for (i4, w4) in in_chunks.iter().zip(w_chunks.iter()) {
        let v_inputs: float32x4_t = load_f32x4(i4);
        let v_weights: float32x4_t = load_f32x4(w4);
        vadd = vmlaq_f32(vadd, v_inputs, v_weights);
    }

    total += vaddvq_f32(vadd);

    if !output_layer {
        clamp_0!(total);
    }
    total
}

#[inline]
#[target_feature(enable = "neon")]
fn nn_propagate_4to4<S: F32Slot>(
    inputs: &[f32],
    weights: &[f32],
    layer_bias: &[f32; 4],
    output_nodes: &mut [S; 4],
    output_layer: bool,
) {
    let num_inputs = inputs.len();
    let mut outputs: float32x4_t = load_f32x4(layer_bias);
    let zero: float32x4_t = vdupq_n_f32(0.0);

    let (in_chunks, _) = inputs.as_chunks::<4>();
    let (w0, _) = weights[..num_inputs].as_chunks::<4>();
    let (w1, _) = weights[num_inputs..2 * num_inputs].as_chunks::<4>();
    let (w2, _) = weights[2 * num_inputs..3 * num_inputs].as_chunks::<4>();
    let (w3, _) = weights[3 * num_inputs..4 * num_inputs].as_chunks::<4>();
    let n = in_chunks.len();
    let w0 = &w0[..n];
    let w1 = &w1[..n];
    let w2 = &w2[..n];
    let w3 = &w3[..n];

    let mut mul0: [float32x4_t; 2] = [zero, zero];
    let mut mul1: [float32x4_t; 2] = [zero, zero];
    for idx in 0..n {
        let v_input: float32x4_t = load_f32x4(&in_chunks[idx]);
        mul0[0] = vmlaq_f32(mul0[0], load_f32x4(&w0[idx]), v_input);
        mul1[0] = vmlaq_f32(mul1[0], load_f32x4(&w1[idx]), v_input);
        mul0[1] = vmlaq_f32(mul0[1], load_f32x4(&w2[idx]), v_input);
        mul1[1] = vmlaq_f32(mul1[1], load_f32x4(&w3[idx]), v_input);
    }
    mul0[0] = vpaddq_f32(mul0[0], mul1[0]);
    mul0[1] = vpaddq_f32(mul0[1], mul1[1]);
    let hh: float32x4_t = vpaddq_f32(mul0[0], mul0[1]);

    outputs = vaddq_f32(outputs, hh);
    if !output_layer {
        nn_activate4(&mut outputs, zero);
    }
    store_f32x4_slot(output_nodes, outputs);
}

#[inline]
#[target_feature(enable = "neon")]
fn nn_propagate_4to8<S: F32Slot>(
    inputs: &[f32],
    weights: &[f32],
    layer_bias: &[f32; 8],
    output_nodes: &mut [S; 8],
    output_layer: bool,
) {
    let num_inputs = inputs.len();
    let mut out_h: float32x4_t = load_f32x4(array_ref(layer_bias, 4));
    let mut out_l: float32x4_t = load_f32x4(array_ref(layer_bias, 0));
    let zero: float32x4_t = vdupq_n_f32(0.0);
    let mut mul0: [float32x4_t; 4] = [zero, zero, zero, zero];
    let mut mul1: [float32x4_t; 4] = [zero, zero, zero, zero];

    let (in_chunks, _) = inputs.as_chunks::<4>();
    let n = in_chunks.len();
    let w0 = &weights[..num_inputs].as_chunks::<4>().0[..n];
    let w1 = &weights[num_inputs..2 * num_inputs].as_chunks::<4>().0[..n];
    let w2 = &weights[2 * num_inputs..3 * num_inputs].as_chunks::<4>().0[..n];
    let w3 = &weights[3 * num_inputs..4 * num_inputs].as_chunks::<4>().0[..n];
    let w4 = &weights[4 * num_inputs..5 * num_inputs].as_chunks::<4>().0[..n];
    let w5 = &weights[5 * num_inputs..6 * num_inputs].as_chunks::<4>().0[..n];
    let w6 = &weights[6 * num_inputs..7 * num_inputs].as_chunks::<4>().0[..n];
    let w7 = &weights[7 * num_inputs..8 * num_inputs].as_chunks::<4>().0[..n];

    for idx in 0..n {
        let v_input: float32x4_t = load_f32x4(&in_chunks[idx]);
        mul0[0] = vmlaq_f32(mul0[0], v_input, load_f32x4(&w0[idx]));
        mul1[0] = vmlaq_f32(mul1[0], v_input, load_f32x4(&w1[idx]));
        mul0[1] = vmlaq_f32(mul0[1], v_input, load_f32x4(&w2[idx]));
        mul1[1] = vmlaq_f32(mul1[1], v_input, load_f32x4(&w3[idx]));
        mul0[2] = vmlaq_f32(mul0[2], v_input, load_f32x4(&w4[idx]));
        mul1[2] = vmlaq_f32(mul1[2], v_input, load_f32x4(&w5[idx]));
        mul0[3] = vmlaq_f32(mul0[3], v_input, load_f32x4(&w6[idx]));
        mul1[3] = vmlaq_f32(mul1[3], v_input, load_f32x4(&w7[idx]));
    }
    for i in 0..4 {
        mul0[i] = vpaddq_f32(mul0[i], mul1[i]);
    }
    let hh0: float32x4_t = vpaddq_f32(mul0[0], mul0[1]);
    let hh1: float32x4_t = vpaddq_f32(mul0[2], mul0[3]);

    out_h = vaddq_f32(out_h, hh1);
    out_l = vaddq_f32(out_l, hh0);

    if !output_layer {
        nn_activate8(&mut out_h, &mut out_l, zero);
    }
    store_f32x4_slot(array_mut(output_nodes, 4), out_h);
    store_f32x4_slot(array_mut(output_nodes, 0), out_l);
}

#[inline]
#[target_feature(enable = "neon")]
fn nn_propagate_8to4<S: F32Slot>(
    inputs: &[f32],
    weights: &[f32],
    layer_bias: &[f32; 4],
    output_nodes: &mut [S; 4],
    output_layer: bool,
) {
    let num_inputs = inputs.len();
    let mut outputs: float32x4_t = load_f32x4(layer_bias);
    let zero: float32x4_t = vdupq_n_f32(0.0);
    let mut add: [float32x4_t; 4] = [zero, zero, zero, zero];

    let (in_chunks, _) = inputs.as_chunks::<8>();
    let n = in_chunks.len();
    let w0 = &weights[..num_inputs].as_chunks::<8>().0[..n];
    let w1 = &weights[num_inputs..2 * num_inputs].as_chunks::<8>().0[..n];
    let w2 = &weights[2 * num_inputs..3 * num_inputs].as_chunks::<8>().0[..n];
    let w3 = &weights[3 * num_inputs..4 * num_inputs].as_chunks::<8>().0[..n];

    for idx in 0..n {
        let i8 = &in_chunks[idx];
        let inputs_l: float32x4_t = load_f32x4(array_ref(i8, 0));
        let inputs_h: float32x4_t = load_f32x4(array_ref(i8, 4));
        add[0] = vmlaq_f32(add[0], inputs_l, load_f32x4(array_ref(&w0[idx], 0)));
        add[0] = vmlaq_f32(add[0], inputs_h, load_f32x4(array_ref(&w0[idx], 4)));
        add[1] = vmlaq_f32(add[1], inputs_l, load_f32x4(array_ref(&w1[idx], 0)));
        add[1] = vmlaq_f32(add[1], inputs_h, load_f32x4(array_ref(&w1[idx], 4)));
        add[2] = vmlaq_f32(add[2], inputs_l, load_f32x4(array_ref(&w2[idx], 0)));
        add[2] = vmlaq_f32(add[2], inputs_h, load_f32x4(array_ref(&w2[idx], 4)));
        add[3] = vmlaq_f32(add[3], inputs_l, load_f32x4(array_ref(&w3[idx], 0)));
        add[3] = vmlaq_f32(add[3], inputs_h, load_f32x4(array_ref(&w3[idx], 4)));
    }
    let hadd_h: float32x4_t = vpaddq_f32(add[2], add[3]);
    let hadd_l: float32x4_t = vpaddq_f32(add[0], add[1]);
    let haddhadd: float32x4_t = vpaddq_f32(hadd_l, hadd_h);

    outputs = vaddq_f32(outputs, haddhadd);
    if !output_layer {
        nn_activate4(&mut outputs, zero);
    }
    store_f32x4_slot(output_nodes, outputs);
}

#[inline]
#[target_feature(enable = "neon")]
fn nn_propagate_layer<S: F32Slot>(
    inputs: &[f32],
    layer_weights: &[f32],
    layer_bias: &[f32],
    output_nodes: &mut [S],
    output_layer: bool,
) {
    let num_inputs = inputs.len();
    let num_outputs = output_nodes.len();

    if num_inputs % 4 == 0 && num_outputs % 8 == 0 {
        let (bias_chunks, _) = layer_bias.as_chunks::<8>();
        let (out_chunks, _) = output_nodes.as_chunks_mut::<8>();
        for (idx, (b8, o8)) in bias_chunks.iter().zip(out_chunks.iter_mut()).enumerate() {
            nn_propagate_4to8(
                inputs,
                &layer_weights[idx * 8 * num_inputs..],
                b8,
                o8,
                output_layer,
            );
        }
    } else if num_inputs % 8 == 0 && num_outputs % 4 == 0 {
        let (bias_chunks, _) = layer_bias.as_chunks::<4>();
        let (out_chunks, _) = output_nodes.as_chunks_mut::<4>();
        for (idx, (b4, o4)) in bias_chunks.iter().zip(out_chunks.iter_mut()).enumerate() {
            nn_propagate_8to4(
                inputs,
                &layer_weights[idx * 4 * num_inputs..],
                b4,
                o4,
                output_layer,
            );
        }
    } else if num_inputs % 4 == 0 && num_outputs % 4 == 0 {
        let (bias_chunks, _) = layer_bias.as_chunks::<4>();
        let (out_chunks, _) = output_nodes.as_chunks_mut::<4>();
        for (idx, (b4, o4)) in bias_chunks.iter().zip(out_chunks.iter_mut()).enumerate() {
            nn_propagate_4to4(
                inputs,
                &layer_weights[idx * 4 * num_inputs..],
                b4,
                o4,
                output_layer,
            );
        }
    } else if num_inputs % 8 == 0 {
        for out in 0..num_outputs {
            output_nodes[out].write_f32(nn_propagate_8to1(
                inputs,
                &layer_weights[out * num_inputs..],
                layer_bias[out],
                output_layer,
            ));
        }
    } else if num_inputs % 4 == 0 {
        for out in 0..num_outputs {
            output_nodes[out].write_f32(nn_propagate_4to1(
                inputs,
                &layer_weights[out * num_inputs..],
                layer_bias[out],
                output_layer,
            ));
        }
    } else if num_inputs > 8 {
        for out in 0..num_outputs {
            output_nodes[out].write_f32(nn_propagate_xto1(
                inputs,
                &layer_weights[out * num_inputs..],
                layer_bias[out],
            ));
        }
    } else if num_inputs >= 4 {
        for out in 0..num_outputs {
            output_nodes[out].write_f32(nn_propagate_xsto1(
                inputs,
                &layer_weights[out * num_inputs..],
                layer_bias[out],
            ));
        }
    } else {
        for node in 0..num_outputs {
            let mut val: f32 = layer_bias[node];
            let w_row = &layer_weights[node * num_inputs..(node + 1) * num_inputs];
            for (&w, &inp) in w_row.iter().zip(inputs.iter()) {
                val += w * inp;
            }
            // ReLU as activation function.
            val = if val > 0.0f32 { val } else { 0.0f32 };
            output_nodes[node].write_f32(val);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn nn_predict_layers_slice(
    input_nodes: &[f32],
    weights: &[&[f32]],
    biases: &[&[f32]],
    output: &mut [MaybeUninit<f32>],
) {
    let num_hidden = weights.len() - 1;
    let mut buf = [[0.0f32; NN_MAX_NODES_PER_LAYER]; 2];
    let mut buf_index: usize = 0;
    let mut num_inputs: usize = input_nodes.len();

    for layer in 0..=num_hidden {
        let output_layer = layer == num_hidden;
        let num_outputs = biases[layer].len();
        let [b0, b1] = &mut buf;
        let (in_buf, out_buf): (&[f32], &mut [f32]) = if buf_index == 0 {
            (&b1[..], &mut b0[..])
        } else {
            (&b0[..], &mut b1[..])
        };
        let inputs = if layer == 0 {
            input_nodes
        } else {
            &in_buf[..num_inputs]
        };
        if output_layer {
            nn_propagate_layer(inputs, weights[layer], biases[layer], output, true);
        } else {
            nn_propagate_layer(
                inputs,
                weights[layer],
                biases[layer],
                &mut out_buf[..num_outputs],
                false,
            );
        }
        num_inputs = num_outputs;
        buf_index = 1 - buf_index;
    }
}

// Calculate prediction based on the given input features and neural net config.
// Assume there are no more than NN_MAX_NODES_PER_LAYER nodes in each hidden
// layer.
// SAFETY: caller guarantees `nn_config` points to a valid `NN_CONFIG` with
// `num_hidden_layers <= 10`, every hidden layer width `<= NN_MAX_NODES_PER_LAYER`,
// non-null `weights[l]` and `bias[l]` covering the layer dimensions for
// `0..=num_hidden_layers`, `input_nodes` pointing to `num_inputs` readable `f32`
// values, and `output` pointing to `num_outputs` writable (possibly
// uninitialized) `f32` values not aliasing `input_nodes`, `weights`, or `bias`.
pub unsafe extern "C-unwind" fn av1_nn_predict_neon(
    input_nodes: *const f32,
    nn_config: *const NN_CONFIG,
    reduce_prec: i32,
    output: *mut f32,
) {
    let cfg = &*nn_config;
    let num_hidden = cfg.num_hidden_layers as usize;
    let mut weights: [&[f32]; NN_MAX_HIDDEN_LAYERS + 1] = [&[]; NN_MAX_HIDDEN_LAYERS + 1];
    let mut biases: [&[f32]; NN_MAX_HIDDEN_LAYERS + 1] = [&[]; NN_MAX_HIDDEN_LAYERS + 1];
    let mut n_in = cfg.num_inputs as usize;
    for l in 0..=num_hidden {
        let n_out = if l == num_hidden { cfg.num_outputs } else { cfg.num_hidden_nodes[l] } as usize;
        weights[l] = core::slice::from_raw_parts(cfg.weights[l], n_out * n_in);
        biases[l] = core::slice::from_raw_parts(cfg.bias[l], n_out);
        n_in = n_out;
    }
    let inputs = core::slice::from_raw_parts(input_nodes, cfg.num_inputs as usize);
    let out = core::slice::from_raw_parts_mut(output.cast::<MaybeUninit<f32>>(), cfg.num_outputs as usize);
    nn_predict_layers_slice(inputs, &weights[..=num_hidden], &biases[..=num_hidden], out);
    if reduce_prec != 0 {
        av1_nn_output_prec_reduce(output, cfg.num_outputs);
    }
}
