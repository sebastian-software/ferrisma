/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/ml.c.

use core::mem::MaybeUninit;

use crate::av1::encoder::types::*;
use crate::platform::c_assert;

#[forbid(unsafe_code)]
mod safe {
    use core::mem::MaybeUninit;

    use crate::aom_dsp::mathutils::approx_exp;

    pub(super) struct Layer<'a> {
        pub(super) weights: &'a [f32],
        pub(super) bias: &'a [f32],
        pub(super) num_outputs: usize,
    }

    #[inline]
    fn reduce_prec_val(v: f32) -> f32 {
        const PREC_BITS: i32 = 9;
        const PREC: i32 = 1 << PREC_BITS;
        const INV_PREC: f32 = (1.0f64 / PREC as f64) as f32;
        ((v * PREC as f32) as f64 + 0.5f64) as i32 as f32 * INV_PREC
    }

    pub(super) fn nn_output_prec_reduce(output: &mut [f32]) {
        for v in output.iter_mut() {
            *v = reduce_prec_val(*v);
        }
    }

    pub(super) fn nn_predict(
        input: &[f32],
        hidden_layers: &[Layer<'_>],
        output_layer: &Layer<'_>,
        reduce_prec: bool,
        output: &mut [MaybeUninit<f32>],
    ) {
        let mut buf: [[f32; 128]; 2] = [[0.0; 128]; 2];
        let mut buf_index: usize = 0;
        let mut num_input_nodes = input.len();
        let mut using_input = true;

        for layer in hidden_layers {
            let num_out = layer.num_outputs;
            let (prev_buf, next_buf) = if buf_index == 0 {
                let (b0, b1) = buf.split_at_mut(1);
                (&b1[0][..num_input_nodes], &mut b0[0][..num_out])
            } else {
                let (b0, b1) = buf.split_at_mut(1);
                (&b0[0][..num_input_nodes], &mut b1[0][..num_out])
            };
            let cur_in = if using_input { input } else { prev_buf };

            for (node, (out_slot, &bias)) in next_buf.iter_mut().zip(layer.bias).enumerate() {
                let row = &layer.weights[node * num_input_nodes..(node + 1) * num_input_nodes];
                let mut val = bias;
                for (&w, &x) in row.iter().zip(cur_in) {
                    val += w * x;
                }
                *out_slot = if val > 0.0f32 { val } else { 0.0f32 };
            }

            num_input_nodes = num_out;
            using_input = false;
            buf_index = 1 - buf_index;
        }

        let cur_in = if using_input {
            input
        } else {
            &buf[1 - buf_index][..num_input_nodes]
        };

        for (node, (out_slot, &bias)) in output.iter_mut().zip(output_layer.bias).enumerate() {
            let row = &output_layer.weights[node * num_input_nodes..(node + 1) * num_input_nodes];
            let mut val = bias;
            for (&w, &x) in row.iter().zip(cur_in) {
                val += w * x;
            }
            if reduce_prec {
                val = reduce_prec_val(val);
            }
            out_slot.write(val);
        }
    }

    pub(super) fn nn_softmax_in_place(data: &mut [f32], exp_fn: impl Fn(f32) -> f32) {
        let mut max_input = data[0];
        for &v in &data[1..] {
            if !(max_input > v) {
                max_input = v;
            }
        }
        let mut sum_out = 0.0f32;
        for v in data.iter_mut() {
            let diff = *v - max_input;
            let normalized = if diff > -10.0f32 { diff } else { -10.0f32 };
            let e = exp_fn(normalized);
            *v = e;
            sum_out += e;
        }
        for v in data.iter_mut() {
            *v /= sum_out;
        }
    }

    pub(super) fn nn_softmax_exp(
        input: &[f32],
        output: &mut [MaybeUninit<f32>],
        exp_fn: impl Fn(f32) -> f32,
    ) -> f32 {
        let mut max_input = input[0];
        for &v in &input[1..] {
            if !(max_input > v) {
                max_input = v;
            }
        }
        let mut sum_out = 0.0f32;
        for (&v, out_slot) in input.iter().zip(output.iter_mut()) {
            let diff = v - max_input;
            let normalized = if diff > -10.0f32 { diff } else { -10.0f32 };
            let e = exp_fn(normalized);
            out_slot.write(e);
            sum_out += e;
        }
        sum_out
    }

    pub(super) fn nn_softmax_scale(output: &mut [f32], sum_out: f32) {
        for v in output.iter_mut() {
            *v /= sum_out;
        }
    }

    pub(super) fn nn_fast_softmax_16(input: &[f32; 16]) -> [f32; 16] {
        let mut max_input = input[0];
        for &v in &input[1..] {
            if !(max_input > v) {
                max_input = v;
            }
        }
        let mut out = [0.0f32; 16];
        let mut sum_out = 0.0f32;
        for (o, &v) in out.iter_mut().zip(input.iter()) {
            let diff = v - max_input;
            let normalized = if diff > -10.0f32 { diff } else { -10.0f32 };
            let e = approx_exp(normalized);
            *o = e;
            sum_out += e;
        }
        for o in &mut out {
            *o /= sum_out;
        }
        out
    }
}

