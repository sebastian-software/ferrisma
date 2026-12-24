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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::encoder::types::*;
use crate::platform::libm::expf;

#[derive(Copy, Clone)]
#[repr(C)]
pub union FloatBits {
    pub as_float: f32,
    pub as_int32: i32,
}
#[inline]
unsafe extern "C-unwind" fn approx_exp(y: f32) -> f32 {
    let mut container: FloatBits = FloatBits { as_float: 0. };
    container.as_int32 = (y * A) as i32 + (((B as i32) << 23) - C as i32);
    return container.as_float;
}
pub const A: f32 = (1 << 23) as f32 / 0.69314718056f32;
pub const B: i32 = 127;
pub const C: i32 = 60801;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_nn_output_prec_reduce"
)]
pub unsafe extern "C-unwind" fn av1_nn_output_prec_reduce(output: *mut f32, num_output: i32) {
    let prec_bits: i32 = 9;
    let prec: i32 = 1 << prec_bits;
    let inv_prec: f32 = (1.0f64 / prec as f64) as f32;
    let mut i: i32 = 0;
    while i < num_output {
        *output.offset(i as isize) =
            ((*output.offset(i as isize) * prec as f32) as f64 + 0.5f64) as i32 as f32 * inv_prec;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_nn_predict_c")]
pub unsafe extern "C-unwind" fn av1_nn_predict_c(
    mut input_nodes: *const f32,
    nn_config: *const NN_CONFIG,
    reduce_prec: i32,
    output: *mut f32,
) {
    let mut num_input_nodes: i32 = (*nn_config).num_inputs;
    let mut buf_index: i32 = 0;
    let mut buf: [[f32; 128]; 2] = [[0.; 128]; 2];
    let num_layers: i32 = (*nn_config).num_hidden_layers;
    if cfg!(debug_assertions) as i32 != 0 && !(num_layers <= 10) {
        crate::platform::ferrisma_assert_fail(
            b"num_layers <= NN_MAX_HIDDEN_LAYERS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ml.c\0" as *const u8 as *const core::ffi::c_char,
            40 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_nn_predict_c\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut layer: i32 = 0;
    while layer < num_layers {
        let layer_weights: *const f32 = (*nn_config).weights[layer as usize];
        let layer_bias: *const f32 = (*nn_config).bias[layer as usize];
        let output_nodes: *mut f32 = (buf[buf_index as usize]).as_mut_ptr();
        let num_output_nodes: i32 = (*nn_config).num_hidden_nodes[layer as usize];
        if cfg!(debug_assertions) as i32 != 0 && !(num_output_nodes < 128) {
            crate::platform::ferrisma_assert_fail(
                b"num_output_nodes < NN_MAX_NODES_PER_LAYER\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ml.c\0" as *const u8 as *const core::ffi::c_char,
                46 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"av1_nn_predict_c\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut node: i32 = 0;
        while node < num_output_nodes {
            let mut val: f32 = *layer_bias.offset(node as isize);
            let mut i: i32 = 0;
            while i < num_input_nodes {
                val += *layer_weights.offset((node * num_input_nodes + i) as isize)
                    * *input_nodes.offset(i as isize);
                i += 1;
            }
            val = if val > 0.0f32 { val } else { 0.0f32 };
            *output_nodes.offset(node as isize) = val;
            node += 1;
        }
        num_input_nodes = num_output_nodes;
        input_nodes = output_nodes;
        buf_index = 1 - buf_index;
        layer += 1;
    }
    let layer_weights_0: *const f32 = (*nn_config).weights[num_layers as usize];
    let layer_bias_0: *const f32 = (*nn_config).bias[num_layers as usize];
    let mut node_0: i32 = 0;
    while node_0 < (*nn_config).num_outputs {
        let mut val_0: f32 = *layer_bias_0.offset(node_0 as isize);
        let mut i_0: i32 = 0;
        while i_0 < num_input_nodes {
            val_0 += *layer_weights_0.offset((node_0 * num_input_nodes + i_0) as isize)
                * *input_nodes.offset(i_0 as isize);
            i_0 += 1;
        }
        *output.offset(node_0 as isize) = val_0;
        node_0 += 1;
    }
    if reduce_prec != 0 {
        av1_nn_output_prec_reduce(output, (*nn_config).num_outputs);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_nn_softmax")]
pub unsafe extern "C-unwind" fn av1_nn_softmax(input: *const f32, output: *mut f32, n: i32) {
    let mut max_input: f32 = *input.offset(0);
    let mut i: i32 = 1;
    while i < n {
        max_input = if max_input > *input.offset(i as isize) {
            max_input
        } else {
            *input.offset(i as isize)
        };
        i += 1;
    }
    let mut sum_out: f32 = 0.0f32;
    let mut i_0: i32 = 0;
    while i_0 < n {
        let normalized_input: f32 = if *input.offset(i_0 as isize) - max_input > -10.0f32 {
            *input.offset(i_0 as isize) - max_input
        } else {
            -10.0f32
        };
        *output.offset(i_0 as isize) = expf(normalized_input);
        sum_out += *output.offset(i_0 as isize);
        i_0 += 1;
    }
    let mut i_1: i32 = 0;
    while i_1 < n {
        *output.offset(i_1 as isize) /= sum_out;
        i_1 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_nn_fast_softmax_16_c"
)]
pub unsafe extern "C-unwind" fn av1_nn_fast_softmax_16_c(input: *const f32, output: *mut f32) {
    let kNumClasses: i32 = 16;
    let mut max_input: f32 = *input.offset(0);
    let mut i: i32 = 1;
    while i < kNumClasses {
        max_input = if max_input > *input.offset(i as isize) {
            max_input
        } else {
            *input.offset(i as isize)
        };
        i += 1;
    }
    let mut sum_out: f32 = 0.0f32;
    let mut i_0: i32 = 0;
    while i_0 < kNumClasses {
        let normalized_input: f32 = if *input.offset(i_0 as isize) - max_input > -10.0f32 {
            *input.offset(i_0 as isize) - max_input
        } else {
            -10.0f32
        };
        *output.offset(i_0 as isize) = approx_exp(normalized_input);
        sum_out += *output.offset(i_0 as isize);
        i_0 += 1;
    }
    let mut i_1: i32 = 0;
    while i_1 < kNumClasses {
        *output.offset(i_1 as isize) /= sum_out;
        i_1 += 1;
    }
}