// SAFETY: caller guarantees that when `num_output > 0`, `output` points to
// `num_output` initialized, exclusively accessible `f32` values.
pub unsafe extern "C-unwind" fn av1_nn_output_prec_reduce(output: *mut f32, num_output: i32) {
    if num_output <= 0 {
        return;
    }
    safe::nn_output_prec_reduce(core::slice::from_raw_parts_mut(output, num_output as usize));
}

// SAFETY: caller guarantees `nn_config` points to a valid `NN_CONFIG` with
// `num_hidden_layers <= 10`, every hidden layer width `< 128`, non-null
// `weights[l]` and `bias[l]` covering the layer dimensions for `0..=num_hidden_layers`,
// `input_nodes` pointing to `num_inputs` readable `f32` values, and `output`
// pointing to `num_outputs` writable (possibly uninitialized) `f32` values not
// aliasing `input_nodes`.
pub unsafe extern "C-unwind" fn av1_nn_predict_c(
    input_nodes: *const f32,
    nn_config: *const NN_CONFIG,
    reduce_prec: i32,
    output: *mut f32,
) {
    let cfg = &*nn_config;
    let num_layers = cfg.num_hidden_layers;
    c_assert!(
        num_layers <= 10,
        c"num_layers <= NN_MAX_HIDDEN_LAYERS",
        c"upstream/aom/av1/encoder/ml.c",
        40,
        c"av1_nn_predict_c"
    );

    let num_inputs = cfg.num_inputs as usize;
    let input_slice = if num_inputs == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(input_nodes, num_inputs)
    };

    let mut hidden_storage: [MaybeUninit<safe::Layer<'_>>; 10] =
        [const { MaybeUninit::uninit() }; 10];
    let mut prev_nodes = num_inputs;
    let n_hidden = num_layers as usize;
    for l in 0..n_hidden {
        let num_out = cfg.num_hidden_nodes[l];
        c_assert!(
            num_out < 128,
            c"num_output_nodes < NN_MAX_NODES_PER_LAYER",
            c"upstream/aom/av1/encoder/ml.c",
            46,
            c"av1_nn_predict_c"
        );
        let num_out_u = num_out as usize;
        let w_len = num_out_u * prev_nodes;
        let weights = if w_len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(cfg.weights[l], w_len)
        };
        let bias = if num_out_u == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(cfg.bias[l], num_out_u)
        };
        hidden_storage[l].write(safe::Layer {
            weights,
            bias,
            num_outputs: num_out_u,
        });
        prev_nodes = num_out_u;
    }

    let hidden_layers =
        core::slice::from_raw_parts(hidden_storage.as_ptr().cast::<safe::Layer<'_>>(), n_hidden);

    let num_outputs = cfg.num_outputs as usize;
    let out_w_len = num_outputs * prev_nodes;
    let out_layer = safe::Layer {
        weights: if out_w_len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(cfg.weights[n_hidden], out_w_len)
        },
        bias: if num_outputs == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(cfg.bias[n_hidden], num_outputs)
        },
        num_outputs,
    };

    let out_slice = if num_outputs == 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(output.cast::<MaybeUninit<f32>>(), num_outputs)
    };

    safe::nn_predict(
        input_slice,
        hidden_layers,
        &out_layer,
        reduce_prec != 0,
        out_slice,
    );
}

// SAFETY: caller guarantees `n >= 1`, `input` points to `n` readable `f32`
// values, and `output` points to `n` writable `f32` values (either identical to
// `input` for in-place operation, or disjoint and possibly uninitialized).
pub unsafe extern "C-unwind" fn av1_nn_softmax(input: *const f32, output: *mut f32, n: i32) {
    let len = n as usize;
    let exp_fn = |x: f32| {
        #[cfg(miri)]
        {
            x.exp()
        }
        #[cfg(not(miri))]
        {
            crate::platform::libm::expf(x)
        }
    };
    if core::ptr::eq(input, output) {
        safe::nn_softmax_in_place(core::slice::from_raw_parts_mut(output, len), exp_fn);
    } else {
        let inp = core::slice::from_raw_parts(input, len);
        let out_uninit = core::slice::from_raw_parts_mut(output.cast::<MaybeUninit<f32>>(), len);
        let sum_out = safe::nn_softmax_exp(inp, out_uninit, exp_fn);
        // All `len` entries were initialized by `nn_softmax_exp`.
        let out_init = core::slice::from_raw_parts_mut(output, len);
        safe::nn_softmax_scale(out_init, sum_out);
    }
}

// SAFETY: caller guarantees `input` points to 16 readable `f32` values and
// `output` points to 16 writable (possibly uninitialized) `f32` values.
// `input` and `output` may alias (e.g., in-place softmax).
pub unsafe extern "C-unwind" fn av1_nn_fast_softmax_16_c(input: *const f32, output: *mut f32) {
    let inp: [f32; 16] = input.cast::<[f32; 16]>().read();
    let out = safe::nn_fast_softmax_16(&inp);
    output.cast::<[f32; 16]>().write(out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nn_predict_hidden_and_reduce_prec() {
        let w0: [f32; 6] = [1.0, -2.0, 0.5, -1.0, 3.0, 0.25];
        let b0: [f32; 2] = [0.25, -0.5];
        let w1: [f32; 4] = [0.5, 1.5, -0.25, 2.0];
        let b1: [f32; 2] = [0.1, -0.2];
        let hidden = [safe::Layer {
            weights: &w0,
            bias: &b0,
            num_outputs: 2,
        }];
        let out_layer = safe::Layer {
            weights: &w1,
            bias: &b1,
            num_outputs: 2,
        };

        let inp = [2.0f32, 0.5, -1.0];
        let mut out = [MaybeUninit::<f32>::uninit(); 2];
        safe::nn_predict(&inp, &hidden, &out_layer, false, &mut out);
        // h0 = max(0, 0.25 + 2 - 1 - 0.5) = 0.75
        // h1 = max(0, -0.5 - 2 + 1.5 - 0.25) = 0.0
        // o0 = 0.1 + 0.5*0.75 = 0.475
        // o1 = -0.2 - 0.25*0.75 = -0.3875
        // SAFETY: `nn_predict` initialized both output entries.
        let o0 = unsafe { out[0].assume_init() };
        let o1 = unsafe { out[1].assume_init() };
        assert!((o0 - 0.475).abs() < 1e-6);
        assert!((o1 - (-0.3875)).abs() < 1e-6);

        let mut out_red = [MaybeUninit::<f32>::uninit(); 2];
        safe::nn_predict(&inp, &hidden, &out_layer, true, &mut out_red);
        let mut manual = [o0, o1];
        // SAFETY: `manual` has 2 initialized floats.
        unsafe { av1_nn_output_prec_reduce(manual.as_mut_ptr(), 2) };
        // SAFETY: `nn_predict` initialized both output entries.
        unsafe {
            assert_eq!(out_red[0].assume_init(), manual[0]);
            assert_eq!(out_red[1].assume_init(), manual[1]);
        }
    }

    #[test]
    fn softmax_disjoint_and_in_place_match() {
        let inp = [1.0f32, 2.0, -20.0, 0.5];
        let mut out_disjoint = [MaybeUninit::<f32>::uninit(); 4];
        let mut out_inplace = inp;
        // SAFETY: valid buffers of length 4.
        unsafe {
            av1_nn_softmax(inp.as_ptr(), out_disjoint.as_mut_ptr().cast(), 4);
            av1_nn_softmax(out_inplace.as_ptr(), out_inplace.as_mut_ptr(), 4);
        }
        let mut sum = 0.0f32;
        for i in 0..4 {
            // SAFETY: initialized by `av1_nn_softmax`.
            let v = unsafe { out_disjoint[i].assume_init() };
            #[cfg(miri)]
            assert!((v - out_inplace[i]).abs() < 1e-6);
            #[cfg(not(miri))]
            assert_eq!(v, out_inplace[i]);
            sum += v;
        }
        assert!((sum - 1.0).abs() < 1e-5);
    }

    #[test]
    fn fast_softmax_16_safe_core() {
        let mut inp = [0.0f32; 16];
        for (i, v) in inp.iter_mut().enumerate() {
            *v = (i as f32 - 8.0) * 1.5;
        }
        let out = safe::nn_fast_softmax_16(&inp);
        let sum: f32 = out.iter().sum();
        assert!((sum - 1.0).abs() < 1e-4);
        assert!(out[15] > out[0]);
    }
}
