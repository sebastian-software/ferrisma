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

// Ported from upstream/aom/aom_dsp/aom_dsp_rtcd.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::avg::{
    aom_hadamard_16x16_c, aom_hadamard_32x32_c, aom_hadamard_4x4_c, aom_hadamard_8x8_c,
    aom_hadamard_lp_16x16_c, aom_hadamard_lp_8x8_c, aom_hadamard_lp_8x8_dual_c,
    aom_highbd_hadamard_16x16_c, aom_highbd_hadamard_32x32_c, aom_highbd_hadamard_8x8_c,
};
use crate::aom_dsp::blk_sse_sum::aom_get_blk_sse_sum_c;
#[cfg(target_arch = "aarch64")]
use crate::aom_dsp::intrapred::{
    aom_dc_128_predictor_16x16_c, aom_dc_128_predictor_4x4_c, aom_dc_128_predictor_8x8_c,
    aom_dc_left_predictor_16x16_c, aom_dc_left_predictor_4x4_c, aom_dc_left_predictor_8x8_c,
    aom_dc_predictor_16x16_c, aom_dc_predictor_4x4_c, aom_dc_predictor_8x8_c,
    aom_dc_top_predictor_16x16_c, aom_dc_top_predictor_4x4_c, aom_dc_top_predictor_8x8_c,
    aom_h_predictor_16x16_c, aom_h_predictor_4x4_c, aom_h_predictor_8x8_c,
    aom_highbd_dc_128_predictor_16x4_c, aom_highbd_dc_128_predictor_16x64_c,
    aom_highbd_dc_128_predictor_32x64_c, aom_highbd_dc_128_predictor_32x8_c,
    aom_highbd_dc_128_predictor_4x16_c, aom_highbd_dc_128_predictor_64x16_c,
    aom_highbd_dc_128_predictor_64x32_c, aom_highbd_dc_128_predictor_64x64_c,
    aom_highbd_dc_128_predictor_8x32_c, aom_highbd_dc_left_predictor_16x4_c,
    aom_highbd_dc_left_predictor_16x64_c, aom_highbd_dc_left_predictor_32x64_c,
    aom_highbd_dc_left_predictor_32x8_c, aom_highbd_dc_left_predictor_4x16_c,
    aom_highbd_dc_left_predictor_64x16_c, aom_highbd_dc_left_predictor_64x32_c,
    aom_highbd_dc_left_predictor_64x64_c, aom_highbd_dc_left_predictor_8x32_c,
    aom_highbd_dc_predictor_16x16_c, aom_highbd_dc_predictor_16x4_c,
    aom_highbd_dc_predictor_16x64_c, aom_highbd_dc_predictor_32x32_c,
    aom_highbd_dc_predictor_32x64_c, aom_highbd_dc_predictor_32x8_c,
    aom_highbd_dc_predictor_4x16_c, aom_highbd_dc_predictor_4x4_c, aom_highbd_dc_predictor_64x16_c,
    aom_highbd_dc_predictor_64x32_c, aom_highbd_dc_predictor_64x64_c,
    aom_highbd_dc_predictor_8x32_c, aom_highbd_dc_predictor_8x8_c,
    aom_highbd_dc_top_predictor_16x4_c, aom_highbd_dc_top_predictor_16x64_c,
    aom_highbd_dc_top_predictor_32x64_c, aom_highbd_dc_top_predictor_32x8_c,
    aom_highbd_dc_top_predictor_4x16_c, aom_highbd_dc_top_predictor_64x16_c,
    aom_highbd_dc_top_predictor_64x32_c, aom_highbd_dc_top_predictor_64x64_c,
    aom_highbd_dc_top_predictor_8x32_c, aom_highbd_h_predictor_16x4_c,
    aom_highbd_h_predictor_16x64_c, aom_highbd_h_predictor_32x64_c, aom_highbd_h_predictor_32x8_c,
    aom_highbd_h_predictor_4x16_c, aom_highbd_h_predictor_64x16_c, aom_highbd_h_predictor_64x32_c,
    aom_highbd_h_predictor_64x64_c, aom_highbd_h_predictor_8x32_c,
    aom_highbd_paeth_predictor_16x16_c, aom_highbd_paeth_predictor_16x32_c,
    aom_highbd_paeth_predictor_16x4_c, aom_highbd_paeth_predictor_16x64_c,
    aom_highbd_paeth_predictor_16x8_c, aom_highbd_paeth_predictor_32x16_c,
    aom_highbd_paeth_predictor_32x32_c, aom_highbd_paeth_predictor_32x64_c,
    aom_highbd_paeth_predictor_32x8_c, aom_highbd_paeth_predictor_4x16_c,
    aom_highbd_paeth_predictor_4x4_c, aom_highbd_paeth_predictor_4x8_c,
    aom_highbd_paeth_predictor_64x16_c, aom_highbd_paeth_predictor_64x32_c,
    aom_highbd_paeth_predictor_64x64_c, aom_highbd_paeth_predictor_8x16_c,
    aom_highbd_paeth_predictor_8x32_c, aom_highbd_paeth_predictor_8x4_c,
    aom_highbd_paeth_predictor_8x8_c, aom_highbd_smooth_h_predictor_16x16_c,
    aom_highbd_smooth_h_predictor_16x32_c, aom_highbd_smooth_h_predictor_16x4_c,
    aom_highbd_smooth_h_predictor_16x64_c, aom_highbd_smooth_h_predictor_16x8_c,
    aom_highbd_smooth_h_predictor_32x16_c, aom_highbd_smooth_h_predictor_32x32_c,
    aom_highbd_smooth_h_predictor_32x64_c, aom_highbd_smooth_h_predictor_32x8_c,
    aom_highbd_smooth_h_predictor_4x16_c, aom_highbd_smooth_h_predictor_4x4_c,
    aom_highbd_smooth_h_predictor_4x8_c, aom_highbd_smooth_h_predictor_64x16_c,
    aom_highbd_smooth_h_predictor_64x32_c, aom_highbd_smooth_h_predictor_64x64_c,
    aom_highbd_smooth_h_predictor_8x16_c, aom_highbd_smooth_h_predictor_8x32_c,
    aom_highbd_smooth_h_predictor_8x4_c, aom_highbd_smooth_h_predictor_8x8_c,
    aom_highbd_smooth_predictor_16x16_c, aom_highbd_smooth_predictor_16x32_c,
    aom_highbd_smooth_predictor_16x4_c, aom_highbd_smooth_predictor_16x64_c,
    aom_highbd_smooth_predictor_16x8_c, aom_highbd_smooth_predictor_32x16_c,
    aom_highbd_smooth_predictor_32x32_c, aom_highbd_smooth_predictor_32x64_c,
    aom_highbd_smooth_predictor_32x8_c, aom_highbd_smooth_predictor_4x16_c,
    aom_highbd_smooth_predictor_4x4_c, aom_highbd_smooth_predictor_4x8_c,
    aom_highbd_smooth_predictor_64x16_c, aom_highbd_smooth_predictor_64x32_c,
    aom_highbd_smooth_predictor_64x64_c, aom_highbd_smooth_predictor_8x16_c,
    aom_highbd_smooth_predictor_8x32_c, aom_highbd_smooth_predictor_8x4_c,
    aom_highbd_smooth_predictor_8x8_c, aom_highbd_smooth_v_predictor_16x16_c,
    aom_highbd_smooth_v_predictor_16x32_c, aom_highbd_smooth_v_predictor_16x4_c,
    aom_highbd_smooth_v_predictor_16x64_c, aom_highbd_smooth_v_predictor_16x8_c,
    aom_highbd_smooth_v_predictor_32x16_c, aom_highbd_smooth_v_predictor_32x32_c,
    aom_highbd_smooth_v_predictor_32x64_c, aom_highbd_smooth_v_predictor_32x8_c,
    aom_highbd_smooth_v_predictor_4x16_c, aom_highbd_smooth_v_predictor_4x4_c,
    aom_highbd_smooth_v_predictor_4x8_c, aom_highbd_smooth_v_predictor_64x16_c,
    aom_highbd_smooth_v_predictor_64x32_c, aom_highbd_smooth_v_predictor_64x64_c,
    aom_highbd_smooth_v_predictor_8x16_c, aom_highbd_smooth_v_predictor_8x32_c,
    aom_highbd_smooth_v_predictor_8x4_c, aom_highbd_smooth_v_predictor_8x8_c,
    aom_highbd_v_predictor_16x16_c, aom_highbd_v_predictor_16x4_c, aom_highbd_v_predictor_16x64_c,
    aom_highbd_v_predictor_32x32_c, aom_highbd_v_predictor_32x64_c, aom_highbd_v_predictor_32x8_c,
    aom_highbd_v_predictor_4x16_c, aom_highbd_v_predictor_4x4_c, aom_highbd_v_predictor_64x16_c,
    aom_highbd_v_predictor_64x32_c, aom_highbd_v_predictor_64x64_c, aom_highbd_v_predictor_8x32_c,
    aom_highbd_v_predictor_8x8_c, aom_v_predictor_16x16_c, aom_v_predictor_4x4_c,
    aom_v_predictor_8x8_c,
};
use crate::aom_dsp::intrapred::{
    aom_dc_128_predictor_16x32_c, aom_dc_128_predictor_16x4_c, aom_dc_128_predictor_16x64_c,
    aom_dc_128_predictor_16x8_c, aom_dc_128_predictor_32x16_c, aom_dc_128_predictor_32x32_c,
    aom_dc_128_predictor_32x64_c, aom_dc_128_predictor_32x8_c, aom_dc_128_predictor_4x16_c,
    aom_dc_128_predictor_4x8_c, aom_dc_128_predictor_64x16_c, aom_dc_128_predictor_64x32_c,
    aom_dc_128_predictor_64x64_c, aom_dc_128_predictor_8x16_c, aom_dc_128_predictor_8x32_c,
    aom_dc_128_predictor_8x4_c, aom_dc_left_predictor_16x32_c, aom_dc_left_predictor_16x4_c,
    aom_dc_left_predictor_16x64_c, aom_dc_left_predictor_16x8_c, aom_dc_left_predictor_32x16_c,
    aom_dc_left_predictor_32x32_c, aom_dc_left_predictor_32x64_c, aom_dc_left_predictor_32x8_c,
    aom_dc_left_predictor_4x16_c, aom_dc_left_predictor_4x8_c, aom_dc_left_predictor_64x16_c,
    aom_dc_left_predictor_64x32_c, aom_dc_left_predictor_64x64_c, aom_dc_left_predictor_8x16_c,
    aom_dc_left_predictor_8x32_c, aom_dc_left_predictor_8x4_c, aom_dc_predictor_16x32_c,
    aom_dc_predictor_16x4_c, aom_dc_predictor_16x64_c, aom_dc_predictor_16x8_c,
    aom_dc_predictor_32x16_c, aom_dc_predictor_32x32_c, aom_dc_predictor_32x64_c,
    aom_dc_predictor_32x8_c, aom_dc_predictor_4x16_c, aom_dc_predictor_4x8_c,
    aom_dc_predictor_64x16_c, aom_dc_predictor_64x32_c, aom_dc_predictor_64x64_c,
    aom_dc_predictor_8x16_c, aom_dc_predictor_8x32_c, aom_dc_predictor_8x4_c,
    aom_dc_top_predictor_16x32_c, aom_dc_top_predictor_16x4_c, aom_dc_top_predictor_16x64_c,
    aom_dc_top_predictor_16x8_c, aom_dc_top_predictor_32x16_c, aom_dc_top_predictor_32x32_c,
    aom_dc_top_predictor_32x64_c, aom_dc_top_predictor_32x8_c, aom_dc_top_predictor_4x16_c,
    aom_dc_top_predictor_4x8_c, aom_dc_top_predictor_64x16_c, aom_dc_top_predictor_64x32_c,
    aom_dc_top_predictor_64x64_c, aom_dc_top_predictor_8x16_c, aom_dc_top_predictor_8x32_c,
    aom_dc_top_predictor_8x4_c, aom_h_predictor_16x32_c, aom_h_predictor_16x4_c,
    aom_h_predictor_16x64_c, aom_h_predictor_16x8_c, aom_h_predictor_32x16_c,
    aom_h_predictor_32x32_c, aom_h_predictor_32x64_c, aom_h_predictor_32x8_c,
    aom_h_predictor_4x16_c, aom_h_predictor_4x8_c, aom_h_predictor_64x16_c,
    aom_h_predictor_64x32_c, aom_h_predictor_64x64_c, aom_h_predictor_8x16_c,
    aom_h_predictor_8x32_c, aom_h_predictor_8x4_c, aom_highbd_dc_128_predictor_16x16_c,
    aom_highbd_dc_128_predictor_16x32_c, aom_highbd_dc_128_predictor_16x8_c,
    aom_highbd_dc_128_predictor_32x16_c, aom_highbd_dc_128_predictor_32x32_c,
    aom_highbd_dc_128_predictor_4x4_c, aom_highbd_dc_128_predictor_4x8_c,
    aom_highbd_dc_128_predictor_8x16_c, aom_highbd_dc_128_predictor_8x4_c,
    aom_highbd_dc_128_predictor_8x8_c, aom_highbd_dc_left_predictor_16x16_c,
    aom_highbd_dc_left_predictor_16x32_c, aom_highbd_dc_left_predictor_16x8_c,
    aom_highbd_dc_left_predictor_32x16_c, aom_highbd_dc_left_predictor_32x32_c,
    aom_highbd_dc_left_predictor_4x4_c, aom_highbd_dc_left_predictor_4x8_c,
    aom_highbd_dc_left_predictor_8x16_c, aom_highbd_dc_left_predictor_8x4_c,
    aom_highbd_dc_left_predictor_8x8_c, aom_highbd_dc_predictor_16x32_c,
    aom_highbd_dc_predictor_16x8_c, aom_highbd_dc_predictor_32x16_c, aom_highbd_dc_predictor_4x8_c,
    aom_highbd_dc_predictor_8x16_c, aom_highbd_dc_predictor_8x4_c,
    aom_highbd_dc_top_predictor_16x16_c, aom_highbd_dc_top_predictor_16x32_c,
    aom_highbd_dc_top_predictor_16x8_c, aom_highbd_dc_top_predictor_32x16_c,
    aom_highbd_dc_top_predictor_32x32_c, aom_highbd_dc_top_predictor_4x4_c,
    aom_highbd_dc_top_predictor_4x8_c, aom_highbd_dc_top_predictor_8x16_c,
    aom_highbd_dc_top_predictor_8x4_c, aom_highbd_dc_top_predictor_8x8_c,
    aom_highbd_h_predictor_16x16_c, aom_highbd_h_predictor_16x32_c, aom_highbd_h_predictor_16x8_c,
    aom_highbd_h_predictor_32x16_c, aom_highbd_h_predictor_32x32_c, aom_highbd_h_predictor_4x4_c,
    aom_highbd_h_predictor_4x8_c, aom_highbd_h_predictor_8x16_c, aom_highbd_h_predictor_8x4_c,
    aom_highbd_h_predictor_8x8_c, aom_highbd_v_predictor_16x32_c, aom_highbd_v_predictor_16x8_c,
    aom_highbd_v_predictor_32x16_c, aom_highbd_v_predictor_4x8_c, aom_highbd_v_predictor_8x16_c,
    aom_highbd_v_predictor_8x4_c, aom_paeth_predictor_16x16_c, aom_paeth_predictor_16x32_c,
    aom_paeth_predictor_16x4_c, aom_paeth_predictor_16x64_c, aom_paeth_predictor_16x8_c,
    aom_paeth_predictor_32x16_c, aom_paeth_predictor_32x32_c, aom_paeth_predictor_32x64_c,
    aom_paeth_predictor_32x8_c, aom_paeth_predictor_4x16_c, aom_paeth_predictor_4x4_c,
    aom_paeth_predictor_4x8_c, aom_paeth_predictor_64x16_c, aom_paeth_predictor_64x32_c,
    aom_paeth_predictor_64x64_c, aom_paeth_predictor_8x16_c, aom_paeth_predictor_8x32_c,
    aom_paeth_predictor_8x4_c, aom_paeth_predictor_8x8_c, aom_smooth_h_predictor_16x16_c,
    aom_smooth_h_predictor_16x32_c, aom_smooth_h_predictor_16x4_c, aom_smooth_h_predictor_16x64_c,
    aom_smooth_h_predictor_16x8_c, aom_smooth_h_predictor_32x16_c, aom_smooth_h_predictor_32x32_c,
    aom_smooth_h_predictor_32x64_c, aom_smooth_h_predictor_32x8_c, aom_smooth_h_predictor_4x16_c,
    aom_smooth_h_predictor_4x4_c, aom_smooth_h_predictor_4x8_c, aom_smooth_h_predictor_64x16_c,
    aom_smooth_h_predictor_64x32_c, aom_smooth_h_predictor_64x64_c, aom_smooth_h_predictor_8x16_c,
    aom_smooth_h_predictor_8x32_c, aom_smooth_h_predictor_8x4_c, aom_smooth_h_predictor_8x8_c,
    aom_smooth_predictor_16x16_c, aom_smooth_predictor_16x32_c, aom_smooth_predictor_16x4_c,
    aom_smooth_predictor_16x64_c, aom_smooth_predictor_16x8_c, aom_smooth_predictor_32x16_c,
    aom_smooth_predictor_32x32_c, aom_smooth_predictor_32x64_c, aom_smooth_predictor_32x8_c,
    aom_smooth_predictor_4x16_c, aom_smooth_predictor_4x4_c, aom_smooth_predictor_4x8_c,
    aom_smooth_predictor_64x16_c, aom_smooth_predictor_64x32_c, aom_smooth_predictor_64x64_c,
    aom_smooth_predictor_8x16_c, aom_smooth_predictor_8x32_c, aom_smooth_predictor_8x4_c,
    aom_smooth_predictor_8x8_c, aom_smooth_v_predictor_16x16_c, aom_smooth_v_predictor_16x32_c,
    aom_smooth_v_predictor_16x4_c, aom_smooth_v_predictor_16x64_c, aom_smooth_v_predictor_16x8_c,
    aom_smooth_v_predictor_32x16_c, aom_smooth_v_predictor_32x32_c, aom_smooth_v_predictor_32x64_c,
    aom_smooth_v_predictor_32x8_c, aom_smooth_v_predictor_4x16_c, aom_smooth_v_predictor_4x4_c,
    aom_smooth_v_predictor_4x8_c, aom_smooth_v_predictor_64x16_c, aom_smooth_v_predictor_64x32_c,
    aom_smooth_v_predictor_64x64_c, aom_smooth_v_predictor_8x16_c, aom_smooth_v_predictor_8x32_c,
    aom_smooth_v_predictor_8x4_c, aom_smooth_v_predictor_8x8_c, aom_v_predictor_16x32_c,
    aom_v_predictor_16x4_c, aom_v_predictor_16x64_c, aom_v_predictor_16x8_c,
    aom_v_predictor_32x16_c, aom_v_predictor_32x32_c, aom_v_predictor_32x64_c,
    aom_v_predictor_32x8_c, aom_v_predictor_4x16_c, aom_v_predictor_4x8_c, aom_v_predictor_64x16_c,
    aom_v_predictor_64x32_c, aom_v_predictor_64x64_c, aom_v_predictor_8x16_c,
    aom_v_predictor_8x32_c, aom_v_predictor_8x4_c,
};
use crate::aom_dsp::loopfilter::{
    aom_highbd_lpf_horizontal_14_c, aom_highbd_lpf_horizontal_14_dual_c,
    aom_highbd_lpf_horizontal_4_c, aom_highbd_lpf_horizontal_4_dual_c,
    aom_highbd_lpf_horizontal_6_c, aom_highbd_lpf_horizontal_6_dual_c,
    aom_highbd_lpf_horizontal_8_c, aom_highbd_lpf_horizontal_8_dual_c,
    aom_highbd_lpf_vertical_14_c, aom_highbd_lpf_vertical_14_dual_c, aom_highbd_lpf_vertical_4_c,
    aom_highbd_lpf_vertical_4_dual_c, aom_highbd_lpf_vertical_6_c,
    aom_highbd_lpf_vertical_6_dual_c, aom_highbd_lpf_vertical_8_c,
    aom_highbd_lpf_vertical_8_dual_c, aom_lpf_horizontal_14_c, aom_lpf_horizontal_14_dual_c,
    aom_lpf_horizontal_14_quad_c, aom_lpf_horizontal_4_c, aom_lpf_horizontal_4_dual_c,
    aom_lpf_horizontal_4_quad_c, aom_lpf_horizontal_6_c, aom_lpf_horizontal_6_dual_c,
    aom_lpf_horizontal_6_quad_c, aom_lpf_horizontal_8_c, aom_lpf_horizontal_8_dual_c,
    aom_lpf_horizontal_8_quad_c, aom_lpf_vertical_14_c, aom_lpf_vertical_14_dual_c,
    aom_lpf_vertical_14_quad_c, aom_lpf_vertical_4_c, aom_lpf_vertical_4_dual_c,
    aom_lpf_vertical_4_quad_c, aom_lpf_vertical_6_c, aom_lpf_vertical_6_dual_c,
    aom_lpf_vertical_6_quad_c, aom_lpf_vertical_8_c, aom_lpf_vertical_8_dual_c,
    aom_lpf_vertical_8_quad_c,
};
use crate::aom_dsp::quantize::{
    aom_highbd_quantize_b_32x32_adaptive_c, aom_highbd_quantize_b_32x32_c,
    aom_highbd_quantize_b_64x64_adaptive_c, aom_highbd_quantize_b_64x64_c,
    aom_highbd_quantize_b_adaptive_c, aom_highbd_quantize_b_c, aom_quantize_b_32x32_c,
    aom_quantize_b_64x64_c, aom_quantize_b_c,
};
use crate::aom_dsp::sse::{aom_highbd_sse_c, aom_sse_c};
use crate::aom_dsp::subtract::{aom_highbd_subtract_block_c, aom_subtract_block_c};
use crate::aom_dsp::sum_squares::{
    aom_sum_squares_2d_i16_c, aom_sum_squares_i16_c, aom_sum_sse_2d_i16_c, aom_var_2d_u16_c,
    aom_var_2d_u8_c,
};
use crate::aom_dsp::variance::{
    aom_get_var_sse_sum_16x16_dual_c, aom_get_var_sse_sum_8x8_quad_c, aom_highbd_10_mse16x16_c,
    aom_highbd_10_variance128x128_c, aom_highbd_10_variance128x64_c, aom_highbd_10_variance16x16_c,
    aom_highbd_10_variance16x32_c, aom_highbd_10_variance16x64_c, aom_highbd_10_variance16x8_c,
    aom_highbd_10_variance32x16_c, aom_highbd_10_variance32x32_c, aom_highbd_10_variance32x64_c,
    aom_highbd_10_variance32x8_c, aom_highbd_10_variance4x4_c, aom_highbd_10_variance64x128_c,
    aom_highbd_10_variance64x16_c, aom_highbd_10_variance64x32_c, aom_highbd_10_variance64x64_c,
    aom_highbd_10_variance8x16_c, aom_highbd_10_variance8x32_c, aom_highbd_10_variance8x8_c,
    aom_highbd_12_variance4x4_c, aom_highbd_8_variance4x4_c, aom_mse16x16_c, aom_mse16x8_c,
    aom_mse8x16_c, aom_mse8x8_c, aom_mse_16xh_16bit_c, aom_mse_wxh_16bit_c,
    aom_mse_wxh_16bit_highbd_c, aom_variance128x128_c, aom_variance128x64_c, aom_variance16x16_c,
    aom_variance16x32_c, aom_variance16x4_c, aom_variance16x64_c, aom_variance16x8_c,
    aom_variance32x16_c, aom_variance32x32_c, aom_variance32x64_c, aom_variance32x8_c,
    aom_variance4x16_c, aom_variance4x4_c, aom_variance4x8_c, aom_variance64x128_c,
    aom_variance64x16_c, aom_variance64x32_c, aom_variance64x64_c, aom_variance8x16_c,
    aom_variance8x32_c, aom_variance8x4_c, aom_variance8x8_c,
};
#[cfg(target_arch = "aarch64")]
use crate::aom_dsp::variance::{
    aom_highbd_10_mse16x8_c, aom_highbd_10_mse8x16_c, aom_highbd_10_mse8x8_c,
    aom_highbd_10_variance16x4_c, aom_highbd_10_variance4x16_c, aom_highbd_10_variance4x8_c,
    aom_highbd_10_variance8x4_c, aom_highbd_12_mse16x16_c, aom_highbd_12_mse16x8_c,
    aom_highbd_12_mse8x16_c, aom_highbd_12_mse8x8_c, aom_highbd_12_variance128x128_c,
    aom_highbd_12_variance128x64_c, aom_highbd_12_variance16x16_c, aom_highbd_12_variance16x32_c,
    aom_highbd_12_variance16x4_c, aom_highbd_12_variance16x64_c, aom_highbd_12_variance16x8_c,
    aom_highbd_12_variance32x16_c, aom_highbd_12_variance32x32_c, aom_highbd_12_variance32x64_c,
    aom_highbd_12_variance32x8_c, aom_highbd_12_variance4x16_c, aom_highbd_12_variance4x8_c,
    aom_highbd_12_variance64x128_c, aom_highbd_12_variance64x16_c, aom_highbd_12_variance64x32_c,
    aom_highbd_12_variance64x64_c, aom_highbd_12_variance8x16_c, aom_highbd_12_variance8x32_c,
    aom_highbd_12_variance8x4_c, aom_highbd_12_variance8x8_c, aom_highbd_8_mse16x16_c,
    aom_highbd_8_mse16x8_c, aom_highbd_8_mse8x16_c, aom_highbd_8_mse8x8_c,
    aom_highbd_8_variance128x128_c, aom_highbd_8_variance128x64_c, aom_highbd_8_variance16x16_c,
    aom_highbd_8_variance16x32_c, aom_highbd_8_variance16x4_c, aom_highbd_8_variance16x64_c,
    aom_highbd_8_variance16x8_c, aom_highbd_8_variance32x16_c, aom_highbd_8_variance32x32_c,
    aom_highbd_8_variance32x64_c, aom_highbd_8_variance32x8_c, aom_highbd_8_variance4x16_c,
    aom_highbd_8_variance4x8_c, aom_highbd_8_variance64x128_c, aom_highbd_8_variance64x16_c,
    aom_highbd_8_variance64x32_c, aom_highbd_8_variance64x64_c, aom_highbd_8_variance8x16_c,
    aom_highbd_8_variance8x32_c, aom_highbd_8_variance8x4_c, aom_highbd_8_variance8x8_c,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__blk_sse_sum_neon::aom_get_blk_sse_sum_neon;
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__hadamard_neon::{
    aom_hadamard_16x16_neon, aom_hadamard_32x32_neon, aom_hadamard_4x4_neon, aom_hadamard_8x8_neon,
    aom_hadamard_lp_16x16_neon, aom_hadamard_lp_8x8_dual_neon, aom_hadamard_lp_8x8_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__highbd_hadamard_neon::{
    aom_highbd_hadamard_16x16_neon, aom_highbd_hadamard_32x32_neon, aom_highbd_hadamard_8x8_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__highbd_intrapred_neon::{
    aom_highbd_dc_128_predictor_16x16_neon, aom_highbd_dc_128_predictor_16x32_neon,
    aom_highbd_dc_128_predictor_16x4_neon, aom_highbd_dc_128_predictor_16x64_neon,
    aom_highbd_dc_128_predictor_16x8_neon, aom_highbd_dc_128_predictor_32x16_neon,
    aom_highbd_dc_128_predictor_32x32_neon, aom_highbd_dc_128_predictor_32x64_neon,
    aom_highbd_dc_128_predictor_32x8_neon, aom_highbd_dc_128_predictor_4x16_neon,
    aom_highbd_dc_128_predictor_4x4_neon, aom_highbd_dc_128_predictor_4x8_neon,
    aom_highbd_dc_128_predictor_64x16_neon, aom_highbd_dc_128_predictor_64x32_neon,
    aom_highbd_dc_128_predictor_64x64_neon, aom_highbd_dc_128_predictor_8x16_neon,
    aom_highbd_dc_128_predictor_8x32_neon, aom_highbd_dc_128_predictor_8x4_neon,
    aom_highbd_dc_128_predictor_8x8_neon, aom_highbd_dc_left_predictor_16x16_neon,
    aom_highbd_dc_left_predictor_16x32_neon, aom_highbd_dc_left_predictor_16x4_neon,
    aom_highbd_dc_left_predictor_16x64_neon, aom_highbd_dc_left_predictor_16x8_neon,
    aom_highbd_dc_left_predictor_32x16_neon, aom_highbd_dc_left_predictor_32x32_neon,
    aom_highbd_dc_left_predictor_32x64_neon, aom_highbd_dc_left_predictor_32x8_neon,
    aom_highbd_dc_left_predictor_4x16_neon, aom_highbd_dc_left_predictor_4x4_neon,
    aom_highbd_dc_left_predictor_4x8_neon, aom_highbd_dc_left_predictor_64x16_neon,
    aom_highbd_dc_left_predictor_64x32_neon, aom_highbd_dc_left_predictor_64x64_neon,
    aom_highbd_dc_left_predictor_8x16_neon, aom_highbd_dc_left_predictor_8x32_neon,
    aom_highbd_dc_left_predictor_8x4_neon, aom_highbd_dc_left_predictor_8x8_neon,
    aom_highbd_dc_predictor_16x16_neon, aom_highbd_dc_predictor_16x32_neon,
    aom_highbd_dc_predictor_16x4_neon, aom_highbd_dc_predictor_16x64_neon,
    aom_highbd_dc_predictor_16x8_neon, aom_highbd_dc_predictor_32x16_neon,
    aom_highbd_dc_predictor_32x32_neon, aom_highbd_dc_predictor_32x64_neon,
    aom_highbd_dc_predictor_32x8_neon, aom_highbd_dc_predictor_4x16_neon,
    aom_highbd_dc_predictor_4x4_neon, aom_highbd_dc_predictor_4x8_neon,
    aom_highbd_dc_predictor_64x16_neon, aom_highbd_dc_predictor_64x32_neon,
    aom_highbd_dc_predictor_64x64_neon, aom_highbd_dc_predictor_8x16_neon,
    aom_highbd_dc_predictor_8x32_neon, aom_highbd_dc_predictor_8x4_neon,
    aom_highbd_dc_predictor_8x8_neon, aom_highbd_dc_top_predictor_16x16_neon,
    aom_highbd_dc_top_predictor_16x32_neon, aom_highbd_dc_top_predictor_16x4_neon,
    aom_highbd_dc_top_predictor_16x64_neon, aom_highbd_dc_top_predictor_16x8_neon,
    aom_highbd_dc_top_predictor_32x16_neon, aom_highbd_dc_top_predictor_32x32_neon,
    aom_highbd_dc_top_predictor_32x64_neon, aom_highbd_dc_top_predictor_32x8_neon,
    aom_highbd_dc_top_predictor_4x16_neon, aom_highbd_dc_top_predictor_4x4_neon,
    aom_highbd_dc_top_predictor_4x8_neon, aom_highbd_dc_top_predictor_64x16_neon,
    aom_highbd_dc_top_predictor_64x32_neon, aom_highbd_dc_top_predictor_64x64_neon,
    aom_highbd_dc_top_predictor_8x16_neon, aom_highbd_dc_top_predictor_8x32_neon,
    aom_highbd_dc_top_predictor_8x4_neon, aom_highbd_dc_top_predictor_8x8_neon,
    aom_highbd_h_predictor_16x16_neon, aom_highbd_h_predictor_16x32_neon,
    aom_highbd_h_predictor_16x4_neon, aom_highbd_h_predictor_16x64_neon,
    aom_highbd_h_predictor_16x8_neon, aom_highbd_h_predictor_32x16_neon,
    aom_highbd_h_predictor_32x32_neon, aom_highbd_h_predictor_32x64_neon,
    aom_highbd_h_predictor_32x8_neon, aom_highbd_h_predictor_4x16_neon,
    aom_highbd_h_predictor_4x4_neon, aom_highbd_h_predictor_4x8_neon,
    aom_highbd_h_predictor_64x16_neon, aom_highbd_h_predictor_64x32_neon,
    aom_highbd_h_predictor_64x64_neon, aom_highbd_h_predictor_8x16_neon,
    aom_highbd_h_predictor_8x32_neon, aom_highbd_h_predictor_8x4_neon,
    aom_highbd_h_predictor_8x8_neon, aom_highbd_paeth_predictor_16x16_neon,
    aom_highbd_paeth_predictor_16x32_neon, aom_highbd_paeth_predictor_16x4_neon,
    aom_highbd_paeth_predictor_16x64_neon, aom_highbd_paeth_predictor_16x8_neon,
    aom_highbd_paeth_predictor_32x16_neon, aom_highbd_paeth_predictor_32x32_neon,
    aom_highbd_paeth_predictor_32x64_neon, aom_highbd_paeth_predictor_32x8_neon,
    aom_highbd_paeth_predictor_4x16_neon, aom_highbd_paeth_predictor_4x4_neon,
    aom_highbd_paeth_predictor_4x8_neon, aom_highbd_paeth_predictor_64x16_neon,
    aom_highbd_paeth_predictor_64x32_neon, aom_highbd_paeth_predictor_64x64_neon,
    aom_highbd_paeth_predictor_8x16_neon, aom_highbd_paeth_predictor_8x32_neon,
    aom_highbd_paeth_predictor_8x4_neon, aom_highbd_paeth_predictor_8x8_neon,
    aom_highbd_smooth_h_predictor_16x16_neon, aom_highbd_smooth_h_predictor_16x32_neon,
    aom_highbd_smooth_h_predictor_16x4_neon, aom_highbd_smooth_h_predictor_16x64_neon,
    aom_highbd_smooth_h_predictor_16x8_neon, aom_highbd_smooth_h_predictor_32x16_neon,
    aom_highbd_smooth_h_predictor_32x32_neon, aom_highbd_smooth_h_predictor_32x64_neon,
    aom_highbd_smooth_h_predictor_32x8_neon, aom_highbd_smooth_h_predictor_4x16_neon,
    aom_highbd_smooth_h_predictor_4x4_neon, aom_highbd_smooth_h_predictor_4x8_neon,
    aom_highbd_smooth_h_predictor_64x16_neon, aom_highbd_smooth_h_predictor_64x32_neon,
    aom_highbd_smooth_h_predictor_64x64_neon, aom_highbd_smooth_h_predictor_8x16_neon,
    aom_highbd_smooth_h_predictor_8x32_neon, aom_highbd_smooth_h_predictor_8x4_neon,
    aom_highbd_smooth_h_predictor_8x8_neon, aom_highbd_smooth_predictor_16x16_neon,
    aom_highbd_smooth_predictor_16x32_neon, aom_highbd_smooth_predictor_16x4_neon,
    aom_highbd_smooth_predictor_16x64_neon, aom_highbd_smooth_predictor_16x8_neon,
    aom_highbd_smooth_predictor_32x16_neon, aom_highbd_smooth_predictor_32x32_neon,
    aom_highbd_smooth_predictor_32x64_neon, aom_highbd_smooth_predictor_32x8_neon,
    aom_highbd_smooth_predictor_4x16_neon, aom_highbd_smooth_predictor_4x4_neon,
    aom_highbd_smooth_predictor_4x8_neon, aom_highbd_smooth_predictor_64x16_neon,
    aom_highbd_smooth_predictor_64x32_neon, aom_highbd_smooth_predictor_64x64_neon,
    aom_highbd_smooth_predictor_8x16_neon, aom_highbd_smooth_predictor_8x32_neon,
    aom_highbd_smooth_predictor_8x4_neon, aom_highbd_smooth_predictor_8x8_neon,
    aom_highbd_smooth_v_predictor_16x16_neon, aom_highbd_smooth_v_predictor_16x32_neon,
    aom_highbd_smooth_v_predictor_16x4_neon, aom_highbd_smooth_v_predictor_16x64_neon,
    aom_highbd_smooth_v_predictor_16x8_neon, aom_highbd_smooth_v_predictor_32x16_neon,
    aom_highbd_smooth_v_predictor_32x32_neon, aom_highbd_smooth_v_predictor_32x64_neon,
    aom_highbd_smooth_v_predictor_32x8_neon, aom_highbd_smooth_v_predictor_4x16_neon,
    aom_highbd_smooth_v_predictor_4x4_neon, aom_highbd_smooth_v_predictor_4x8_neon,
    aom_highbd_smooth_v_predictor_64x16_neon, aom_highbd_smooth_v_predictor_64x32_neon,
    aom_highbd_smooth_v_predictor_64x64_neon, aom_highbd_smooth_v_predictor_8x16_neon,
    aom_highbd_smooth_v_predictor_8x32_neon, aom_highbd_smooth_v_predictor_8x4_neon,
    aom_highbd_smooth_v_predictor_8x8_neon, aom_highbd_v_predictor_16x16_neon,
    aom_highbd_v_predictor_16x32_neon, aom_highbd_v_predictor_16x4_neon,
    aom_highbd_v_predictor_16x64_neon, aom_highbd_v_predictor_16x8_neon,
    aom_highbd_v_predictor_32x16_neon, aom_highbd_v_predictor_32x32_neon,
    aom_highbd_v_predictor_32x64_neon, aom_highbd_v_predictor_32x8_neon,
    aom_highbd_v_predictor_4x16_neon, aom_highbd_v_predictor_4x4_neon,
    aom_highbd_v_predictor_4x8_neon, aom_highbd_v_predictor_64x16_neon,
    aom_highbd_v_predictor_64x32_neon, aom_highbd_v_predictor_64x64_neon,
    aom_highbd_v_predictor_8x16_neon, aom_highbd_v_predictor_8x32_neon,
    aom_highbd_v_predictor_8x4_neon, aom_highbd_v_predictor_8x8_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__highbd_loopfilter_neon::{
    aom_highbd_lpf_horizontal_14_dual_neon, aom_highbd_lpf_horizontal_14_neon,
    aom_highbd_lpf_horizontal_4_dual_neon, aom_highbd_lpf_horizontal_4_neon,
    aom_highbd_lpf_horizontal_6_dual_neon, aom_highbd_lpf_horizontal_6_neon,
    aom_highbd_lpf_horizontal_8_dual_neon, aom_highbd_lpf_horizontal_8_neon,
    aom_highbd_lpf_vertical_14_dual_neon, aom_highbd_lpf_vertical_14_neon,
    aom_highbd_lpf_vertical_4_dual_neon, aom_highbd_lpf_vertical_4_neon,
    aom_highbd_lpf_vertical_6_dual_neon, aom_highbd_lpf_vertical_6_neon,
    aom_highbd_lpf_vertical_8_dual_neon, aom_highbd_lpf_vertical_8_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__highbd_quantize_neon::{
    aom_highbd_quantize_b_32x32_adaptive_neon, aom_highbd_quantize_b_32x32_neon,
    aom_highbd_quantize_b_64x64_adaptive_neon, aom_highbd_quantize_b_64x64_neon,
    aom_highbd_quantize_b_adaptive_neon, aom_highbd_quantize_b_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__highbd_sse_neon::aom_highbd_sse_neon;
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__highbd_variance_neon::{
    aom_highbd_10_mse16x16_neon, aom_highbd_10_mse16x8_neon, aom_highbd_10_mse8x16_neon,
    aom_highbd_10_mse8x8_neon, aom_highbd_10_variance128x128_neon,
    aom_highbd_10_variance128x64_neon, aom_highbd_10_variance16x16_neon,
    aom_highbd_10_variance16x32_neon, aom_highbd_10_variance16x4_neon,
    aom_highbd_10_variance16x64_neon, aom_highbd_10_variance16x8_neon,
    aom_highbd_10_variance32x16_neon, aom_highbd_10_variance32x32_neon,
    aom_highbd_10_variance32x64_neon, aom_highbd_10_variance32x8_neon,
    aom_highbd_10_variance4x16_neon, aom_highbd_10_variance4x4_neon,
    aom_highbd_10_variance4x8_neon, aom_highbd_10_variance64x128_neon,
    aom_highbd_10_variance64x16_neon, aom_highbd_10_variance64x32_neon,
    aom_highbd_10_variance64x64_neon, aom_highbd_10_variance8x16_neon,
    aom_highbd_10_variance8x32_neon, aom_highbd_10_variance8x4_neon,
    aom_highbd_10_variance8x8_neon, aom_highbd_12_mse16x16_neon, aom_highbd_12_mse16x8_neon,
    aom_highbd_12_mse8x16_neon, aom_highbd_12_mse8x8_neon, aom_highbd_12_variance128x128_neon,
    aom_highbd_12_variance128x64_neon, aom_highbd_12_variance16x16_neon,
    aom_highbd_12_variance16x32_neon, aom_highbd_12_variance16x4_neon,
    aom_highbd_12_variance16x64_neon, aom_highbd_12_variance16x8_neon,
    aom_highbd_12_variance32x16_neon, aom_highbd_12_variance32x32_neon,
    aom_highbd_12_variance32x64_neon, aom_highbd_12_variance32x8_neon,
    aom_highbd_12_variance4x16_neon, aom_highbd_12_variance4x4_neon,
    aom_highbd_12_variance4x8_neon, aom_highbd_12_variance64x128_neon,
    aom_highbd_12_variance64x16_neon, aom_highbd_12_variance64x32_neon,
    aom_highbd_12_variance64x64_neon, aom_highbd_12_variance8x16_neon,
    aom_highbd_12_variance8x32_neon, aom_highbd_12_variance8x4_neon,
    aom_highbd_12_variance8x8_neon, aom_highbd_8_mse16x16_neon, aom_highbd_8_mse16x8_neon,
    aom_highbd_8_mse8x16_neon, aom_highbd_8_mse8x8_neon, aom_highbd_8_variance128x128_neon,
    aom_highbd_8_variance128x64_neon, aom_highbd_8_variance16x16_neon,
    aom_highbd_8_variance16x32_neon, aom_highbd_8_variance16x4_neon,
    aom_highbd_8_variance16x64_neon, aom_highbd_8_variance16x8_neon,
    aom_highbd_8_variance32x16_neon, aom_highbd_8_variance32x32_neon,
    aom_highbd_8_variance32x64_neon, aom_highbd_8_variance32x8_neon,
    aom_highbd_8_variance4x16_neon, aom_highbd_8_variance4x4_neon, aom_highbd_8_variance4x8_neon,
    aom_highbd_8_variance64x128_neon, aom_highbd_8_variance64x16_neon,
    aom_highbd_8_variance64x32_neon, aom_highbd_8_variance64x64_neon,
    aom_highbd_8_variance8x16_neon, aom_highbd_8_variance8x32_neon, aom_highbd_8_variance8x4_neon,
    aom_highbd_8_variance8x8_neon, aom_mse_wxh_16bit_highbd_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__intrapred_neon::{
    aom_dc_128_predictor_16x16_neon, aom_dc_128_predictor_16x32_neon,
    aom_dc_128_predictor_16x4_neon, aom_dc_128_predictor_16x64_neon,
    aom_dc_128_predictor_16x8_neon, aom_dc_128_predictor_32x16_neon,
    aom_dc_128_predictor_32x32_neon, aom_dc_128_predictor_32x64_neon,
    aom_dc_128_predictor_32x8_neon, aom_dc_128_predictor_4x16_neon, aom_dc_128_predictor_4x4_neon,
    aom_dc_128_predictor_4x8_neon, aom_dc_128_predictor_64x16_neon,
    aom_dc_128_predictor_64x32_neon, aom_dc_128_predictor_64x64_neon,
    aom_dc_128_predictor_8x16_neon, aom_dc_128_predictor_8x32_neon, aom_dc_128_predictor_8x4_neon,
    aom_dc_128_predictor_8x8_neon, aom_dc_left_predictor_16x16_neon,
    aom_dc_left_predictor_16x32_neon, aom_dc_left_predictor_16x4_neon,
    aom_dc_left_predictor_16x64_neon, aom_dc_left_predictor_16x8_neon,
    aom_dc_left_predictor_32x16_neon, aom_dc_left_predictor_32x32_neon,
    aom_dc_left_predictor_32x64_neon, aom_dc_left_predictor_32x8_neon,
    aom_dc_left_predictor_4x16_neon, aom_dc_left_predictor_4x4_neon,
    aom_dc_left_predictor_4x8_neon, aom_dc_left_predictor_64x16_neon,
    aom_dc_left_predictor_64x32_neon, aom_dc_left_predictor_64x64_neon,
    aom_dc_left_predictor_8x16_neon, aom_dc_left_predictor_8x32_neon,
    aom_dc_left_predictor_8x4_neon, aom_dc_left_predictor_8x8_neon, aom_dc_predictor_16x16_neon,
    aom_dc_predictor_16x32_neon, aom_dc_predictor_16x4_neon, aom_dc_predictor_16x64_neon,
    aom_dc_predictor_16x8_neon, aom_dc_predictor_32x16_neon, aom_dc_predictor_32x32_neon,
    aom_dc_predictor_32x64_neon, aom_dc_predictor_32x8_neon, aom_dc_predictor_4x16_neon,
    aom_dc_predictor_4x4_neon, aom_dc_predictor_4x8_neon, aom_dc_predictor_64x16_neon,
    aom_dc_predictor_64x32_neon, aom_dc_predictor_64x64_neon, aom_dc_predictor_8x16_neon,
    aom_dc_predictor_8x32_neon, aom_dc_predictor_8x4_neon, aom_dc_predictor_8x8_neon,
    aom_dc_top_predictor_16x16_neon, aom_dc_top_predictor_16x32_neon,
    aom_dc_top_predictor_16x4_neon, aom_dc_top_predictor_16x64_neon,
    aom_dc_top_predictor_16x8_neon, aom_dc_top_predictor_32x16_neon,
    aom_dc_top_predictor_32x32_neon, aom_dc_top_predictor_32x64_neon,
    aom_dc_top_predictor_32x8_neon, aom_dc_top_predictor_4x16_neon, aom_dc_top_predictor_4x4_neon,
    aom_dc_top_predictor_4x8_neon, aom_dc_top_predictor_64x16_neon,
    aom_dc_top_predictor_64x32_neon, aom_dc_top_predictor_64x64_neon,
    aom_dc_top_predictor_8x16_neon, aom_dc_top_predictor_8x32_neon, aom_dc_top_predictor_8x4_neon,
    aom_dc_top_predictor_8x8_neon, aom_h_predictor_16x16_neon, aom_h_predictor_16x32_neon,
    aom_h_predictor_16x4_neon, aom_h_predictor_16x64_neon, aom_h_predictor_16x8_neon,
    aom_h_predictor_32x16_neon, aom_h_predictor_32x32_neon, aom_h_predictor_32x64_neon,
    aom_h_predictor_32x8_neon, aom_h_predictor_4x16_neon, aom_h_predictor_4x4_neon,
    aom_h_predictor_4x8_neon, aom_h_predictor_64x16_neon, aom_h_predictor_64x32_neon,
    aom_h_predictor_64x64_neon, aom_h_predictor_8x16_neon, aom_h_predictor_8x32_neon,
    aom_h_predictor_8x4_neon, aom_h_predictor_8x8_neon, aom_paeth_predictor_16x16_neon,
    aom_paeth_predictor_16x32_neon, aom_paeth_predictor_16x4_neon, aom_paeth_predictor_16x64_neon,
    aom_paeth_predictor_16x8_neon, aom_paeth_predictor_32x16_neon, aom_paeth_predictor_32x32_neon,
    aom_paeth_predictor_32x64_neon, aom_paeth_predictor_32x8_neon, aom_paeth_predictor_4x16_neon,
    aom_paeth_predictor_4x4_neon, aom_paeth_predictor_4x8_neon, aom_paeth_predictor_64x16_neon,
    aom_paeth_predictor_64x32_neon, aom_paeth_predictor_64x64_neon, aom_paeth_predictor_8x16_neon,
    aom_paeth_predictor_8x32_neon, aom_paeth_predictor_8x4_neon, aom_paeth_predictor_8x8_neon,
    aom_smooth_h_predictor_16x16_neon, aom_smooth_h_predictor_16x32_neon,
    aom_smooth_h_predictor_16x4_neon, aom_smooth_h_predictor_16x64_neon,
    aom_smooth_h_predictor_16x8_neon, aom_smooth_h_predictor_32x16_neon,
    aom_smooth_h_predictor_32x32_neon, aom_smooth_h_predictor_32x64_neon,
    aom_smooth_h_predictor_32x8_neon, aom_smooth_h_predictor_4x16_neon,
    aom_smooth_h_predictor_4x4_neon, aom_smooth_h_predictor_4x8_neon,
    aom_smooth_h_predictor_64x16_neon, aom_smooth_h_predictor_64x32_neon,
    aom_smooth_h_predictor_64x64_neon, aom_smooth_h_predictor_8x16_neon,
    aom_smooth_h_predictor_8x32_neon, aom_smooth_h_predictor_8x4_neon,
    aom_smooth_h_predictor_8x8_neon, aom_smooth_predictor_16x16_neon,
    aom_smooth_predictor_16x32_neon, aom_smooth_predictor_16x4_neon,
    aom_smooth_predictor_16x64_neon, aom_smooth_predictor_16x8_neon,
    aom_smooth_predictor_32x16_neon, aom_smooth_predictor_32x32_neon,
    aom_smooth_predictor_32x64_neon, aom_smooth_predictor_32x8_neon,
    aom_smooth_predictor_4x16_neon, aom_smooth_predictor_4x4_neon, aom_smooth_predictor_4x8_neon,
    aom_smooth_predictor_64x16_neon, aom_smooth_predictor_64x32_neon,
    aom_smooth_predictor_64x64_neon, aom_smooth_predictor_8x16_neon,
    aom_smooth_predictor_8x32_neon, aom_smooth_predictor_8x4_neon, aom_smooth_predictor_8x8_neon,
    aom_smooth_v_predictor_16x16_neon, aom_smooth_v_predictor_16x32_neon,
    aom_smooth_v_predictor_16x4_neon, aom_smooth_v_predictor_16x64_neon,
    aom_smooth_v_predictor_16x8_neon, aom_smooth_v_predictor_32x16_neon,
    aom_smooth_v_predictor_32x32_neon, aom_smooth_v_predictor_32x64_neon,
    aom_smooth_v_predictor_32x8_neon, aom_smooth_v_predictor_4x16_neon,
    aom_smooth_v_predictor_4x4_neon, aom_smooth_v_predictor_4x8_neon,
    aom_smooth_v_predictor_64x16_neon, aom_smooth_v_predictor_64x32_neon,
    aom_smooth_v_predictor_64x64_neon, aom_smooth_v_predictor_8x16_neon,
    aom_smooth_v_predictor_8x32_neon, aom_smooth_v_predictor_8x4_neon,
    aom_smooth_v_predictor_8x8_neon, aom_v_predictor_16x16_neon, aom_v_predictor_16x32_neon,
    aom_v_predictor_16x4_neon, aom_v_predictor_16x64_neon, aom_v_predictor_16x8_neon,
    aom_v_predictor_32x16_neon, aom_v_predictor_32x32_neon, aom_v_predictor_32x64_neon,
    aom_v_predictor_32x8_neon, aom_v_predictor_4x16_neon, aom_v_predictor_4x4_neon,
    aom_v_predictor_4x8_neon, aom_v_predictor_64x16_neon, aom_v_predictor_64x32_neon,
    aom_v_predictor_64x64_neon, aom_v_predictor_8x16_neon, aom_v_predictor_8x32_neon,
    aom_v_predictor_8x4_neon, aom_v_predictor_8x8_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__loopfilter_neon::{
    aom_lpf_horizontal_14_dual_neon, aom_lpf_horizontal_14_neon, aom_lpf_horizontal_14_quad_neon,
    aom_lpf_horizontal_4_dual_neon, aom_lpf_horizontal_4_neon, aom_lpf_horizontal_4_quad_neon,
    aom_lpf_horizontal_6_dual_neon, aom_lpf_horizontal_6_neon, aom_lpf_horizontal_6_quad_neon,
    aom_lpf_horizontal_8_dual_neon, aom_lpf_horizontal_8_neon, aom_lpf_horizontal_8_quad_neon,
    aom_lpf_vertical_14_dual_neon, aom_lpf_vertical_14_neon, aom_lpf_vertical_14_quad_neon,
    aom_lpf_vertical_4_dual_neon, aom_lpf_vertical_4_neon, aom_lpf_vertical_4_quad_neon,
    aom_lpf_vertical_6_dual_neon, aom_lpf_vertical_6_neon, aom_lpf_vertical_6_quad_neon,
    aom_lpf_vertical_8_dual_neon, aom_lpf_vertical_8_neon, aom_lpf_vertical_8_quad_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__sse_neon::aom_sse_neon;
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__subtract_neon::{
    aom_highbd_subtract_block_neon, aom_subtract_block_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__sum_squares_neon::{
    aom_sum_squares_2d_i16_neon, aom_sum_squares_i16_neon, aom_sum_sse_2d_i16_neon,
    aom_var_2d_u16_neon, aom_var_2d_u8_neon,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_dsp__arm__variance_neon::{
    aom_get_var_sse_sum_16x16_dual_neon, aom_get_var_sse_sum_8x8_quad_neon, aom_mse16x16_neon,
    aom_mse16x8_neon, aom_mse8x16_neon, aom_mse8x8_neon, aom_mse_16xh_16bit_neon,
    aom_mse_wxh_16bit_neon, aom_variance128x128_neon, aom_variance128x64_neon,
    aom_variance16x16_neon, aom_variance16x32_neon, aom_variance16x4_neon, aom_variance16x64_neon,
    aom_variance16x8_neon, aom_variance32x16_neon, aom_variance32x32_neon, aom_variance32x64_neon,
    aom_variance32x8_neon, aom_variance4x16_neon, aom_variance4x4_neon, aom_variance4x8_neon,
    aom_variance64x128_neon, aom_variance64x16_neon, aom_variance64x32_neon,
    aom_variance64x64_neon, aom_variance8x16_neon, aom_variance8x32_neon, aom_variance8x4_neon,
    aom_variance8x8_neon,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__avg_intrin_avx2::{
    aom_hadamard_16x16_avx2, aom_hadamard_32x32_avx2, aom_hadamard_lp_16x16_avx2,
    aom_hadamard_lp_8x8_dual_avx2, aom_highbd_hadamard_16x16_avx2, aom_highbd_hadamard_32x32_avx2,
    aom_highbd_hadamard_8x8_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__avg_intrin_sse2::{
    aom_hadamard_16x16_sse2, aom_hadamard_32x32_sse2, aom_hadamard_4x4_sse2, aom_hadamard_8x8_sse2,
    aom_hadamard_lp_16x16_sse2, aom_hadamard_lp_8x8_dual_sse2, aom_hadamard_lp_8x8_sse2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__blk_sse_sum_avx2::aom_get_blk_sse_sum_avx2;
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__blk_sse_sum_sse2::aom_get_blk_sse_sum_sse2;
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__highbd_adaptive_quantize_avx2::{
    aom_highbd_quantize_b_32x32_adaptive_avx2, aom_highbd_quantize_b_adaptive_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__highbd_adaptive_quantize_sse2::aom_highbd_quantize_b_64x64_adaptive_sse2;
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__highbd_intrapred_sse2::{
    aom_highbd_dc_128_predictor_16x16_sse2, aom_highbd_dc_128_predictor_16x32_sse2,
    aom_highbd_dc_128_predictor_16x8_sse2, aom_highbd_dc_128_predictor_32x16_sse2,
    aom_highbd_dc_128_predictor_32x32_sse2, aom_highbd_dc_128_predictor_4x4_sse2,
    aom_highbd_dc_128_predictor_4x8_sse2, aom_highbd_dc_128_predictor_8x16_sse2,
    aom_highbd_dc_128_predictor_8x4_sse2, aom_highbd_dc_128_predictor_8x8_sse2,
    aom_highbd_dc_left_predictor_16x16_sse2, aom_highbd_dc_left_predictor_16x32_sse2,
    aom_highbd_dc_left_predictor_16x8_sse2, aom_highbd_dc_left_predictor_32x16_sse2,
    aom_highbd_dc_left_predictor_32x32_sse2, aom_highbd_dc_left_predictor_4x4_sse2,
    aom_highbd_dc_left_predictor_4x8_sse2, aom_highbd_dc_left_predictor_8x16_sse2,
    aom_highbd_dc_left_predictor_8x4_sse2, aom_highbd_dc_left_predictor_8x8_sse2,
    aom_highbd_dc_predictor_16x32_sse2, aom_highbd_dc_predictor_16x8_sse2,
    aom_highbd_dc_predictor_32x16_sse2, aom_highbd_dc_predictor_4x8_sse2,
    aom_highbd_dc_predictor_8x16_sse2, aom_highbd_dc_predictor_8x4_sse2,
    aom_highbd_dc_top_predictor_16x16_sse2, aom_highbd_dc_top_predictor_16x32_sse2,
    aom_highbd_dc_top_predictor_16x8_sse2, aom_highbd_dc_top_predictor_32x16_sse2,
    aom_highbd_dc_top_predictor_32x32_sse2, aom_highbd_dc_top_predictor_4x4_sse2,
    aom_highbd_dc_top_predictor_4x8_sse2, aom_highbd_dc_top_predictor_8x16_sse2,
    aom_highbd_dc_top_predictor_8x4_sse2, aom_highbd_dc_top_predictor_8x8_sse2,
    aom_highbd_h_predictor_16x16_sse2, aom_highbd_h_predictor_16x32_sse2,
    aom_highbd_h_predictor_16x8_sse2, aom_highbd_h_predictor_32x16_sse2,
    aom_highbd_h_predictor_32x32_sse2, aom_highbd_h_predictor_4x4_sse2,
    aom_highbd_h_predictor_4x8_sse2, aom_highbd_h_predictor_8x16_sse2,
    aom_highbd_h_predictor_8x4_sse2, aom_highbd_h_predictor_8x8_sse2,
    aom_highbd_v_predictor_16x32_sse2, aom_highbd_v_predictor_16x8_sse2,
    aom_highbd_v_predictor_32x16_sse2, aom_highbd_v_predictor_4x8_sse2,
    aom_highbd_v_predictor_8x16_sse2, aom_highbd_v_predictor_8x4_sse2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__highbd_loopfilter_avx2::{
    aom_highbd_lpf_horizontal_14_dual_avx2, aom_highbd_lpf_horizontal_4_dual_avx2,
    aom_highbd_lpf_horizontal_8_dual_avx2, aom_highbd_lpf_vertical_14_dual_avx2,
    aom_highbd_lpf_vertical_4_dual_avx2, aom_highbd_lpf_vertical_8_dual_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__highbd_loopfilter_sse2::{
    aom_highbd_lpf_horizontal_14_dual_sse2, aom_highbd_lpf_horizontal_14_sse2,
    aom_highbd_lpf_horizontal_4_dual_sse2, aom_highbd_lpf_horizontal_4_sse2,
    aom_highbd_lpf_horizontal_6_dual_sse2, aom_highbd_lpf_horizontal_6_sse2,
    aom_highbd_lpf_horizontal_8_dual_sse2, aom_highbd_lpf_horizontal_8_sse2,
    aom_highbd_lpf_vertical_14_dual_sse2, aom_highbd_lpf_vertical_14_sse2,
    aom_highbd_lpf_vertical_4_dual_sse2, aom_highbd_lpf_vertical_4_sse2,
    aom_highbd_lpf_vertical_6_dual_sse2, aom_highbd_lpf_vertical_6_sse2,
    aom_highbd_lpf_vertical_8_dual_sse2, aom_highbd_lpf_vertical_8_sse2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__highbd_quantize_intrin_avx2::{
    aom_highbd_quantize_b_32x32_avx2, aom_highbd_quantize_b_64x64_avx2, aom_highbd_quantize_b_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__highbd_subtract_sse2::aom_highbd_subtract_block_sse2;
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__highbd_variance_avx2::{
    aom_highbd_10_mse16x16_avx2, aom_highbd_10_variance128x128_avx2,
    aom_highbd_10_variance128x64_avx2, aom_highbd_10_variance16x16_avx2,
    aom_highbd_10_variance16x32_avx2, aom_highbd_10_variance16x64_avx2,
    aom_highbd_10_variance16x8_avx2, aom_highbd_10_variance32x16_avx2,
    aom_highbd_10_variance32x32_avx2, aom_highbd_10_variance32x64_avx2,
    aom_highbd_10_variance32x8_avx2, aom_highbd_10_variance64x128_avx2,
    aom_highbd_10_variance64x16_avx2, aom_highbd_10_variance64x32_avx2,
    aom_highbd_10_variance64x64_avx2, aom_highbd_10_variance8x16_avx2,
    aom_highbd_10_variance8x32_avx2, aom_highbd_10_variance8x8_avx2, aom_mse_wxh_16bit_highbd_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__highbd_variance_sse2::aom_mse_wxh_16bit_highbd_sse2;
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__highbd_variance_sse4::{
    aom_highbd_10_variance4x4_sse4_1, aom_highbd_12_variance4x4_sse4_1,
    aom_highbd_8_variance4x4_sse4_1,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__intrapred_avx2::{
    aom_dc_128_predictor_32x16_avx2, aom_dc_128_predictor_32x32_avx2,
    aom_dc_128_predictor_32x64_avx2, aom_dc_128_predictor_64x16_avx2,
    aom_dc_128_predictor_64x32_avx2, aom_dc_128_predictor_64x64_avx2,
    aom_dc_left_predictor_32x16_avx2, aom_dc_left_predictor_32x32_avx2,
    aom_dc_left_predictor_32x64_avx2, aom_dc_left_predictor_64x16_avx2,
    aom_dc_left_predictor_64x32_avx2, aom_dc_left_predictor_64x64_avx2,
    aom_dc_predictor_32x16_avx2, aom_dc_predictor_32x32_avx2, aom_dc_predictor_32x64_avx2,
    aom_dc_predictor_64x16_avx2, aom_dc_predictor_64x32_avx2, aom_dc_predictor_64x64_avx2,
    aom_dc_top_predictor_32x16_avx2, aom_dc_top_predictor_32x32_avx2,
    aom_dc_top_predictor_32x64_avx2, aom_dc_top_predictor_64x16_avx2,
    aom_dc_top_predictor_64x32_avx2, aom_dc_top_predictor_64x64_avx2, aom_h_predictor_32x32_avx2,
    aom_paeth_predictor_16x16_avx2, aom_paeth_predictor_16x32_avx2, aom_paeth_predictor_16x64_avx2,
    aom_paeth_predictor_16x8_avx2, aom_paeth_predictor_32x16_avx2, aom_paeth_predictor_32x32_avx2,
    aom_paeth_predictor_32x64_avx2, aom_paeth_predictor_64x16_avx2, aom_paeth_predictor_64x32_avx2,
    aom_paeth_predictor_64x64_avx2, aom_v_predictor_32x16_avx2, aom_v_predictor_32x32_avx2,
    aom_v_predictor_32x64_avx2, aom_v_predictor_64x16_avx2, aom_v_predictor_64x32_avx2,
    aom_v_predictor_64x64_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__intrapred_sse2::{
    aom_dc_128_predictor_16x32_sse2, aom_dc_128_predictor_16x4_sse2,
    aom_dc_128_predictor_16x64_sse2, aom_dc_128_predictor_16x8_sse2,
    aom_dc_128_predictor_32x16_sse2, aom_dc_128_predictor_32x64_sse2,
    aom_dc_128_predictor_32x8_sse2, aom_dc_128_predictor_4x16_sse2, aom_dc_128_predictor_4x8_sse2,
    aom_dc_128_predictor_64x16_sse2, aom_dc_128_predictor_64x32_sse2,
    aom_dc_128_predictor_64x64_sse2, aom_dc_128_predictor_8x16_sse2,
    aom_dc_128_predictor_8x32_sse2, aom_dc_128_predictor_8x4_sse2,
    aom_dc_left_predictor_16x32_sse2, aom_dc_left_predictor_16x4_sse2,
    aom_dc_left_predictor_16x64_sse2, aom_dc_left_predictor_16x8_sse2,
    aom_dc_left_predictor_32x16_sse2, aom_dc_left_predictor_32x64_sse2,
    aom_dc_left_predictor_32x8_sse2, aom_dc_left_predictor_4x16_sse2,
    aom_dc_left_predictor_4x8_sse2, aom_dc_left_predictor_64x16_sse2,
    aom_dc_left_predictor_64x32_sse2, aom_dc_left_predictor_64x64_sse2,
    aom_dc_left_predictor_8x16_sse2, aom_dc_left_predictor_8x32_sse2,
    aom_dc_left_predictor_8x4_sse2, aom_dc_predictor_16x32_sse2, aom_dc_predictor_16x4_sse2,
    aom_dc_predictor_16x64_sse2, aom_dc_predictor_16x8_sse2, aom_dc_predictor_32x16_sse2,
    aom_dc_predictor_32x64_sse2, aom_dc_predictor_32x8_sse2, aom_dc_predictor_4x16_sse2,
    aom_dc_predictor_4x8_sse2, aom_dc_predictor_64x16_sse2, aom_dc_predictor_64x32_sse2,
    aom_dc_predictor_64x64_sse2, aom_dc_predictor_8x16_sse2, aom_dc_predictor_8x32_sse2,
    aom_dc_predictor_8x4_sse2, aom_dc_top_predictor_16x32_sse2, aom_dc_top_predictor_16x4_sse2,
    aom_dc_top_predictor_16x64_sse2, aom_dc_top_predictor_16x8_sse2,
    aom_dc_top_predictor_32x16_sse2, aom_dc_top_predictor_32x64_sse2,
    aom_dc_top_predictor_32x8_sse2, aom_dc_top_predictor_4x16_sse2, aom_dc_top_predictor_4x8_sse2,
    aom_dc_top_predictor_64x16_sse2, aom_dc_top_predictor_64x32_sse2,
    aom_dc_top_predictor_64x64_sse2, aom_dc_top_predictor_8x16_sse2,
    aom_dc_top_predictor_8x32_sse2, aom_dc_top_predictor_8x4_sse2, aom_h_predictor_16x32_sse2,
    aom_h_predictor_16x4_sse2, aom_h_predictor_16x64_sse2, aom_h_predictor_16x8_sse2,
    aom_h_predictor_32x16_sse2, aom_h_predictor_32x64_sse2, aom_h_predictor_32x8_sse2,
    aom_h_predictor_4x16_sse2, aom_h_predictor_4x8_sse2, aom_h_predictor_64x16_sse2,
    aom_h_predictor_64x32_sse2, aom_h_predictor_64x64_sse2, aom_h_predictor_8x16_sse2,
    aom_h_predictor_8x32_sse2, aom_h_predictor_8x4_sse2, aom_v_predictor_16x32_sse2,
    aom_v_predictor_16x4_sse2, aom_v_predictor_16x64_sse2, aom_v_predictor_16x8_sse2,
    aom_v_predictor_32x16_sse2, aom_v_predictor_32x64_sse2, aom_v_predictor_32x8_sse2,
    aom_v_predictor_4x16_sse2, aom_v_predictor_4x8_sse2, aom_v_predictor_64x16_sse2,
    aom_v_predictor_64x32_sse2, aom_v_predictor_64x64_sse2, aom_v_predictor_8x16_sse2,
    aom_v_predictor_8x32_sse2, aom_v_predictor_8x4_sse2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__intrapred_ssse3::{
    aom_paeth_predictor_16x16_ssse3, aom_paeth_predictor_16x32_ssse3,
    aom_paeth_predictor_16x4_ssse3, aom_paeth_predictor_16x64_ssse3,
    aom_paeth_predictor_16x8_ssse3, aom_paeth_predictor_32x16_ssse3,
    aom_paeth_predictor_32x32_ssse3, aom_paeth_predictor_32x64_ssse3,
    aom_paeth_predictor_32x8_ssse3, aom_paeth_predictor_4x16_ssse3, aom_paeth_predictor_4x4_ssse3,
    aom_paeth_predictor_4x8_ssse3, aom_paeth_predictor_64x16_ssse3,
    aom_paeth_predictor_64x32_ssse3, aom_paeth_predictor_64x64_ssse3,
    aom_paeth_predictor_8x16_ssse3, aom_paeth_predictor_8x32_ssse3, aom_paeth_predictor_8x4_ssse3,
    aom_paeth_predictor_8x8_ssse3, aom_smooth_h_predictor_16x16_ssse3,
    aom_smooth_h_predictor_16x32_ssse3, aom_smooth_h_predictor_16x4_ssse3,
    aom_smooth_h_predictor_16x64_ssse3, aom_smooth_h_predictor_16x8_ssse3,
    aom_smooth_h_predictor_32x16_ssse3, aom_smooth_h_predictor_32x32_ssse3,
    aom_smooth_h_predictor_32x64_ssse3, aom_smooth_h_predictor_32x8_ssse3,
    aom_smooth_h_predictor_4x16_ssse3, aom_smooth_h_predictor_4x4_ssse3,
    aom_smooth_h_predictor_4x8_ssse3, aom_smooth_h_predictor_64x16_ssse3,
    aom_smooth_h_predictor_64x32_ssse3, aom_smooth_h_predictor_64x64_ssse3,
    aom_smooth_h_predictor_8x16_ssse3, aom_smooth_h_predictor_8x32_ssse3,
    aom_smooth_h_predictor_8x4_ssse3, aom_smooth_h_predictor_8x8_ssse3,
    aom_smooth_predictor_16x16_ssse3, aom_smooth_predictor_16x32_ssse3,
    aom_smooth_predictor_16x4_ssse3, aom_smooth_predictor_16x64_ssse3,
    aom_smooth_predictor_16x8_ssse3, aom_smooth_predictor_32x16_ssse3,
    aom_smooth_predictor_32x32_ssse3, aom_smooth_predictor_32x64_ssse3,
    aom_smooth_predictor_32x8_ssse3, aom_smooth_predictor_4x16_ssse3,
    aom_smooth_predictor_4x4_ssse3, aom_smooth_predictor_4x8_ssse3,
    aom_smooth_predictor_64x16_ssse3, aom_smooth_predictor_64x32_ssse3,
    aom_smooth_predictor_64x64_ssse3, aom_smooth_predictor_8x16_ssse3,
    aom_smooth_predictor_8x32_ssse3, aom_smooth_predictor_8x4_ssse3,
    aom_smooth_predictor_8x8_ssse3, aom_smooth_v_predictor_16x16_ssse3,
    aom_smooth_v_predictor_16x32_ssse3, aom_smooth_v_predictor_16x4_ssse3,
    aom_smooth_v_predictor_16x64_ssse3, aom_smooth_v_predictor_16x8_ssse3,
    aom_smooth_v_predictor_32x16_ssse3, aom_smooth_v_predictor_32x32_ssse3,
    aom_smooth_v_predictor_32x64_ssse3, aom_smooth_v_predictor_32x8_ssse3,
    aom_smooth_v_predictor_4x16_ssse3, aom_smooth_v_predictor_4x4_ssse3,
    aom_smooth_v_predictor_4x8_ssse3, aom_smooth_v_predictor_64x16_ssse3,
    aom_smooth_v_predictor_64x32_ssse3, aom_smooth_v_predictor_64x64_ssse3,
    aom_smooth_v_predictor_8x16_ssse3, aom_smooth_v_predictor_8x32_ssse3,
    aom_smooth_v_predictor_8x4_ssse3, aom_smooth_v_predictor_8x8_ssse3,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__loopfilter_avx2::{
    aom_lpf_horizontal_14_quad_avx2, aom_lpf_horizontal_6_quad_avx2,
    aom_lpf_horizontal_8_quad_avx2, aom_lpf_vertical_14_quad_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__loopfilter_sse2::{
    aom_lpf_horizontal_14_dual_sse2, aom_lpf_horizontal_14_quad_sse2, aom_lpf_horizontal_14_sse2,
    aom_lpf_horizontal_4_dual_sse2, aom_lpf_horizontal_4_quad_sse2, aom_lpf_horizontal_4_sse2,
    aom_lpf_horizontal_6_dual_sse2, aom_lpf_horizontal_6_quad_sse2, aom_lpf_horizontal_6_sse2,
    aom_lpf_horizontal_8_dual_sse2, aom_lpf_horizontal_8_quad_sse2, aom_lpf_horizontal_8_sse2,
    aom_lpf_vertical_14_dual_sse2, aom_lpf_vertical_14_quad_sse2, aom_lpf_vertical_14_sse2,
    aom_lpf_vertical_4_dual_sse2, aom_lpf_vertical_4_quad_sse2, aom_lpf_vertical_4_sse2,
    aom_lpf_vertical_6_dual_sse2, aom_lpf_vertical_6_quad_sse2, aom_lpf_vertical_6_sse2,
    aom_lpf_vertical_8_dual_sse2, aom_lpf_vertical_8_quad_sse2, aom_lpf_vertical_8_sse2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__quantize_avx2::{
    aom_quantize_b_32x32_avx2, aom_quantize_b_64x64_avx2, aom_quantize_b_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__quantize_sse2::aom_quantize_b_sse2;
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__quantize_ssse3::aom_quantize_b_64x64_ssse3;
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__sse_avx2::{aom_highbd_sse_avx2, aom_sse_avx2};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__sse_sse4::{aom_highbd_sse_sse4_1, aom_sse_sse4_1};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__subtract_avx2::aom_subtract_block_avx2;
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__sum_squares_avx2::{
    aom_sum_squares_2d_i16_avx2, aom_sum_sse_2d_i16_avx2, aom_var_2d_u16_avx2, aom_var_2d_u8_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__sum_squares_sse2::{
    aom_sum_squares_2d_i16_sse2, aom_sum_squares_i16_sse2, aom_sum_sse_2d_i16_sse2,
    aom_var_2d_u16_sse2, aom_var_2d_u8_sse2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__variance_avx2::{
    aom_get_var_sse_sum_16x16_dual_avx2, aom_get_var_sse_sum_8x8_quad_avx2, aom_mse16x16_avx2,
    aom_mse_16xh_16bit_avx2, aom_mse_wxh_16bit_avx2, aom_variance128x128_avx2,
    aom_variance128x64_avx2, aom_variance16x16_avx2, aom_variance16x32_avx2, aom_variance16x4_avx2,
    aom_variance16x64_avx2, aom_variance16x8_avx2, aom_variance32x16_avx2, aom_variance32x32_avx2,
    aom_variance32x64_avx2, aom_variance32x8_avx2, aom_variance64x128_avx2, aom_variance64x16_avx2,
    aom_variance64x32_avx2, aom_variance64x64_avx2,
};
#[cfg(target_arch = "x86_64")]
use crate::simd::aom_dsp__x86__variance_sse2::{
    aom_get_var_sse_sum_16x16_dual_sse2, aom_get_var_sse_sum_8x8_quad_sse2, aom_mse16x16_sse2,
    aom_mse16x8_sse2, aom_mse8x16_sse2, aom_mse8x8_sse2, aom_mse_16xh_16bit_sse2,
    aom_mse_wxh_16bit_sse2, aom_variance128x128_sse2, aom_variance128x64_sse2,
    aom_variance16x16_sse2, aom_variance16x32_sse2, aom_variance16x4_sse2, aom_variance16x64_sse2,
    aom_variance16x8_sse2, aom_variance32x16_sse2, aom_variance32x32_sse2, aom_variance32x64_sse2,
    aom_variance32x8_sse2, aom_variance4x16_sse2, aom_variance4x4_sse2, aom_variance4x8_sse2,
    aom_variance64x128_sse2, aom_variance64x16_sse2, aom_variance64x32_sse2,
    aom_variance64x64_sse2, aom_variance8x16_sse2, aom_variance8x32_sse2, aom_variance8x4_sse2,
    aom_variance8x8_sse2,
};
#[cfg(target_arch = "aarch64")]
use crate::simd::aom_ports__aarch64_cpudetect::aom_arm_cpu_caps;
#[cfg(target_arch = "aarch64")]
use crate::simd::av1__encoder__arm__quantize_neon::{
    aom_quantize_b_32x32_neon, aom_quantize_b_64x64_neon, aom_quantize_b_neon,
};
use crate::types::*;
#[cfg(target_arch = "x86_64")]
use libc::{getenv, strtol, strtoul};

#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_16x16"
)]
pub static mut aom_dc_128_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_16x32"
)]
pub static mut aom_dc_128_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_16x4"
)]
pub static mut aom_dc_128_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_16x64"
)]
pub static mut aom_dc_128_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_16x8"
)]
pub static mut aom_dc_128_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_32x16"
)]
pub static mut aom_dc_128_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_32x32"
)]
pub static mut aom_dc_128_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_32x64"
)]
pub static mut aom_dc_128_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_32x8"
)]
pub static mut aom_dc_128_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_4x16"
)]
pub static mut aom_dc_128_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_4x4"
)]
pub static mut aom_dc_128_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_4x8"
)]
pub static mut aom_dc_128_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_64x16"
)]
pub static mut aom_dc_128_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_64x32"
)]
pub static mut aom_dc_128_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_64x64"
)]
pub static mut aom_dc_128_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_8x16"
)]
pub static mut aom_dc_128_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_8x32"
)]
pub static mut aom_dc_128_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_8x4"
)]
pub static mut aom_dc_128_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_128_predictor_8x8"
)]
pub static mut aom_dc_128_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_16x16"
)]
pub static mut aom_dc_left_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_16x32"
)]
pub static mut aom_dc_left_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_16x4"
)]
pub static mut aom_dc_left_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_16x64"
)]
pub static mut aom_dc_left_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_16x8"
)]
pub static mut aom_dc_left_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_32x16"
)]
pub static mut aom_dc_left_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_32x32"
)]
pub static mut aom_dc_left_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_32x64"
)]
pub static mut aom_dc_left_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_32x8"
)]
pub static mut aom_dc_left_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_4x16"
)]
pub static mut aom_dc_left_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_4x4"
)]
pub static mut aom_dc_left_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_4x8"
)]
pub static mut aom_dc_left_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_64x16"
)]
pub static mut aom_dc_left_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_64x32"
)]
pub static mut aom_dc_left_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_64x64"
)]
pub static mut aom_dc_left_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_8x16"
)]
pub static mut aom_dc_left_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_8x32"
)]
pub static mut aom_dc_left_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_8x4"
)]
pub static mut aom_dc_left_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_left_predictor_8x8"
)]
pub static mut aom_dc_left_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_16x16"
)]
pub static mut aom_dc_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_16x32"
)]
pub static mut aom_dc_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_dc_predictor_16x4")]
pub static mut aom_dc_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_16x64"
)]
pub static mut aom_dc_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_dc_predictor_16x8")]
pub static mut aom_dc_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_32x16"
)]
pub static mut aom_dc_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_32x32"
)]
pub static mut aom_dc_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_32x64"
)]
pub static mut aom_dc_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_dc_predictor_32x8")]
pub static mut aom_dc_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_dc_predictor_4x16")]
pub static mut aom_dc_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_dc_predictor_4x4")]
pub static mut aom_dc_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_dc_predictor_4x8")]
pub static mut aom_dc_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_64x16"
)]
pub static mut aom_dc_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_64x32"
)]
pub static mut aom_dc_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_predictor_64x64"
)]
pub static mut aom_dc_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_dc_predictor_8x16")]
pub static mut aom_dc_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_dc_predictor_8x32")]
pub static mut aom_dc_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_dc_predictor_8x4")]
pub static mut aom_dc_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_dc_predictor_8x8")]
pub static mut aom_dc_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_16x16"
)]
pub static mut aom_dc_top_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_16x32"
)]
pub static mut aom_dc_top_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_16x4"
)]
pub static mut aom_dc_top_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_16x64"
)]
pub static mut aom_dc_top_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_16x8"
)]
pub static mut aom_dc_top_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_32x16"
)]
pub static mut aom_dc_top_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_32x32"
)]
pub static mut aom_dc_top_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_32x64"
)]
pub static mut aom_dc_top_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_32x8"
)]
pub static mut aom_dc_top_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_4x16"
)]
pub static mut aom_dc_top_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_4x4"
)]
pub static mut aom_dc_top_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_4x8"
)]
pub static mut aom_dc_top_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_64x16"
)]
pub static mut aom_dc_top_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_64x32"
)]
pub static mut aom_dc_top_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_64x64"
)]
pub static mut aom_dc_top_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_8x16"
)]
pub static mut aom_dc_top_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_8x32"
)]
pub static mut aom_dc_top_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_8x4"
)]
pub static mut aom_dc_top_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_dc_top_predictor_8x8"
)]
pub static mut aom_dc_top_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_blk_sse_sum")]
pub static mut aom_get_blk_sse_sum: Option<
    unsafe extern "C-unwind" fn(*const i16, i32, i32, i32, *mut i32, *mut i64) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_get_var_sse_sum_16x16_dual"
)]
pub static mut aom_get_var_sse_sum_16x16_dual: Option<
    unsafe extern "C-unwind" fn(
        *const u8,
        i32,
        *const u8,
        i32,
        *mut u32,
        *mut u32,
        *mut i32,
        *mut u32,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_get_var_sse_sum_8x8_quad"
)]
pub static mut aom_get_var_sse_sum_8x8_quad: Option<
    unsafe extern "C-unwind" fn(
        *const u8,
        i32,
        *const u8,
        i32,
        *mut u32,
        *mut i32,
        *mut u32,
        *mut i32,
        *mut u32,
    ) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_16x16")]
pub static mut aom_h_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_16x32")]
pub static mut aom_h_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_16x4")]
pub static mut aom_h_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_16x64")]
pub static mut aom_h_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_16x8")]
pub static mut aom_h_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_32x16")]
pub static mut aom_h_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_32x32")]
pub static mut aom_h_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_32x64")]
pub static mut aom_h_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_32x8")]
pub static mut aom_h_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_4x16")]
pub static mut aom_h_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_4x4")]
pub static mut aom_h_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_4x8")]
pub static mut aom_h_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_64x16")]
pub static mut aom_h_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_64x32")]
pub static mut aom_h_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_64x64")]
pub static mut aom_h_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_8x16")]
pub static mut aom_h_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_8x32")]
pub static mut aom_h_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_8x4")]
pub static mut aom_h_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_h_predictor_8x8")]
pub static mut aom_h_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_hadamard_16x16")]
pub static mut aom_hadamard_16x16: Option<
    unsafe extern "C-unwind" fn(*const i16, isize, *mut tran_low_t) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_hadamard_32x32")]
pub static mut aom_hadamard_32x32: Option<
    unsafe extern "C-unwind" fn(*const i16, isize, *mut tran_low_t) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_hadamard_4x4")]
pub static mut aom_hadamard_4x4: Option<
    unsafe extern "C-unwind" fn(*const i16, isize, *mut tran_low_t) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_hadamard_8x8")]
pub static mut aom_hadamard_8x8: Option<
    unsafe extern "C-unwind" fn(*const i16, isize, *mut tran_low_t) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_hadamard_lp_16x16")]
pub static mut aom_hadamard_lp_16x16: Option<
    unsafe extern "C-unwind" fn(*const i16, isize, *mut i16) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_hadamard_lp_8x8")]
pub static mut aom_hadamard_lp_8x8: Option<
    unsafe extern "C-unwind" fn(*const i16, isize, *mut i16) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_hadamard_lp_8x8_dual"
)]
pub static mut aom_hadamard_lp_8x8_dual: Option<
    unsafe extern "C-unwind" fn(*const i16, isize, *mut i16) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_mse16x16"
)]
pub static mut aom_highbd_10_mse16x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_10_mse16x8")]
pub static mut aom_highbd_10_mse16x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_10_mse8x16")]
pub static mut aom_highbd_10_mse8x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_10_mse8x8")]
pub static mut aom_highbd_10_mse8x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance128x128"
)]
pub static mut aom_highbd_10_variance128x128: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance128x64"
)]
pub static mut aom_highbd_10_variance128x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance16x16"
)]
pub static mut aom_highbd_10_variance16x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance16x32"
)]
pub static mut aom_highbd_10_variance16x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance16x4"
)]
pub static mut aom_highbd_10_variance16x4: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance16x64"
)]
pub static mut aom_highbd_10_variance16x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance16x8"
)]
pub static mut aom_highbd_10_variance16x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance32x16"
)]
pub static mut aom_highbd_10_variance32x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance32x32"
)]
pub static mut aom_highbd_10_variance32x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance32x64"
)]
pub static mut aom_highbd_10_variance32x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance32x8"
)]
pub static mut aom_highbd_10_variance32x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance4x16"
)]
pub static mut aom_highbd_10_variance4x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance4x4"
)]
pub static mut aom_highbd_10_variance4x4: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance4x8"
)]
pub static mut aom_highbd_10_variance4x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance64x128"
)]
pub static mut aom_highbd_10_variance64x128: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance64x16"
)]
pub static mut aom_highbd_10_variance64x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance64x32"
)]
pub static mut aom_highbd_10_variance64x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance64x64"
)]
pub static mut aom_highbd_10_variance64x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance8x16"
)]
pub static mut aom_highbd_10_variance8x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance8x32"
)]
pub static mut aom_highbd_10_variance8x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance8x4"
)]
pub static mut aom_highbd_10_variance8x4: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_10_variance8x8"
)]
pub static mut aom_highbd_10_variance8x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_mse16x16"
)]
pub static mut aom_highbd_12_mse16x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_12_mse16x8")]
pub static mut aom_highbd_12_mse16x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_12_mse8x16")]
pub static mut aom_highbd_12_mse8x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_12_mse8x8")]
pub static mut aom_highbd_12_mse8x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance128x128"
)]
pub static mut aom_highbd_12_variance128x128: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance128x64"
)]
pub static mut aom_highbd_12_variance128x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance16x16"
)]
pub static mut aom_highbd_12_variance16x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance16x32"
)]
pub static mut aom_highbd_12_variance16x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance16x4"
)]
pub static mut aom_highbd_12_variance16x4: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance16x64"
)]
pub static mut aom_highbd_12_variance16x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance16x8"
)]
pub static mut aom_highbd_12_variance16x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance32x16"
)]
pub static mut aom_highbd_12_variance32x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance32x32"
)]
pub static mut aom_highbd_12_variance32x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance32x64"
)]
pub static mut aom_highbd_12_variance32x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance32x8"
)]
pub static mut aom_highbd_12_variance32x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance4x16"
)]
pub static mut aom_highbd_12_variance4x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance4x4"
)]
pub static mut aom_highbd_12_variance4x4: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance4x8"
)]
pub static mut aom_highbd_12_variance4x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance64x128"
)]
pub static mut aom_highbd_12_variance64x128: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance64x16"
)]
pub static mut aom_highbd_12_variance64x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance64x32"
)]
pub static mut aom_highbd_12_variance64x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance64x64"
)]
pub static mut aom_highbd_12_variance64x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance8x16"
)]
pub static mut aom_highbd_12_variance8x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance8x32"
)]
pub static mut aom_highbd_12_variance8x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance8x4"
)]
pub static mut aom_highbd_12_variance8x4: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_12_variance8x8"
)]
pub static mut aom_highbd_12_variance8x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_8_mse16x16")]
pub static mut aom_highbd_8_mse16x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_8_mse16x8")]
pub static mut aom_highbd_8_mse16x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_8_mse8x16")]
pub static mut aom_highbd_8_mse8x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_8_mse8x8")]
pub static mut aom_highbd_8_mse8x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance128x128"
)]
pub static mut aom_highbd_8_variance128x128: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance128x64"
)]
pub static mut aom_highbd_8_variance128x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance16x16"
)]
pub static mut aom_highbd_8_variance16x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance16x32"
)]
pub static mut aom_highbd_8_variance16x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance16x4"
)]
pub static mut aom_highbd_8_variance16x4: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance16x64"
)]
pub static mut aom_highbd_8_variance16x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance16x8"
)]
pub static mut aom_highbd_8_variance16x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance32x16"
)]
pub static mut aom_highbd_8_variance32x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance32x32"
)]
pub static mut aom_highbd_8_variance32x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance32x64"
)]
pub static mut aom_highbd_8_variance32x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance32x8"
)]
pub static mut aom_highbd_8_variance32x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance4x16"
)]
pub static mut aom_highbd_8_variance4x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance4x4"
)]
pub static mut aom_highbd_8_variance4x4: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance4x8"
)]
pub static mut aom_highbd_8_variance4x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance64x128"
)]
pub static mut aom_highbd_8_variance64x128: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance64x16"
)]
pub static mut aom_highbd_8_variance64x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance64x32"
)]
pub static mut aom_highbd_8_variance64x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance64x64"
)]
pub static mut aom_highbd_8_variance64x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance8x16"
)]
pub static mut aom_highbd_8_variance8x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance8x32"
)]
pub static mut aom_highbd_8_variance8x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance8x4"
)]
pub static mut aom_highbd_8_variance8x4: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_8_variance8x8"
)]
pub static mut aom_highbd_8_variance8x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_16x16"
)]
pub static mut aom_highbd_dc_128_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_16x32"
)]
pub static mut aom_highbd_dc_128_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_16x4"
)]
pub static mut aom_highbd_dc_128_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_16x64"
)]
pub static mut aom_highbd_dc_128_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_16x8"
)]
pub static mut aom_highbd_dc_128_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_32x16"
)]
pub static mut aom_highbd_dc_128_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_32x32"
)]
pub static mut aom_highbd_dc_128_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_32x64"
)]
pub static mut aom_highbd_dc_128_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_32x8"
)]
pub static mut aom_highbd_dc_128_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_4x16"
)]
pub static mut aom_highbd_dc_128_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_4x4"
)]
pub static mut aom_highbd_dc_128_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_4x8"
)]
pub static mut aom_highbd_dc_128_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_64x16"
)]
pub static mut aom_highbd_dc_128_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_64x32"
)]
pub static mut aom_highbd_dc_128_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_64x64"
)]
pub static mut aom_highbd_dc_128_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_8x16"
)]
pub static mut aom_highbd_dc_128_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_8x32"
)]
pub static mut aom_highbd_dc_128_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_8x4"
)]
pub static mut aom_highbd_dc_128_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_128_predictor_8x8"
)]
pub static mut aom_highbd_dc_128_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_16x16"
)]
pub static mut aom_highbd_dc_left_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_16x32"
)]
pub static mut aom_highbd_dc_left_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_16x4"
)]
pub static mut aom_highbd_dc_left_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_16x64"
)]
pub static mut aom_highbd_dc_left_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_16x8"
)]
pub static mut aom_highbd_dc_left_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_32x16"
)]
pub static mut aom_highbd_dc_left_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_32x32"
)]
pub static mut aom_highbd_dc_left_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_32x64"
)]
pub static mut aom_highbd_dc_left_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_32x8"
)]
pub static mut aom_highbd_dc_left_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_4x16"
)]
pub static mut aom_highbd_dc_left_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_4x4"
)]
pub static mut aom_highbd_dc_left_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_4x8"
)]
pub static mut aom_highbd_dc_left_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_64x16"
)]
pub static mut aom_highbd_dc_left_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_64x32"
)]
pub static mut aom_highbd_dc_left_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_64x64"
)]
pub static mut aom_highbd_dc_left_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_8x16"
)]
pub static mut aom_highbd_dc_left_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_8x32"
)]
pub static mut aom_highbd_dc_left_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_8x4"
)]
pub static mut aom_highbd_dc_left_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_left_predictor_8x8"
)]
pub static mut aom_highbd_dc_left_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_16x16"
)]
pub static mut aom_highbd_dc_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_16x32"
)]
pub static mut aom_highbd_dc_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_16x4"
)]
pub static mut aom_highbd_dc_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_16x64"
)]
pub static mut aom_highbd_dc_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_16x8"
)]
pub static mut aom_highbd_dc_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_32x16"
)]
pub static mut aom_highbd_dc_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_32x32"
)]
pub static mut aom_highbd_dc_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_32x64"
)]
pub static mut aom_highbd_dc_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_32x8"
)]
pub static mut aom_highbd_dc_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_4x16"
)]
pub static mut aom_highbd_dc_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_4x4"
)]
pub static mut aom_highbd_dc_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_4x8"
)]
pub static mut aom_highbd_dc_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_64x16"
)]
pub static mut aom_highbd_dc_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_64x32"
)]
pub static mut aom_highbd_dc_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_64x64"
)]
pub static mut aom_highbd_dc_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_8x16"
)]
pub static mut aom_highbd_dc_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_8x32"
)]
pub static mut aom_highbd_dc_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_8x4"
)]
pub static mut aom_highbd_dc_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_predictor_8x8"
)]
pub static mut aom_highbd_dc_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_16x16"
)]
pub static mut aom_highbd_dc_top_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_16x32"
)]
pub static mut aom_highbd_dc_top_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_16x4"
)]
pub static mut aom_highbd_dc_top_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_16x64"
)]
pub static mut aom_highbd_dc_top_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_16x8"
)]
pub static mut aom_highbd_dc_top_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_32x16"
)]
pub static mut aom_highbd_dc_top_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_32x32"
)]
pub static mut aom_highbd_dc_top_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_32x64"
)]
pub static mut aom_highbd_dc_top_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_32x8"
)]
pub static mut aom_highbd_dc_top_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_4x16"
)]
pub static mut aom_highbd_dc_top_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_4x4"
)]
pub static mut aom_highbd_dc_top_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_4x8"
)]
pub static mut aom_highbd_dc_top_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_64x16"
)]
pub static mut aom_highbd_dc_top_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_64x32"
)]
pub static mut aom_highbd_dc_top_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_64x64"
)]
pub static mut aom_highbd_dc_top_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_8x16"
)]
pub static mut aom_highbd_dc_top_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_8x32"
)]
pub static mut aom_highbd_dc_top_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_8x4"
)]
pub static mut aom_highbd_dc_top_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_dc_top_predictor_8x8"
)]
pub static mut aom_highbd_dc_top_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_16x16"
)]
pub static mut aom_highbd_h_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_16x32"
)]
pub static mut aom_highbd_h_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_16x4"
)]
pub static mut aom_highbd_h_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_16x64"
)]
pub static mut aom_highbd_h_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_16x8"
)]
pub static mut aom_highbd_h_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_32x16"
)]
pub static mut aom_highbd_h_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_32x32"
)]
pub static mut aom_highbd_h_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_32x64"
)]
pub static mut aom_highbd_h_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_32x8"
)]
pub static mut aom_highbd_h_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_4x16"
)]
pub static mut aom_highbd_h_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_4x4"
)]
pub static mut aom_highbd_h_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_4x8"
)]
pub static mut aom_highbd_h_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_64x16"
)]
pub static mut aom_highbd_h_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_64x32"
)]
pub static mut aom_highbd_h_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_64x64"
)]
pub static mut aom_highbd_h_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_8x16"
)]
pub static mut aom_highbd_h_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_8x32"
)]
pub static mut aom_highbd_h_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_8x4"
)]
pub static mut aom_highbd_h_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_h_predictor_8x8"
)]
pub static mut aom_highbd_h_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_hadamard_16x16"
)]
pub static mut aom_highbd_hadamard_16x16: Option<
    unsafe extern "C-unwind" fn(*const i16, isize, *mut tran_low_t) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_hadamard_32x32"
)]
pub static mut aom_highbd_hadamard_32x32: Option<
    unsafe extern "C-unwind" fn(*const i16, isize, *mut tran_low_t) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_hadamard_8x8"
)]
pub static mut aom_highbd_hadamard_8x8: Option<
    unsafe extern "C-unwind" fn(*const i16, isize, *mut tran_low_t) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_14"
)]
pub static mut aom_highbd_lpf_horizontal_14: Option<
    unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, *const u8, *const u8, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_14_dual"
)]
pub static mut aom_highbd_lpf_horizontal_14_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u16,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        i32,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_4"
)]
pub static mut aom_highbd_lpf_horizontal_4: Option<
    unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, *const u8, *const u8, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_4_dual"
)]
pub static mut aom_highbd_lpf_horizontal_4_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u16,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        i32,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_6"
)]
pub static mut aom_highbd_lpf_horizontal_6: Option<
    unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, *const u8, *const u8, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_6_dual"
)]
pub static mut aom_highbd_lpf_horizontal_6_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u16,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        i32,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_8"
)]
pub static mut aom_highbd_lpf_horizontal_8: Option<
    unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, *const u8, *const u8, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_horizontal_8_dual"
)]
pub static mut aom_highbd_lpf_horizontal_8_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u16,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        i32,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_14"
)]
pub static mut aom_highbd_lpf_vertical_14: Option<
    unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, *const u8, *const u8, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_14_dual"
)]
pub static mut aom_highbd_lpf_vertical_14_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u16,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        i32,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_4"
)]
pub static mut aom_highbd_lpf_vertical_4: Option<
    unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, *const u8, *const u8, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_4_dual"
)]
pub static mut aom_highbd_lpf_vertical_4_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u16,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        i32,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_6"
)]
pub static mut aom_highbd_lpf_vertical_6: Option<
    unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, *const u8, *const u8, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_6_dual"
)]
pub static mut aom_highbd_lpf_vertical_6_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u16,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        i32,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_8"
)]
pub static mut aom_highbd_lpf_vertical_8: Option<
    unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, *const u8, *const u8, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_lpf_vertical_8_dual"
)]
pub static mut aom_highbd_lpf_vertical_8_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u16,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        i32,
    ) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_16x16"
)]
pub static mut aom_highbd_paeth_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_16x32"
)]
pub static mut aom_highbd_paeth_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_16x4"
)]
pub static mut aom_highbd_paeth_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_16x64"
)]
pub static mut aom_highbd_paeth_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_16x8"
)]
pub static mut aom_highbd_paeth_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_32x16"
)]
pub static mut aom_highbd_paeth_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_32x32"
)]
pub static mut aom_highbd_paeth_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_32x64"
)]
pub static mut aom_highbd_paeth_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_32x8"
)]
pub static mut aom_highbd_paeth_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_4x16"
)]
pub static mut aom_highbd_paeth_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_4x4"
)]
pub static mut aom_highbd_paeth_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_4x8"
)]
pub static mut aom_highbd_paeth_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_64x16"
)]
pub static mut aom_highbd_paeth_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_64x32"
)]
pub static mut aom_highbd_paeth_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_64x64"
)]
pub static mut aom_highbd_paeth_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_8x16"
)]
pub static mut aom_highbd_paeth_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_8x32"
)]
pub static mut aom_highbd_paeth_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_8x4"
)]
pub static mut aom_highbd_paeth_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_paeth_predictor_8x8"
)]
pub static mut aom_highbd_paeth_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_quantize_b")]
pub static mut aom_highbd_quantize_b: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        isize,
        *const i16,
        *const i16,
        *const i16,
        *const i16,
        *mut tran_low_t,
        *mut tran_low_t,
        *const i16,
        *mut u16,
        *const i16,
        *const i16,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_quantize_b_32x32"
)]
pub static mut aom_highbd_quantize_b_32x32: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        isize,
        *const i16,
        *const i16,
        *const i16,
        *const i16,
        *mut tran_low_t,
        *mut tran_low_t,
        *const i16,
        *mut u16,
        *const i16,
        *const i16,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_quantize_b_32x32_adaptive"
)]
pub static mut aom_highbd_quantize_b_32x32_adaptive: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        isize,
        *const i16,
        *const i16,
        *const i16,
        *const i16,
        *mut tran_low_t,
        *mut tran_low_t,
        *const i16,
        *mut u16,
        *const i16,
        *const i16,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_quantize_b_64x64"
)]
pub static mut aom_highbd_quantize_b_64x64: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        isize,
        *const i16,
        *const i16,
        *const i16,
        *const i16,
        *mut tran_low_t,
        *mut tran_low_t,
        *const i16,
        *mut u16,
        *const i16,
        *const i16,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_quantize_b_64x64_adaptive"
)]
pub static mut aom_highbd_quantize_b_64x64_adaptive: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        isize,
        *const i16,
        *const i16,
        *const i16,
        *const i16,
        *mut tran_low_t,
        *mut tran_low_t,
        *const i16,
        *mut u16,
        *const i16,
        *const i16,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_quantize_b_adaptive"
)]
pub static mut aom_highbd_quantize_b_adaptive: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        isize,
        *const i16,
        *const i16,
        *const i16,
        *const i16,
        *mut tran_low_t,
        *mut tran_low_t,
        *const i16,
        *mut u16,
        *const i16,
        *const i16,
    ) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_16x16"
)]
pub static mut aom_highbd_smooth_h_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_16x32"
)]
pub static mut aom_highbd_smooth_h_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_16x4"
)]
pub static mut aom_highbd_smooth_h_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_16x64"
)]
pub static mut aom_highbd_smooth_h_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_16x8"
)]
pub static mut aom_highbd_smooth_h_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_32x16"
)]
pub static mut aom_highbd_smooth_h_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_32x32"
)]
pub static mut aom_highbd_smooth_h_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_32x64"
)]
pub static mut aom_highbd_smooth_h_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_32x8"
)]
pub static mut aom_highbd_smooth_h_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_4x16"
)]
pub static mut aom_highbd_smooth_h_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_4x4"
)]
pub static mut aom_highbd_smooth_h_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_4x8"
)]
pub static mut aom_highbd_smooth_h_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_64x16"
)]
pub static mut aom_highbd_smooth_h_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_64x32"
)]
pub static mut aom_highbd_smooth_h_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_64x64"
)]
pub static mut aom_highbd_smooth_h_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_8x16"
)]
pub static mut aom_highbd_smooth_h_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_8x32"
)]
pub static mut aom_highbd_smooth_h_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_8x4"
)]
pub static mut aom_highbd_smooth_h_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_h_predictor_8x8"
)]
pub static mut aom_highbd_smooth_h_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_16x16"
)]
pub static mut aom_highbd_smooth_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_16x32"
)]
pub static mut aom_highbd_smooth_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_16x4"
)]
pub static mut aom_highbd_smooth_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_16x64"
)]
pub static mut aom_highbd_smooth_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_16x8"
)]
pub static mut aom_highbd_smooth_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_32x16"
)]
pub static mut aom_highbd_smooth_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_32x32"
)]
pub static mut aom_highbd_smooth_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_32x64"
)]
pub static mut aom_highbd_smooth_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_32x8"
)]
pub static mut aom_highbd_smooth_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_4x16"
)]
pub static mut aom_highbd_smooth_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_4x4"
)]
pub static mut aom_highbd_smooth_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_4x8"
)]
pub static mut aom_highbd_smooth_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_64x16"
)]
pub static mut aom_highbd_smooth_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_64x32"
)]
pub static mut aom_highbd_smooth_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_64x64"
)]
pub static mut aom_highbd_smooth_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_8x16"
)]
pub static mut aom_highbd_smooth_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_8x32"
)]
pub static mut aom_highbd_smooth_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_8x4"
)]
pub static mut aom_highbd_smooth_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_predictor_8x8"
)]
pub static mut aom_highbd_smooth_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_16x16"
)]
pub static mut aom_highbd_smooth_v_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_16x32"
)]
pub static mut aom_highbd_smooth_v_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_16x4"
)]
pub static mut aom_highbd_smooth_v_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_16x64"
)]
pub static mut aom_highbd_smooth_v_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_16x8"
)]
pub static mut aom_highbd_smooth_v_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_32x16"
)]
pub static mut aom_highbd_smooth_v_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_32x32"
)]
pub static mut aom_highbd_smooth_v_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_32x64"
)]
pub static mut aom_highbd_smooth_v_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_32x8"
)]
pub static mut aom_highbd_smooth_v_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_4x16"
)]
pub static mut aom_highbd_smooth_v_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_4x4"
)]
pub static mut aom_highbd_smooth_v_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_4x8"
)]
pub static mut aom_highbd_smooth_v_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_64x16"
)]
pub static mut aom_highbd_smooth_v_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_64x32"
)]
pub static mut aom_highbd_smooth_v_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_64x64"
)]
pub static mut aom_highbd_smooth_v_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_8x16"
)]
pub static mut aom_highbd_smooth_v_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_8x32"
)]
pub static mut aom_highbd_smooth_v_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_8x4"
)]
pub static mut aom_highbd_smooth_v_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_smooth_v_predictor_8x8"
)]
pub static mut aom_highbd_smooth_v_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sse")]
pub static mut aom_highbd_sse: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, i32, i32) -> i64,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_subtract_block"
)]
pub static mut aom_highbd_subtract_block: Option<
    unsafe extern "C-unwind" fn(
        i32,
        i32,
        *mut i16,
        isize,
        *const u8,
        isize,
        *const u8,
        isize,
    ) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_16x16"
)]
pub static mut aom_highbd_v_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_16x32"
)]
pub static mut aom_highbd_v_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_16x4"
)]
pub static mut aom_highbd_v_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_16x64"
)]
pub static mut aom_highbd_v_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_16x8"
)]
pub static mut aom_highbd_v_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_32x16"
)]
pub static mut aom_highbd_v_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_32x32"
)]
pub static mut aom_highbd_v_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_32x64"
)]
pub static mut aom_highbd_v_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_32x8"
)]
pub static mut aom_highbd_v_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_4x16"
)]
pub static mut aom_highbd_v_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_4x4"
)]
pub static mut aom_highbd_v_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_4x8"
)]
pub static mut aom_highbd_v_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_64x16"
)]
pub static mut aom_highbd_v_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_64x32"
)]
pub static mut aom_highbd_v_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_64x64"
)]
pub static mut aom_highbd_v_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_8x16"
)]
pub static mut aom_highbd_v_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_8x32"
)]
pub static mut aom_highbd_v_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_8x4"
)]
pub static mut aom_highbd_v_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_v_predictor_8x8"
)]
pub static mut aom_highbd_v_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_lpf_horizontal_14")]
pub static mut aom_lpf_horizontal_14: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_14_dual"
)]
pub static mut aom_lpf_horizontal_14_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u8,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_14_quad"
)]
pub static mut aom_lpf_horizontal_14_quad: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_lpf_horizontal_4")]
pub static mut aom_lpf_horizontal_4: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_4_dual"
)]
pub static mut aom_lpf_horizontal_4_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u8,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_4_quad"
)]
pub static mut aom_lpf_horizontal_4_quad: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_lpf_horizontal_6")]
pub static mut aom_lpf_horizontal_6: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_6_dual"
)]
pub static mut aom_lpf_horizontal_6_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u8,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_6_quad"
)]
pub static mut aom_lpf_horizontal_6_quad: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_lpf_horizontal_8")]
pub static mut aom_lpf_horizontal_8: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_8_dual"
)]
pub static mut aom_lpf_horizontal_8_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u8,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_horizontal_8_quad"
)]
pub static mut aom_lpf_horizontal_8_quad: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_lpf_vertical_14")]
pub static mut aom_lpf_vertical_14: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_14_dual"
)]
pub static mut aom_lpf_vertical_14_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u8,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_14_quad"
)]
pub static mut aom_lpf_vertical_14_quad: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_lpf_vertical_4")]
pub static mut aom_lpf_vertical_4: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_4_dual"
)]
pub static mut aom_lpf_vertical_4_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u8,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_4_quad"
)]
pub static mut aom_lpf_vertical_4_quad: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_lpf_vertical_6")]
pub static mut aom_lpf_vertical_6: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_6_dual"
)]
pub static mut aom_lpf_vertical_6_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u8,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_6_quad"
)]
pub static mut aom_lpf_vertical_6_quad: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_lpf_vertical_8")]
pub static mut aom_lpf_vertical_8: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_8_dual"
)]
pub static mut aom_lpf_vertical_8_dual: Option<
    unsafe extern "C-unwind" fn(
        *mut u8,
        i32,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
        *const u8,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lpf_vertical_8_quad"
)]
pub static mut aom_lpf_vertical_8_quad: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_mse16x16")]
pub static mut aom_mse16x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_mse16x8")]
pub static mut aom_mse16x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_mse8x16")]
pub static mut aom_mse8x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_mse8x8")]
pub static mut aom_mse8x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_mse_16xh_16bit")]
pub static mut aom_mse_16xh_16bit: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *mut u16, i32, i32) -> u64,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_mse_wxh_16bit")]
pub static mut aom_mse_wxh_16bit: Option<
    unsafe extern "C-unwind" fn(*mut u8, i32, *mut u16, i32, i32, i32) -> u64,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_mse_wxh_16bit_highbd"
)]
pub static mut aom_mse_wxh_16bit_highbd: Option<
    unsafe extern "C-unwind" fn(*mut u16, i32, *mut u16, i32, i32, i32) -> u64,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_16x16"
)]
pub static mut aom_paeth_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_16x32"
)]
pub static mut aom_paeth_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_16x4"
)]
pub static mut aom_paeth_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_16x64"
)]
pub static mut aom_paeth_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_16x8"
)]
pub static mut aom_paeth_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_32x16"
)]
pub static mut aom_paeth_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_32x32"
)]
pub static mut aom_paeth_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_32x64"
)]
pub static mut aom_paeth_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_32x8"
)]
pub static mut aom_paeth_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_4x16"
)]
pub static mut aom_paeth_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_4x4"
)]
pub static mut aom_paeth_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_4x8"
)]
pub static mut aom_paeth_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_64x16"
)]
pub static mut aom_paeth_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_64x32"
)]
pub static mut aom_paeth_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_64x64"
)]
pub static mut aom_paeth_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_8x16"
)]
pub static mut aom_paeth_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_8x32"
)]
pub static mut aom_paeth_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_8x4"
)]
pub static mut aom_paeth_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_paeth_predictor_8x8"
)]
pub static mut aom_paeth_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_quantize_b")]
pub static mut aom_quantize_b: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        isize,
        *const i16,
        *const i16,
        *const i16,
        *const i16,
        *mut tran_low_t,
        *mut tran_low_t,
        *const i16,
        *mut u16,
        *const i16,
        *const i16,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_quantize_b_32x32")]
pub static mut aom_quantize_b_32x32: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        isize,
        *const i16,
        *const i16,
        *const i16,
        *const i16,
        *mut tran_low_t,
        *mut tran_low_t,
        *const i16,
        *mut u16,
        *const i16,
        *const i16,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_quantize_b_64x64")]
pub static mut aom_quantize_b_64x64: Option<
    unsafe extern "C-unwind" fn(
        *const tran_low_t,
        isize,
        *const i16,
        *const i16,
        *const i16,
        *const i16,
        *mut tran_low_t,
        *mut tran_low_t,
        *const i16,
        *mut u16,
        *const i16,
        *const i16,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_16x16"
)]
pub static mut aom_smooth_h_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_16x32"
)]
pub static mut aom_smooth_h_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_16x4"
)]
pub static mut aom_smooth_h_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_16x64"
)]
pub static mut aom_smooth_h_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_16x8"
)]
pub static mut aom_smooth_h_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_32x16"
)]
pub static mut aom_smooth_h_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_32x32"
)]
pub static mut aom_smooth_h_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_32x64"
)]
pub static mut aom_smooth_h_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_32x8"
)]
pub static mut aom_smooth_h_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_4x16"
)]
pub static mut aom_smooth_h_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_4x4"
)]
pub static mut aom_smooth_h_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_4x8"
)]
pub static mut aom_smooth_h_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_64x16"
)]
pub static mut aom_smooth_h_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_64x32"
)]
pub static mut aom_smooth_h_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_64x64"
)]
pub static mut aom_smooth_h_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_8x16"
)]
pub static mut aom_smooth_h_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_8x32"
)]
pub static mut aom_smooth_h_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_8x4"
)]
pub static mut aom_smooth_h_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_h_predictor_8x8"
)]
pub static mut aom_smooth_h_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_16x16"
)]
pub static mut aom_smooth_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_16x32"
)]
pub static mut aom_smooth_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_16x4"
)]
pub static mut aom_smooth_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_16x64"
)]
pub static mut aom_smooth_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_16x8"
)]
pub static mut aom_smooth_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_32x16"
)]
pub static mut aom_smooth_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_32x32"
)]
pub static mut aom_smooth_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_32x64"
)]
pub static mut aom_smooth_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_32x8"
)]
pub static mut aom_smooth_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_4x16"
)]
pub static mut aom_smooth_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_4x4"
)]
pub static mut aom_smooth_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_4x8"
)]
pub static mut aom_smooth_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_64x16"
)]
pub static mut aom_smooth_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_64x32"
)]
pub static mut aom_smooth_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_64x64"
)]
pub static mut aom_smooth_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_8x16"
)]
pub static mut aom_smooth_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_8x32"
)]
pub static mut aom_smooth_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_8x4"
)]
pub static mut aom_smooth_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_predictor_8x8"
)]
pub static mut aom_smooth_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_16x16"
)]
pub static mut aom_smooth_v_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_16x32"
)]
pub static mut aom_smooth_v_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_16x4"
)]
pub static mut aom_smooth_v_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_16x64"
)]
pub static mut aom_smooth_v_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_16x8"
)]
pub static mut aom_smooth_v_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_32x16"
)]
pub static mut aom_smooth_v_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_32x32"
)]
pub static mut aom_smooth_v_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_32x64"
)]
pub static mut aom_smooth_v_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_32x8"
)]
pub static mut aom_smooth_v_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_4x16"
)]
pub static mut aom_smooth_v_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_4x4"
)]
pub static mut aom_smooth_v_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_4x8"
)]
pub static mut aom_smooth_v_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_64x16"
)]
pub static mut aom_smooth_v_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_64x32"
)]
pub static mut aom_smooth_v_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_64x64"
)]
pub static mut aom_smooth_v_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_8x16"
)]
pub static mut aom_smooth_v_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_8x32"
)]
pub static mut aom_smooth_v_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_8x4"
)]
pub static mut aom_smooth_v_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_smooth_v_predictor_8x8"
)]
pub static mut aom_smooth_v_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sse")]
pub static mut aom_sse: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, i32, i32) -> i64,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_subtract_block")]
pub static mut aom_subtract_block: Option<
    unsafe extern "C-unwind" fn(
        i32,
        i32,
        *mut i16,
        isize,
        *const u8,
        isize,
        *const u8,
        isize,
    ) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sum_squares_2d_i16"
)]
pub static mut aom_sum_squares_2d_i16: Option<
    unsafe extern "C-unwind" fn(*const i16, i32, i32, i32) -> u64,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sum_squares_i16")]
pub static mut aom_sum_squares_i16: Option<unsafe extern "C-unwind" fn(*const i16, u32) -> u64> =
    None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sum_sse_2d_i16")]
pub static mut aom_sum_sse_2d_i16: Option<
    unsafe extern "C-unwind" fn(*const i16, i32, i32, i32, *mut i32) -> u64,
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_16x16")]
pub static mut aom_v_predictor_16x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_16x32")]
pub static mut aom_v_predictor_16x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_16x4")]
pub static mut aom_v_predictor_16x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_16x64")]
pub static mut aom_v_predictor_16x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_16x8")]
pub static mut aom_v_predictor_16x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_32x16")]
pub static mut aom_v_predictor_32x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_32x32")]
pub static mut aom_v_predictor_32x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_32x64")]
pub static mut aom_v_predictor_32x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_32x8")]
pub static mut aom_v_predictor_32x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_4x16")]
pub static mut aom_v_predictor_4x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_4x4")]
pub static mut aom_v_predictor_4x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_4x8")]
pub static mut aom_v_predictor_4x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_64x16")]
pub static mut aom_v_predictor_64x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_64x32")]
pub static mut aom_v_predictor_64x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_64x64")]
pub static mut aom_v_predictor_64x64: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_8x16")]
pub static mut aom_v_predictor_8x16: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_8x32")]
pub static mut aom_v_predictor_8x32: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_8x4")]
pub static mut aom_v_predictor_8x4: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_v_predictor_8x8")]
pub static mut aom_v_predictor_8x8: Option<
    unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> (),
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_var_2d_u16")]
pub static mut aom_var_2d_u16: Option<unsafe extern "C-unwind" fn(*mut u8, i32, i32, i32) -> u64> =
    None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_var_2d_u8")]
pub static mut aom_var_2d_u8: Option<unsafe extern "C-unwind" fn(*mut u8, i32, i32, i32) -> u64> =
    None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance128x128")]
pub static mut aom_variance128x128: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance128x64")]
pub static mut aom_variance128x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance16x16")]
pub static mut aom_variance16x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance16x32")]
pub static mut aom_variance16x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance16x4")]
pub static mut aom_variance16x4: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance16x64")]
pub static mut aom_variance16x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance16x8")]
pub static mut aom_variance16x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance32x16")]
pub static mut aom_variance32x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance32x32")]
pub static mut aom_variance32x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance32x64")]
pub static mut aom_variance32x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance32x8")]
pub static mut aom_variance32x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance4x16")]
pub static mut aom_variance4x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance4x4")]
pub static mut aom_variance4x4: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance4x8")]
pub static mut aom_variance4x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance64x128")]
pub static mut aom_variance64x128: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance64x16")]
pub static mut aom_variance64x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance64x32")]
pub static mut aom_variance64x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance64x64")]
pub static mut aom_variance64x64: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance8x16")]
pub static mut aom_variance8x16: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance8x32")]
pub static mut aom_variance8x32: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance8x4")]
pub static mut aom_variance8x4: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_variance8x8")]
pub static mut aom_variance8x8: Option<
    unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *mut u32) -> u32,
> = None;
#[cfg(target_arch = "x86_64")]
#[inline]
unsafe extern "C-unwind" fn xgetbv() -> u64 {
    let ecx: u32 = 0 as u32;
    // XGETBV (0F 01 D0) through its intrinsic instead of the original's raw
    // opcode bytes (engine ADR-0044): the same instruction with ECX = 0,
    // returning EDX:EAX as one value as the original does.
    #[target_feature(enable = "xsave")]
    unsafe fn read_xcr(xcr: u32) -> u64 {
        core::arch::x86_64::_xgetbv(xcr)
    }
    // SAFETY: XGETBV needs CR4.OSXSAVE, which CPUID.1:ECX bit 27 (OSXSAVE)
    // reports and the OS can set only on a CPU with XSAVE, the feature
    // `read_xcr` enables. The original calls xgetbv() only inside its branch
    // that requires CPUID.1:ECX bits 27 and 28; the callers keep that branch.
    return read_xcr(ecx);
}
#[cfg(target_arch = "x86_64")]
#[inline]
unsafe extern "C-unwind" fn x86_simd_caps() -> i32 {
    let mut flags: u32 = 0 as u32;
    let mut mask: u32 = !(0 as u32);
    let mut max_cpuid_val: u32 = 0;
    let mut reg_eax: u32 = 0;
    let mut reg_ebx: u32 = 0;
    let mut reg_ecx: u32 = 0;
    let mut reg_edx: u32 = 0;
    let mut env: *mut core::ffi::c_char = 0 as *mut core::ffi::c_char;
    env = getenv(b"AOM_SIMD_CAPS\0" as *const u8 as *const core::ffi::c_char);
    if !env.is_null() && *env as i32 != 0 {
        return strtol(env, 0 as *mut *mut core::ffi::c_char, 0) as i32;
    }
    env = getenv(b"AOM_SIMD_CAPS_MASK\0" as *const u8 as *const core::ffi::c_char);
    if !env.is_null() && *env as i32 != 0 {
        mask = strtoul(env, 0 as *mut *mut core::ffi::c_char, 0) as u32;
    }
    let registers = core::arch::x86_64::__cpuid_count(0, 0);
    max_cpuid_val = registers.eax;
    reg_ebx = registers.ebx;
    reg_ecx = registers.ecx;
    reg_edx = registers.edx;
    if max_cpuid_val < 1 as u32 {
        return 0;
    }
    let registers = core::arch::x86_64::__cpuid_count(1, 0);
    reg_eax = registers.eax;
    reg_ebx = registers.ebx;
    reg_ecx = registers.ecx;
    reg_edx = registers.edx;
    flags |= (if reg_edx & (1 as u32) << 23 == (1 as u32) << 23 {
        HAS_MMX
    } else {
        0
    }) as u32;
    flags |= (if reg_edx & (1 as u32) << 25 == (1 as u32) << 25 {
        HAS_SSE
    } else {
        0
    }) as u32;
    flags |= (if reg_edx & (1 as u32) << 26 == (1 as u32) << 26 {
        HAS_SSE2
    } else {
        0
    }) as u32;
    flags |= (if reg_ecx & (1 as u32) << 0 == (1 as u32) << 0 {
        HAS_SSE3
    } else {
        0
    }) as u32;
    flags |= (if reg_ecx & (1 as u32) << 9 == (1 as u32) << 9 {
        HAS_SSSE3
    } else {
        0
    }) as u32;
    flags |= (if reg_ecx & (1 as u32) << 19 == (1 as u32) << 19 {
        HAS_SSE4_1
    } else {
        0
    }) as u32;
    flags |= (if reg_ecx & (1 as u32) << 20 == (1 as u32) << 20 {
        HAS_SSE4_2
    } else {
        0
    }) as u32;
    if reg_ecx & ((1 as u32) << 27 | (1 as u32) << 28) == (1 as u32) << 27 | (1 as u32) << 28 {
        if xgetbv() & 0x6 as u64 == 0x6 as u64 {
            flags |= HAS_AVX as u32;
            if max_cpuid_val >= 7 as u32 {
                let registers = core::arch::x86_64::__cpuid_count(7, 0);
                reg_eax = registers.eax;
                reg_ebx = registers.ebx;
                reg_ecx = registers.ecx;
                reg_edx = registers.edx;
                flags |= (if reg_ebx & (1 as u32) << 5 == (1 as u32) << 5 {
                    HAS_AVX2
                } else {
                    0
                }) as u32;
                if xgetbv() & 0xe6 as u64 == 0xe6 as u64 {
                    flags |= (if reg_ebx
                        & ((1 as u32) << 16
                            | (1 as u32) << 17
                            | (1 as u32) << 28
                            | (1 as u32) << 30
                            | (1 as u32) << 31)
                        == (1 as u32) << 16
                            | (1 as u32) << 17
                            | (1 as u32) << 28
                            | (1 as u32) << 30
                            | (1 as u32) << 31
                        && reg_ecx
                            & ((1 as u32) << 1
                                | (1 as u32) << 6
                                | (1 as u32) << 8
                                | (1 as u32) << 9
                                | (1 as u32) << 10
                                | (1 as u32) << 11
                                | (1 as u32) << 12
                                | (1 as u32) << 14)
                            == (1 as u32) << 1
                                | (1 as u32) << 6
                                | (1 as u32) << 8
                                | (1 as u32) << 9
                                | (1 as u32) << 10
                                | (1 as u32) << 11
                                | (1 as u32) << 12
                                | (1 as u32) << 14
                    {
                        HAS_AVX512
                    } else {
                        0
                    }) as u32;
                }
            }
        }
    }
    return (flags & mask) as i32;
}
#[cfg(target_arch = "aarch64")]
unsafe extern "C-unwind" fn setup_rtcd_internal() {
    let flags: i32 = aom_arm_cpu_caps();
    aom_dc_128_predictor_16x16 = Some(aom_dc_128_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_16x16 = Some(aom_dc_128_predictor_16x16_neon);
    }
    aom_dc_128_predictor_16x32 = Some(aom_dc_128_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_16x32 = Some(aom_dc_128_predictor_16x32_neon);
    }
    aom_dc_128_predictor_16x4 = Some(aom_dc_128_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_16x4 = Some(aom_dc_128_predictor_16x4_neon);
    }
    aom_dc_128_predictor_16x64 = Some(aom_dc_128_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_16x64 = Some(aom_dc_128_predictor_16x64_neon);
    }
    aom_dc_128_predictor_16x8 = Some(aom_dc_128_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_16x8 = Some(aom_dc_128_predictor_16x8_neon);
    }
    aom_dc_128_predictor_32x16 = Some(aom_dc_128_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_32x16 = Some(aom_dc_128_predictor_32x16_neon);
    }
    aom_dc_128_predictor_32x32 = Some(aom_dc_128_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_32x32 = Some(aom_dc_128_predictor_32x32_neon);
    }
    aom_dc_128_predictor_32x64 = Some(aom_dc_128_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_32x64 = Some(aom_dc_128_predictor_32x64_neon);
    }
    aom_dc_128_predictor_32x8 = Some(aom_dc_128_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_32x8 = Some(aom_dc_128_predictor_32x8_neon);
    }
    aom_dc_128_predictor_4x16 = Some(aom_dc_128_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_4x16 = Some(aom_dc_128_predictor_4x16_neon);
    }
    aom_dc_128_predictor_4x4 = Some(aom_dc_128_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_4x4 = Some(aom_dc_128_predictor_4x4_neon);
    }
    aom_dc_128_predictor_4x8 = Some(aom_dc_128_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_4x8 = Some(aom_dc_128_predictor_4x8_neon);
    }
    aom_dc_128_predictor_64x16 = Some(aom_dc_128_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_64x16 = Some(aom_dc_128_predictor_64x16_neon);
    }
    aom_dc_128_predictor_64x32 = Some(aom_dc_128_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_64x32 = Some(aom_dc_128_predictor_64x32_neon);
    }
    aom_dc_128_predictor_64x64 = Some(aom_dc_128_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_64x64 = Some(aom_dc_128_predictor_64x64_neon);
    }
    aom_dc_128_predictor_8x16 = Some(aom_dc_128_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_8x16 = Some(aom_dc_128_predictor_8x16_neon);
    }
    aom_dc_128_predictor_8x32 = Some(aom_dc_128_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_8x32 = Some(aom_dc_128_predictor_8x32_neon);
    }
    aom_dc_128_predictor_8x4 = Some(aom_dc_128_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_8x4 = Some(aom_dc_128_predictor_8x4_neon);
    }
    aom_dc_128_predictor_8x8 = Some(aom_dc_128_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_128_predictor_8x8 = Some(aom_dc_128_predictor_8x8_neon);
    }
    aom_dc_left_predictor_16x16 = Some(aom_dc_left_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_16x16 = Some(aom_dc_left_predictor_16x16_neon);
    }
    aom_dc_left_predictor_16x32 = Some(aom_dc_left_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_16x32 = Some(aom_dc_left_predictor_16x32_neon);
    }
    aom_dc_left_predictor_16x4 = Some(aom_dc_left_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_16x4 = Some(aom_dc_left_predictor_16x4_neon);
    }
    aom_dc_left_predictor_16x64 = Some(aom_dc_left_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_16x64 = Some(aom_dc_left_predictor_16x64_neon);
    }
    aom_dc_left_predictor_16x8 = Some(aom_dc_left_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_16x8 = Some(aom_dc_left_predictor_16x8_neon);
    }
    aom_dc_left_predictor_32x16 = Some(aom_dc_left_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_32x16 = Some(aom_dc_left_predictor_32x16_neon);
    }
    aom_dc_left_predictor_32x32 = Some(aom_dc_left_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_32x32 = Some(aom_dc_left_predictor_32x32_neon);
    }
    aom_dc_left_predictor_32x64 = Some(aom_dc_left_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_32x64 = Some(aom_dc_left_predictor_32x64_neon);
    }
    aom_dc_left_predictor_32x8 = Some(aom_dc_left_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_32x8 = Some(aom_dc_left_predictor_32x8_neon);
    }
    aom_dc_left_predictor_4x16 = Some(aom_dc_left_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_4x16 = Some(aom_dc_left_predictor_4x16_neon);
    }
    aom_dc_left_predictor_4x4 = Some(aom_dc_left_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_4x4 = Some(aom_dc_left_predictor_4x4_neon);
    }
    aom_dc_left_predictor_4x8 = Some(aom_dc_left_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_4x8 = Some(aom_dc_left_predictor_4x8_neon);
    }
    aom_dc_left_predictor_64x16 = Some(aom_dc_left_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_64x16 = Some(aom_dc_left_predictor_64x16_neon);
    }
    aom_dc_left_predictor_64x32 = Some(aom_dc_left_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_64x32 = Some(aom_dc_left_predictor_64x32_neon);
    }
    aom_dc_left_predictor_64x64 = Some(aom_dc_left_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_64x64 = Some(aom_dc_left_predictor_64x64_neon);
    }
    aom_dc_left_predictor_8x16 = Some(aom_dc_left_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_8x16 = Some(aom_dc_left_predictor_8x16_neon);
    }
    aom_dc_left_predictor_8x32 = Some(aom_dc_left_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_8x32 = Some(aom_dc_left_predictor_8x32_neon);
    }
    aom_dc_left_predictor_8x4 = Some(aom_dc_left_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_8x4 = Some(aom_dc_left_predictor_8x4_neon);
    }
    aom_dc_left_predictor_8x8 = Some(aom_dc_left_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_left_predictor_8x8 = Some(aom_dc_left_predictor_8x8_neon);
    }
    aom_dc_predictor_16x16 = Some(aom_dc_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_16x16 = Some(aom_dc_predictor_16x16_neon);
    }
    aom_dc_predictor_16x32 = Some(aom_dc_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_16x32 = Some(aom_dc_predictor_16x32_neon);
    }
    aom_dc_predictor_16x4 = Some(aom_dc_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_16x4 = Some(aom_dc_predictor_16x4_neon);
    }
    aom_dc_predictor_16x64 = Some(aom_dc_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_16x64 = Some(aom_dc_predictor_16x64_neon);
    }
    aom_dc_predictor_16x8 = Some(aom_dc_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_16x8 = Some(aom_dc_predictor_16x8_neon);
    }
    aom_dc_predictor_32x16 = Some(aom_dc_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_32x16 = Some(aom_dc_predictor_32x16_neon);
    }
    aom_dc_predictor_32x32 = Some(aom_dc_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_32x32 = Some(aom_dc_predictor_32x32_neon);
    }
    aom_dc_predictor_32x64 = Some(aom_dc_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_32x64 = Some(aom_dc_predictor_32x64_neon);
    }
    aom_dc_predictor_32x8 = Some(aom_dc_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_32x8 = Some(aom_dc_predictor_32x8_neon);
    }
    aom_dc_predictor_4x16 = Some(aom_dc_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_4x16 = Some(aom_dc_predictor_4x16_neon);
    }
    aom_dc_predictor_4x4 = Some(aom_dc_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_4x4 = Some(aom_dc_predictor_4x4_neon);
    }
    aom_dc_predictor_4x8 = Some(aom_dc_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_4x8 = Some(aom_dc_predictor_4x8_neon);
    }
    aom_dc_predictor_64x16 = Some(aom_dc_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_64x16 = Some(aom_dc_predictor_64x16_neon);
    }
    aom_dc_predictor_64x32 = Some(aom_dc_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_64x32 = Some(aom_dc_predictor_64x32_neon);
    }
    aom_dc_predictor_64x64 = Some(aom_dc_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_64x64 = Some(aom_dc_predictor_64x64_neon);
    }
    aom_dc_predictor_8x16 = Some(aom_dc_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_8x16 = Some(aom_dc_predictor_8x16_neon);
    }
    aom_dc_predictor_8x32 = Some(aom_dc_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_8x32 = Some(aom_dc_predictor_8x32_neon);
    }
    aom_dc_predictor_8x4 = Some(aom_dc_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_8x4 = Some(aom_dc_predictor_8x4_neon);
    }
    aom_dc_predictor_8x8 = Some(aom_dc_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_predictor_8x8 = Some(aom_dc_predictor_8x8_neon);
    }
    aom_dc_top_predictor_16x16 = Some(aom_dc_top_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_16x16 = Some(aom_dc_top_predictor_16x16_neon);
    }
    aom_dc_top_predictor_16x32 = Some(aom_dc_top_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_16x32 = Some(aom_dc_top_predictor_16x32_neon);
    }
    aom_dc_top_predictor_16x4 = Some(aom_dc_top_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_16x4 = Some(aom_dc_top_predictor_16x4_neon);
    }
    aom_dc_top_predictor_16x64 = Some(aom_dc_top_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_16x64 = Some(aom_dc_top_predictor_16x64_neon);
    }
    aom_dc_top_predictor_16x8 = Some(aom_dc_top_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_16x8 = Some(aom_dc_top_predictor_16x8_neon);
    }
    aom_dc_top_predictor_32x16 = Some(aom_dc_top_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_32x16 = Some(aom_dc_top_predictor_32x16_neon);
    }
    aom_dc_top_predictor_32x32 = Some(aom_dc_top_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_32x32 = Some(aom_dc_top_predictor_32x32_neon);
    }
    aom_dc_top_predictor_32x64 = Some(aom_dc_top_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_32x64 = Some(aom_dc_top_predictor_32x64_neon);
    }
    aom_dc_top_predictor_32x8 = Some(aom_dc_top_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_32x8 = Some(aom_dc_top_predictor_32x8_neon);
    }
    aom_dc_top_predictor_4x16 = Some(aom_dc_top_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_4x16 = Some(aom_dc_top_predictor_4x16_neon);
    }
    aom_dc_top_predictor_4x4 = Some(aom_dc_top_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_4x4 = Some(aom_dc_top_predictor_4x4_neon);
    }
    aom_dc_top_predictor_4x8 = Some(aom_dc_top_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_4x8 = Some(aom_dc_top_predictor_4x8_neon);
    }
    aom_dc_top_predictor_64x16 = Some(aom_dc_top_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_64x16 = Some(aom_dc_top_predictor_64x16_neon);
    }
    aom_dc_top_predictor_64x32 = Some(aom_dc_top_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_64x32 = Some(aom_dc_top_predictor_64x32_neon);
    }
    aom_dc_top_predictor_64x64 = Some(aom_dc_top_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_64x64 = Some(aom_dc_top_predictor_64x64_neon);
    }
    aom_dc_top_predictor_8x16 = Some(aom_dc_top_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_8x16 = Some(aom_dc_top_predictor_8x16_neon);
    }
    aom_dc_top_predictor_8x32 = Some(aom_dc_top_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_8x32 = Some(aom_dc_top_predictor_8x32_neon);
    }
    aom_dc_top_predictor_8x4 = Some(aom_dc_top_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_8x4 = Some(aom_dc_top_predictor_8x4_neon);
    }
    aom_dc_top_predictor_8x8 = Some(aom_dc_top_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_dc_top_predictor_8x8 = Some(aom_dc_top_predictor_8x8_neon);
    }
    aom_get_blk_sse_sum = Some(aom_get_blk_sse_sum_c);
    if flags & HAS_NEON != 0 {
        aom_get_blk_sse_sum = Some(aom_get_blk_sse_sum_neon);
    }
    aom_get_var_sse_sum_16x16_dual = Some(aom_get_var_sse_sum_16x16_dual_c);
    if flags & HAS_NEON != 0 {
        aom_get_var_sse_sum_16x16_dual = Some(aom_get_var_sse_sum_16x16_dual_neon);
    }
    aom_get_var_sse_sum_8x8_quad = Some(aom_get_var_sse_sum_8x8_quad_c);
    if flags & HAS_NEON != 0 {
        aom_get_var_sse_sum_8x8_quad = Some(aom_get_var_sse_sum_8x8_quad_neon);
    }
    aom_h_predictor_16x16 = Some(aom_h_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_16x16 = Some(aom_h_predictor_16x16_neon);
    }
    aom_h_predictor_16x32 = Some(aom_h_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_16x32 = Some(aom_h_predictor_16x32_neon);
    }
    aom_h_predictor_16x4 = Some(aom_h_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_16x4 = Some(aom_h_predictor_16x4_neon);
    }
    aom_h_predictor_16x64 = Some(aom_h_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_16x64 = Some(aom_h_predictor_16x64_neon);
    }
    aom_h_predictor_16x8 = Some(aom_h_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_16x8 = Some(aom_h_predictor_16x8_neon);
    }
    aom_h_predictor_32x16 = Some(aom_h_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_32x16 = Some(aom_h_predictor_32x16_neon);
    }
    aom_h_predictor_32x32 = Some(aom_h_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_32x32 = Some(aom_h_predictor_32x32_neon);
    }
    aom_h_predictor_32x64 = Some(aom_h_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_32x64 = Some(aom_h_predictor_32x64_neon);
    }
    aom_h_predictor_32x8 = Some(aom_h_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_32x8 = Some(aom_h_predictor_32x8_neon);
    }
    aom_h_predictor_4x16 = Some(aom_h_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_4x16 = Some(aom_h_predictor_4x16_neon);
    }
    aom_h_predictor_4x4 = Some(aom_h_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_4x4 = Some(aom_h_predictor_4x4_neon);
    }
    aom_h_predictor_4x8 = Some(aom_h_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_4x8 = Some(aom_h_predictor_4x8_neon);
    }
    aom_h_predictor_64x16 = Some(aom_h_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_64x16 = Some(aom_h_predictor_64x16_neon);
    }
    aom_h_predictor_64x32 = Some(aom_h_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_64x32 = Some(aom_h_predictor_64x32_neon);
    }
    aom_h_predictor_64x64 = Some(aom_h_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_64x64 = Some(aom_h_predictor_64x64_neon);
    }
    aom_h_predictor_8x16 = Some(aom_h_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_8x16 = Some(aom_h_predictor_8x16_neon);
    }
    aom_h_predictor_8x32 = Some(aom_h_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_8x32 = Some(aom_h_predictor_8x32_neon);
    }
    aom_h_predictor_8x4 = Some(aom_h_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_8x4 = Some(aom_h_predictor_8x4_neon);
    }
    aom_h_predictor_8x8 = Some(aom_h_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_h_predictor_8x8 = Some(aom_h_predictor_8x8_neon);
    }
    aom_hadamard_16x16 = Some(aom_hadamard_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_hadamard_16x16 = Some(aom_hadamard_16x16_neon);
    }
    aom_hadamard_32x32 = Some(aom_hadamard_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_hadamard_32x32 = Some(aom_hadamard_32x32_neon);
    }
    aom_hadamard_4x4 = Some(aom_hadamard_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_hadamard_4x4 = Some(aom_hadamard_4x4_neon);
    }
    aom_hadamard_8x8 = Some(aom_hadamard_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_hadamard_8x8 = Some(aom_hadamard_8x8_neon);
    }
    aom_hadamard_lp_16x16 = Some(aom_hadamard_lp_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_hadamard_lp_16x16 = Some(aom_hadamard_lp_16x16_neon);
    }
    aom_hadamard_lp_8x8 = Some(aom_hadamard_lp_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_hadamard_lp_8x8 = Some(aom_hadamard_lp_8x8_neon);
    }
    aom_hadamard_lp_8x8_dual = Some(aom_hadamard_lp_8x8_dual_c);
    if flags & HAS_NEON != 0 {
        aom_hadamard_lp_8x8_dual = Some(aom_hadamard_lp_8x8_dual_neon);
    }
    aom_highbd_10_mse16x16 = Some(aom_highbd_10_mse16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_mse16x16 = Some(aom_highbd_10_mse16x16_neon);
    }
    aom_highbd_10_mse16x8 = Some(aom_highbd_10_mse16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_mse16x8 = Some(aom_highbd_10_mse16x8_neon);
    }
    aom_highbd_10_mse8x16 = Some(aom_highbd_10_mse8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_mse8x16 = Some(aom_highbd_10_mse8x16_neon);
    }
    aom_highbd_10_mse8x8 = Some(aom_highbd_10_mse8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_mse8x8 = Some(aom_highbd_10_mse8x8_neon);
    }
    aom_highbd_10_variance128x128 = Some(aom_highbd_10_variance128x128_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance128x128 = Some(aom_highbd_10_variance128x128_neon);
    }
    aom_highbd_10_variance128x64 = Some(aom_highbd_10_variance128x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance128x64 = Some(aom_highbd_10_variance128x64_neon);
    }
    aom_highbd_10_variance16x16 = Some(aom_highbd_10_variance16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance16x16 = Some(aom_highbd_10_variance16x16_neon);
    }
    aom_highbd_10_variance16x32 = Some(aom_highbd_10_variance16x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance16x32 = Some(aom_highbd_10_variance16x32_neon);
    }
    aom_highbd_10_variance16x4 = Some(aom_highbd_10_variance16x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance16x4 = Some(aom_highbd_10_variance16x4_neon);
    }
    aom_highbd_10_variance16x64 = Some(aom_highbd_10_variance16x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance16x64 = Some(aom_highbd_10_variance16x64_neon);
    }
    aom_highbd_10_variance16x8 = Some(aom_highbd_10_variance16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance16x8 = Some(aom_highbd_10_variance16x8_neon);
    }
    aom_highbd_10_variance32x16 = Some(aom_highbd_10_variance32x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance32x16 = Some(aom_highbd_10_variance32x16_neon);
    }
    aom_highbd_10_variance32x32 = Some(aom_highbd_10_variance32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance32x32 = Some(aom_highbd_10_variance32x32_neon);
    }
    aom_highbd_10_variance32x64 = Some(aom_highbd_10_variance32x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance32x64 = Some(aom_highbd_10_variance32x64_neon);
    }
    aom_highbd_10_variance32x8 = Some(aom_highbd_10_variance32x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance32x8 = Some(aom_highbd_10_variance32x8_neon);
    }
    aom_highbd_10_variance4x16 = Some(aom_highbd_10_variance4x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance4x16 = Some(aom_highbd_10_variance4x16_neon);
    }
    aom_highbd_10_variance4x4 = Some(aom_highbd_10_variance4x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance4x4 = Some(aom_highbd_10_variance4x4_neon);
    }
    aom_highbd_10_variance4x8 = Some(aom_highbd_10_variance4x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance4x8 = Some(aom_highbd_10_variance4x8_neon);
    }
    aom_highbd_10_variance64x128 = Some(aom_highbd_10_variance64x128_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance64x128 = Some(aom_highbd_10_variance64x128_neon);
    }
    aom_highbd_10_variance64x16 = Some(aom_highbd_10_variance64x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance64x16 = Some(aom_highbd_10_variance64x16_neon);
    }
    aom_highbd_10_variance64x32 = Some(aom_highbd_10_variance64x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance64x32 = Some(aom_highbd_10_variance64x32_neon);
    }
    aom_highbd_10_variance64x64 = Some(aom_highbd_10_variance64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance64x64 = Some(aom_highbd_10_variance64x64_neon);
    }
    aom_highbd_10_variance8x16 = Some(aom_highbd_10_variance8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance8x16 = Some(aom_highbd_10_variance8x16_neon);
    }
    aom_highbd_10_variance8x32 = Some(aom_highbd_10_variance8x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance8x32 = Some(aom_highbd_10_variance8x32_neon);
    }
    aom_highbd_10_variance8x4 = Some(aom_highbd_10_variance8x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance8x4 = Some(aom_highbd_10_variance8x4_neon);
    }
    aom_highbd_10_variance8x8 = Some(aom_highbd_10_variance8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_10_variance8x8 = Some(aom_highbd_10_variance8x8_neon);
    }
    aom_highbd_12_mse16x16 = Some(aom_highbd_12_mse16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_mse16x16 = Some(aom_highbd_12_mse16x16_neon);
    }
    aom_highbd_12_mse16x8 = Some(aom_highbd_12_mse16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_mse16x8 = Some(aom_highbd_12_mse16x8_neon);
    }
    aom_highbd_12_mse8x16 = Some(aom_highbd_12_mse8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_mse8x16 = Some(aom_highbd_12_mse8x16_neon);
    }
    aom_highbd_12_mse8x8 = Some(aom_highbd_12_mse8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_mse8x8 = Some(aom_highbd_12_mse8x8_neon);
    }
    aom_highbd_12_variance128x128 = Some(aom_highbd_12_variance128x128_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance128x128 = Some(aom_highbd_12_variance128x128_neon);
    }
    aom_highbd_12_variance128x64 = Some(aom_highbd_12_variance128x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance128x64 = Some(aom_highbd_12_variance128x64_neon);
    }
    aom_highbd_12_variance16x16 = Some(aom_highbd_12_variance16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance16x16 = Some(aom_highbd_12_variance16x16_neon);
    }
    aom_highbd_12_variance16x32 = Some(aom_highbd_12_variance16x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance16x32 = Some(aom_highbd_12_variance16x32_neon);
    }
    aom_highbd_12_variance16x4 = Some(aom_highbd_12_variance16x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance16x4 = Some(aom_highbd_12_variance16x4_neon);
    }
    aom_highbd_12_variance16x64 = Some(aom_highbd_12_variance16x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance16x64 = Some(aom_highbd_12_variance16x64_neon);
    }
    aom_highbd_12_variance16x8 = Some(aom_highbd_12_variance16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance16x8 = Some(aom_highbd_12_variance16x8_neon);
    }
    aom_highbd_12_variance32x16 = Some(aom_highbd_12_variance32x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance32x16 = Some(aom_highbd_12_variance32x16_neon);
    }
    aom_highbd_12_variance32x32 = Some(aom_highbd_12_variance32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance32x32 = Some(aom_highbd_12_variance32x32_neon);
    }
    aom_highbd_12_variance32x64 = Some(aom_highbd_12_variance32x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance32x64 = Some(aom_highbd_12_variance32x64_neon);
    }
    aom_highbd_12_variance32x8 = Some(aom_highbd_12_variance32x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance32x8 = Some(aom_highbd_12_variance32x8_neon);
    }
    aom_highbd_12_variance4x16 = Some(aom_highbd_12_variance4x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance4x16 = Some(aom_highbd_12_variance4x16_neon);
    }
    aom_highbd_12_variance4x4 = Some(aom_highbd_12_variance4x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance4x4 = Some(aom_highbd_12_variance4x4_neon);
    }
    aom_highbd_12_variance4x8 = Some(aom_highbd_12_variance4x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance4x8 = Some(aom_highbd_12_variance4x8_neon);
    }
    aom_highbd_12_variance64x128 = Some(aom_highbd_12_variance64x128_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance64x128 = Some(aom_highbd_12_variance64x128_neon);
    }
    aom_highbd_12_variance64x16 = Some(aom_highbd_12_variance64x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance64x16 = Some(aom_highbd_12_variance64x16_neon);
    }
    aom_highbd_12_variance64x32 = Some(aom_highbd_12_variance64x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance64x32 = Some(aom_highbd_12_variance64x32_neon);
    }
    aom_highbd_12_variance64x64 = Some(aom_highbd_12_variance64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance64x64 = Some(aom_highbd_12_variance64x64_neon);
    }
    aom_highbd_12_variance8x16 = Some(aom_highbd_12_variance8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance8x16 = Some(aom_highbd_12_variance8x16_neon);
    }
    aom_highbd_12_variance8x32 = Some(aom_highbd_12_variance8x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance8x32 = Some(aom_highbd_12_variance8x32_neon);
    }
    aom_highbd_12_variance8x4 = Some(aom_highbd_12_variance8x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance8x4 = Some(aom_highbd_12_variance8x4_neon);
    }
    aom_highbd_12_variance8x8 = Some(aom_highbd_12_variance8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_12_variance8x8 = Some(aom_highbd_12_variance8x8_neon);
    }
    aom_highbd_8_mse16x16 = Some(aom_highbd_8_mse16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_mse16x16 = Some(aom_highbd_8_mse16x16_neon);
    }
    aom_highbd_8_mse16x8 = Some(aom_highbd_8_mse16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_mse16x8 = Some(aom_highbd_8_mse16x8_neon);
    }
    aom_highbd_8_mse8x16 = Some(aom_highbd_8_mse8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_mse8x16 = Some(aom_highbd_8_mse8x16_neon);
    }
    aom_highbd_8_mse8x8 = Some(aom_highbd_8_mse8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_mse8x8 = Some(aom_highbd_8_mse8x8_neon);
    }
    aom_highbd_8_variance128x128 = Some(aom_highbd_8_variance128x128_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance128x128 = Some(aom_highbd_8_variance128x128_neon);
    }
    aom_highbd_8_variance128x64 = Some(aom_highbd_8_variance128x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance128x64 = Some(aom_highbd_8_variance128x64_neon);
    }
    aom_highbd_8_variance16x16 = Some(aom_highbd_8_variance16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance16x16 = Some(aom_highbd_8_variance16x16_neon);
    }
    aom_highbd_8_variance16x32 = Some(aom_highbd_8_variance16x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance16x32 = Some(aom_highbd_8_variance16x32_neon);
    }
    aom_highbd_8_variance16x4 = Some(aom_highbd_8_variance16x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance16x4 = Some(aom_highbd_8_variance16x4_neon);
    }
    aom_highbd_8_variance16x64 = Some(aom_highbd_8_variance16x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance16x64 = Some(aom_highbd_8_variance16x64_neon);
    }
    aom_highbd_8_variance16x8 = Some(aom_highbd_8_variance16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance16x8 = Some(aom_highbd_8_variance16x8_neon);
    }
    aom_highbd_8_variance32x16 = Some(aom_highbd_8_variance32x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance32x16 = Some(aom_highbd_8_variance32x16_neon);
    }
    aom_highbd_8_variance32x32 = Some(aom_highbd_8_variance32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance32x32 = Some(aom_highbd_8_variance32x32_neon);
    }
    aom_highbd_8_variance32x64 = Some(aom_highbd_8_variance32x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance32x64 = Some(aom_highbd_8_variance32x64_neon);
    }
    aom_highbd_8_variance32x8 = Some(aom_highbd_8_variance32x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance32x8 = Some(aom_highbd_8_variance32x8_neon);
    }
    aom_highbd_8_variance4x16 = Some(aom_highbd_8_variance4x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance4x16 = Some(aom_highbd_8_variance4x16_neon);
    }
    aom_highbd_8_variance4x4 = Some(aom_highbd_8_variance4x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance4x4 = Some(aom_highbd_8_variance4x4_neon);
    }
    aom_highbd_8_variance4x8 = Some(aom_highbd_8_variance4x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance4x8 = Some(aom_highbd_8_variance4x8_neon);
    }
    aom_highbd_8_variance64x128 = Some(aom_highbd_8_variance64x128_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance64x128 = Some(aom_highbd_8_variance64x128_neon);
    }
    aom_highbd_8_variance64x16 = Some(aom_highbd_8_variance64x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance64x16 = Some(aom_highbd_8_variance64x16_neon);
    }
    aom_highbd_8_variance64x32 = Some(aom_highbd_8_variance64x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance64x32 = Some(aom_highbd_8_variance64x32_neon);
    }
    aom_highbd_8_variance64x64 = Some(aom_highbd_8_variance64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance64x64 = Some(aom_highbd_8_variance64x64_neon);
    }
    aom_highbd_8_variance8x16 = Some(aom_highbd_8_variance8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance8x16 = Some(aom_highbd_8_variance8x16_neon);
    }
    aom_highbd_8_variance8x32 = Some(aom_highbd_8_variance8x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance8x32 = Some(aom_highbd_8_variance8x32_neon);
    }
    aom_highbd_8_variance8x4 = Some(aom_highbd_8_variance8x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance8x4 = Some(aom_highbd_8_variance8x4_neon);
    }
    aom_highbd_8_variance8x8 = Some(aom_highbd_8_variance8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_8_variance8x8 = Some(aom_highbd_8_variance8x8_neon);
    }
    aom_highbd_dc_128_predictor_16x16 = Some(aom_highbd_dc_128_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_16x16 = Some(aom_highbd_dc_128_predictor_16x16_neon);
    }
    aom_highbd_dc_128_predictor_16x32 = Some(aom_highbd_dc_128_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_16x32 = Some(aom_highbd_dc_128_predictor_16x32_neon);
    }
    aom_highbd_dc_128_predictor_16x4 = Some(aom_highbd_dc_128_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_16x4 = Some(aom_highbd_dc_128_predictor_16x4_neon);
    }
    aom_highbd_dc_128_predictor_16x64 = Some(aom_highbd_dc_128_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_16x64 = Some(aom_highbd_dc_128_predictor_16x64_neon);
    }
    aom_highbd_dc_128_predictor_16x8 = Some(aom_highbd_dc_128_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_16x8 = Some(aom_highbd_dc_128_predictor_16x8_neon);
    }
    aom_highbd_dc_128_predictor_32x16 = Some(aom_highbd_dc_128_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_32x16 = Some(aom_highbd_dc_128_predictor_32x16_neon);
    }
    aom_highbd_dc_128_predictor_32x32 = Some(aom_highbd_dc_128_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_32x32 = Some(aom_highbd_dc_128_predictor_32x32_neon);
    }
    aom_highbd_dc_128_predictor_32x64 = Some(aom_highbd_dc_128_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_32x64 = Some(aom_highbd_dc_128_predictor_32x64_neon);
    }
    aom_highbd_dc_128_predictor_32x8 = Some(aom_highbd_dc_128_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_32x8 = Some(aom_highbd_dc_128_predictor_32x8_neon);
    }
    aom_highbd_dc_128_predictor_4x16 = Some(aom_highbd_dc_128_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_4x16 = Some(aom_highbd_dc_128_predictor_4x16_neon);
    }
    aom_highbd_dc_128_predictor_4x4 = Some(aom_highbd_dc_128_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_4x4 = Some(aom_highbd_dc_128_predictor_4x4_neon);
    }
    aom_highbd_dc_128_predictor_4x8 = Some(aom_highbd_dc_128_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_4x8 = Some(aom_highbd_dc_128_predictor_4x8_neon);
    }
    aom_highbd_dc_128_predictor_64x16 = Some(aom_highbd_dc_128_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_64x16 = Some(aom_highbd_dc_128_predictor_64x16_neon);
    }
    aom_highbd_dc_128_predictor_64x32 = Some(aom_highbd_dc_128_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_64x32 = Some(aom_highbd_dc_128_predictor_64x32_neon);
    }
    aom_highbd_dc_128_predictor_64x64 = Some(aom_highbd_dc_128_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_64x64 = Some(aom_highbd_dc_128_predictor_64x64_neon);
    }
    aom_highbd_dc_128_predictor_8x16 = Some(aom_highbd_dc_128_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_8x16 = Some(aom_highbd_dc_128_predictor_8x16_neon);
    }
    aom_highbd_dc_128_predictor_8x32 = Some(aom_highbd_dc_128_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_8x32 = Some(aom_highbd_dc_128_predictor_8x32_neon);
    }
    aom_highbd_dc_128_predictor_8x4 = Some(aom_highbd_dc_128_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_8x4 = Some(aom_highbd_dc_128_predictor_8x4_neon);
    }
    aom_highbd_dc_128_predictor_8x8 = Some(aom_highbd_dc_128_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_128_predictor_8x8 = Some(aom_highbd_dc_128_predictor_8x8_neon);
    }
    aom_highbd_dc_left_predictor_16x16 = Some(aom_highbd_dc_left_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_16x16 = Some(aom_highbd_dc_left_predictor_16x16_neon);
    }
    aom_highbd_dc_left_predictor_16x32 = Some(aom_highbd_dc_left_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_16x32 = Some(aom_highbd_dc_left_predictor_16x32_neon);
    }
    aom_highbd_dc_left_predictor_16x4 = Some(aom_highbd_dc_left_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_16x4 = Some(aom_highbd_dc_left_predictor_16x4_neon);
    }
    aom_highbd_dc_left_predictor_16x64 = Some(aom_highbd_dc_left_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_16x64 = Some(aom_highbd_dc_left_predictor_16x64_neon);
    }
    aom_highbd_dc_left_predictor_16x8 = Some(aom_highbd_dc_left_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_16x8 = Some(aom_highbd_dc_left_predictor_16x8_neon);
    }
    aom_highbd_dc_left_predictor_32x16 = Some(aom_highbd_dc_left_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_32x16 = Some(aom_highbd_dc_left_predictor_32x16_neon);
    }
    aom_highbd_dc_left_predictor_32x32 = Some(aom_highbd_dc_left_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_32x32 = Some(aom_highbd_dc_left_predictor_32x32_neon);
    }
    aom_highbd_dc_left_predictor_32x64 = Some(aom_highbd_dc_left_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_32x64 = Some(aom_highbd_dc_left_predictor_32x64_neon);
    }
    aom_highbd_dc_left_predictor_32x8 = Some(aom_highbd_dc_left_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_32x8 = Some(aom_highbd_dc_left_predictor_32x8_neon);
    }
    aom_highbd_dc_left_predictor_4x16 = Some(aom_highbd_dc_left_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_4x16 = Some(aom_highbd_dc_left_predictor_4x16_neon);
    }
    aom_highbd_dc_left_predictor_4x4 = Some(aom_highbd_dc_left_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_4x4 = Some(aom_highbd_dc_left_predictor_4x4_neon);
    }
    aom_highbd_dc_left_predictor_4x8 = Some(aom_highbd_dc_left_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_4x8 = Some(aom_highbd_dc_left_predictor_4x8_neon);
    }
    aom_highbd_dc_left_predictor_64x16 = Some(aom_highbd_dc_left_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_64x16 = Some(aom_highbd_dc_left_predictor_64x16_neon);
    }
    aom_highbd_dc_left_predictor_64x32 = Some(aom_highbd_dc_left_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_64x32 = Some(aom_highbd_dc_left_predictor_64x32_neon);
    }
    aom_highbd_dc_left_predictor_64x64 = Some(aom_highbd_dc_left_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_64x64 = Some(aom_highbd_dc_left_predictor_64x64_neon);
    }
    aom_highbd_dc_left_predictor_8x16 = Some(aom_highbd_dc_left_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_8x16 = Some(aom_highbd_dc_left_predictor_8x16_neon);
    }
    aom_highbd_dc_left_predictor_8x32 = Some(aom_highbd_dc_left_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_8x32 = Some(aom_highbd_dc_left_predictor_8x32_neon);
    }
    aom_highbd_dc_left_predictor_8x4 = Some(aom_highbd_dc_left_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_8x4 = Some(aom_highbd_dc_left_predictor_8x4_neon);
    }
    aom_highbd_dc_left_predictor_8x8 = Some(aom_highbd_dc_left_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_left_predictor_8x8 = Some(aom_highbd_dc_left_predictor_8x8_neon);
    }
    aom_highbd_dc_predictor_16x16 = Some(aom_highbd_dc_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_16x16 = Some(aom_highbd_dc_predictor_16x16_neon);
    }
    aom_highbd_dc_predictor_16x32 = Some(aom_highbd_dc_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_16x32 = Some(aom_highbd_dc_predictor_16x32_neon);
    }
    aom_highbd_dc_predictor_16x4 = Some(aom_highbd_dc_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_16x4 = Some(aom_highbd_dc_predictor_16x4_neon);
    }
    aom_highbd_dc_predictor_16x64 = Some(aom_highbd_dc_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_16x64 = Some(aom_highbd_dc_predictor_16x64_neon);
    }
    aom_highbd_dc_predictor_16x8 = Some(aom_highbd_dc_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_16x8 = Some(aom_highbd_dc_predictor_16x8_neon);
    }
    aom_highbd_dc_predictor_32x16 = Some(aom_highbd_dc_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_32x16 = Some(aom_highbd_dc_predictor_32x16_neon);
    }
    aom_highbd_dc_predictor_32x32 = Some(aom_highbd_dc_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_32x32 = Some(aom_highbd_dc_predictor_32x32_neon);
    }
    aom_highbd_dc_predictor_32x64 = Some(aom_highbd_dc_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_32x64 = Some(aom_highbd_dc_predictor_32x64_neon);
    }
    aom_highbd_dc_predictor_32x8 = Some(aom_highbd_dc_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_32x8 = Some(aom_highbd_dc_predictor_32x8_neon);
    }
    aom_highbd_dc_predictor_4x16 = Some(aom_highbd_dc_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_4x16 = Some(aom_highbd_dc_predictor_4x16_neon);
    }
    aom_highbd_dc_predictor_4x4 = Some(aom_highbd_dc_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_4x4 = Some(aom_highbd_dc_predictor_4x4_neon);
    }
    aom_highbd_dc_predictor_4x8 = Some(aom_highbd_dc_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_4x8 = Some(aom_highbd_dc_predictor_4x8_neon);
    }
    aom_highbd_dc_predictor_64x16 = Some(aom_highbd_dc_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_64x16 = Some(aom_highbd_dc_predictor_64x16_neon);
    }
    aom_highbd_dc_predictor_64x32 = Some(aom_highbd_dc_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_64x32 = Some(aom_highbd_dc_predictor_64x32_neon);
    }
    aom_highbd_dc_predictor_64x64 = Some(aom_highbd_dc_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_64x64 = Some(aom_highbd_dc_predictor_64x64_neon);
    }
    aom_highbd_dc_predictor_8x16 = Some(aom_highbd_dc_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_8x16 = Some(aom_highbd_dc_predictor_8x16_neon);
    }
    aom_highbd_dc_predictor_8x32 = Some(aom_highbd_dc_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_8x32 = Some(aom_highbd_dc_predictor_8x32_neon);
    }
    aom_highbd_dc_predictor_8x4 = Some(aom_highbd_dc_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_8x4 = Some(aom_highbd_dc_predictor_8x4_neon);
    }
    aom_highbd_dc_predictor_8x8 = Some(aom_highbd_dc_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_predictor_8x8 = Some(aom_highbd_dc_predictor_8x8_neon);
    }
    aom_highbd_dc_top_predictor_16x16 = Some(aom_highbd_dc_top_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_16x16 = Some(aom_highbd_dc_top_predictor_16x16_neon);
    }
    aom_highbd_dc_top_predictor_16x32 = Some(aom_highbd_dc_top_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_16x32 = Some(aom_highbd_dc_top_predictor_16x32_neon);
    }
    aom_highbd_dc_top_predictor_16x4 = Some(aom_highbd_dc_top_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_16x4 = Some(aom_highbd_dc_top_predictor_16x4_neon);
    }
    aom_highbd_dc_top_predictor_16x64 = Some(aom_highbd_dc_top_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_16x64 = Some(aom_highbd_dc_top_predictor_16x64_neon);
    }
    aom_highbd_dc_top_predictor_16x8 = Some(aom_highbd_dc_top_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_16x8 = Some(aom_highbd_dc_top_predictor_16x8_neon);
    }
    aom_highbd_dc_top_predictor_32x16 = Some(aom_highbd_dc_top_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_32x16 = Some(aom_highbd_dc_top_predictor_32x16_neon);
    }
    aom_highbd_dc_top_predictor_32x32 = Some(aom_highbd_dc_top_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_32x32 = Some(aom_highbd_dc_top_predictor_32x32_neon);
    }
    aom_highbd_dc_top_predictor_32x64 = Some(aom_highbd_dc_top_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_32x64 = Some(aom_highbd_dc_top_predictor_32x64_neon);
    }
    aom_highbd_dc_top_predictor_32x8 = Some(aom_highbd_dc_top_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_32x8 = Some(aom_highbd_dc_top_predictor_32x8_neon);
    }
    aom_highbd_dc_top_predictor_4x16 = Some(aom_highbd_dc_top_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_4x16 = Some(aom_highbd_dc_top_predictor_4x16_neon);
    }
    aom_highbd_dc_top_predictor_4x4 = Some(aom_highbd_dc_top_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_4x4 = Some(aom_highbd_dc_top_predictor_4x4_neon);
    }
    aom_highbd_dc_top_predictor_4x8 = Some(aom_highbd_dc_top_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_4x8 = Some(aom_highbd_dc_top_predictor_4x8_neon);
    }
    aom_highbd_dc_top_predictor_64x16 = Some(aom_highbd_dc_top_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_64x16 = Some(aom_highbd_dc_top_predictor_64x16_neon);
    }
    aom_highbd_dc_top_predictor_64x32 = Some(aom_highbd_dc_top_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_64x32 = Some(aom_highbd_dc_top_predictor_64x32_neon);
    }
    aom_highbd_dc_top_predictor_64x64 = Some(aom_highbd_dc_top_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_64x64 = Some(aom_highbd_dc_top_predictor_64x64_neon);
    }
    aom_highbd_dc_top_predictor_8x16 = Some(aom_highbd_dc_top_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_8x16 = Some(aom_highbd_dc_top_predictor_8x16_neon);
    }
    aom_highbd_dc_top_predictor_8x32 = Some(aom_highbd_dc_top_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_8x32 = Some(aom_highbd_dc_top_predictor_8x32_neon);
    }
    aom_highbd_dc_top_predictor_8x4 = Some(aom_highbd_dc_top_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_8x4 = Some(aom_highbd_dc_top_predictor_8x4_neon);
    }
    aom_highbd_dc_top_predictor_8x8 = Some(aom_highbd_dc_top_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_dc_top_predictor_8x8 = Some(aom_highbd_dc_top_predictor_8x8_neon);
    }
    aom_highbd_h_predictor_16x16 = Some(aom_highbd_h_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_16x16 = Some(aom_highbd_h_predictor_16x16_neon);
    }
    aom_highbd_h_predictor_16x32 = Some(aom_highbd_h_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_16x32 = Some(aom_highbd_h_predictor_16x32_neon);
    }
    aom_highbd_h_predictor_16x4 = Some(aom_highbd_h_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_16x4 = Some(aom_highbd_h_predictor_16x4_neon);
    }
    aom_highbd_h_predictor_16x64 = Some(aom_highbd_h_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_16x64 = Some(aom_highbd_h_predictor_16x64_neon);
    }
    aom_highbd_h_predictor_16x8 = Some(aom_highbd_h_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_16x8 = Some(aom_highbd_h_predictor_16x8_neon);
    }
    aom_highbd_h_predictor_32x16 = Some(aom_highbd_h_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_32x16 = Some(aom_highbd_h_predictor_32x16_neon);
    }
    aom_highbd_h_predictor_32x32 = Some(aom_highbd_h_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_32x32 = Some(aom_highbd_h_predictor_32x32_neon);
    }
    aom_highbd_h_predictor_32x64 = Some(aom_highbd_h_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_32x64 = Some(aom_highbd_h_predictor_32x64_neon);
    }
    aom_highbd_h_predictor_32x8 = Some(aom_highbd_h_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_32x8 = Some(aom_highbd_h_predictor_32x8_neon);
    }
    aom_highbd_h_predictor_4x16 = Some(aom_highbd_h_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_4x16 = Some(aom_highbd_h_predictor_4x16_neon);
    }
    aom_highbd_h_predictor_4x4 = Some(aom_highbd_h_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_4x4 = Some(aom_highbd_h_predictor_4x4_neon);
    }
    aom_highbd_h_predictor_4x8 = Some(aom_highbd_h_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_4x8 = Some(aom_highbd_h_predictor_4x8_neon);
    }
    aom_highbd_h_predictor_64x16 = Some(aom_highbd_h_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_64x16 = Some(aom_highbd_h_predictor_64x16_neon);
    }
    aom_highbd_h_predictor_64x32 = Some(aom_highbd_h_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_64x32 = Some(aom_highbd_h_predictor_64x32_neon);
    }
    aom_highbd_h_predictor_64x64 = Some(aom_highbd_h_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_64x64 = Some(aom_highbd_h_predictor_64x64_neon);
    }
    aom_highbd_h_predictor_8x16 = Some(aom_highbd_h_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_8x16 = Some(aom_highbd_h_predictor_8x16_neon);
    }
    aom_highbd_h_predictor_8x32 = Some(aom_highbd_h_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_8x32 = Some(aom_highbd_h_predictor_8x32_neon);
    }
    aom_highbd_h_predictor_8x4 = Some(aom_highbd_h_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_8x4 = Some(aom_highbd_h_predictor_8x4_neon);
    }
    aom_highbd_h_predictor_8x8 = Some(aom_highbd_h_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_h_predictor_8x8 = Some(aom_highbd_h_predictor_8x8_neon);
    }
    aom_highbd_hadamard_16x16 = Some(aom_highbd_hadamard_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_hadamard_16x16 = Some(aom_highbd_hadamard_16x16_neon);
    }
    aom_highbd_hadamard_32x32 = Some(aom_highbd_hadamard_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_hadamard_32x32 = Some(aom_highbd_hadamard_32x32_neon);
    }
    aom_highbd_hadamard_8x8 = Some(aom_highbd_hadamard_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_hadamard_8x8 = Some(aom_highbd_hadamard_8x8_neon);
    }
    aom_highbd_lpf_horizontal_14 = Some(aom_highbd_lpf_horizontal_14_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_horizontal_14 = Some(aom_highbd_lpf_horizontal_14_neon);
    }
    aom_highbd_lpf_horizontal_14_dual = Some(aom_highbd_lpf_horizontal_14_dual_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_horizontal_14_dual = Some(aom_highbd_lpf_horizontal_14_dual_neon);
    }
    aom_highbd_lpf_horizontal_4 = Some(aom_highbd_lpf_horizontal_4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_horizontal_4 = Some(aom_highbd_lpf_horizontal_4_neon);
    }
    aom_highbd_lpf_horizontal_4_dual = Some(aom_highbd_lpf_horizontal_4_dual_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_horizontal_4_dual = Some(aom_highbd_lpf_horizontal_4_dual_neon);
    }
    aom_highbd_lpf_horizontal_6 = Some(aom_highbd_lpf_horizontal_6_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_horizontal_6 = Some(aom_highbd_lpf_horizontal_6_neon);
    }
    aom_highbd_lpf_horizontal_6_dual = Some(aom_highbd_lpf_horizontal_6_dual_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_horizontal_6_dual = Some(aom_highbd_lpf_horizontal_6_dual_neon);
    }
    aom_highbd_lpf_horizontal_8 = Some(aom_highbd_lpf_horizontal_8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_horizontal_8 = Some(aom_highbd_lpf_horizontal_8_neon);
    }
    aom_highbd_lpf_horizontal_8_dual = Some(aom_highbd_lpf_horizontal_8_dual_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_horizontal_8_dual = Some(aom_highbd_lpf_horizontal_8_dual_neon);
    }
    aom_highbd_lpf_vertical_14 = Some(aom_highbd_lpf_vertical_14_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_vertical_14 = Some(aom_highbd_lpf_vertical_14_neon);
    }
    aom_highbd_lpf_vertical_14_dual = Some(aom_highbd_lpf_vertical_14_dual_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_vertical_14_dual = Some(aom_highbd_lpf_vertical_14_dual_neon);
    }
    aom_highbd_lpf_vertical_4 = Some(aom_highbd_lpf_vertical_4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_vertical_4 = Some(aom_highbd_lpf_vertical_4_neon);
    }
    aom_highbd_lpf_vertical_4_dual = Some(aom_highbd_lpf_vertical_4_dual_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_vertical_4_dual = Some(aom_highbd_lpf_vertical_4_dual_neon);
    }
    aom_highbd_lpf_vertical_6 = Some(aom_highbd_lpf_vertical_6_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_vertical_6 = Some(aom_highbd_lpf_vertical_6_neon);
    }
    aom_highbd_lpf_vertical_6_dual = Some(aom_highbd_lpf_vertical_6_dual_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_vertical_6_dual = Some(aom_highbd_lpf_vertical_6_dual_neon);
    }
    aom_highbd_lpf_vertical_8 = Some(aom_highbd_lpf_vertical_8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_vertical_8 = Some(aom_highbd_lpf_vertical_8_neon);
    }
    aom_highbd_lpf_vertical_8_dual = Some(aom_highbd_lpf_vertical_8_dual_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_lpf_vertical_8_dual = Some(aom_highbd_lpf_vertical_8_dual_neon);
    }
    aom_highbd_paeth_predictor_16x16 = Some(aom_highbd_paeth_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_16x16 = Some(aom_highbd_paeth_predictor_16x16_neon);
    }
    aom_highbd_paeth_predictor_16x32 = Some(aom_highbd_paeth_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_16x32 = Some(aom_highbd_paeth_predictor_16x32_neon);
    }
    aom_highbd_paeth_predictor_16x4 = Some(aom_highbd_paeth_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_16x4 = Some(aom_highbd_paeth_predictor_16x4_neon);
    }
    aom_highbd_paeth_predictor_16x64 = Some(aom_highbd_paeth_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_16x64 = Some(aom_highbd_paeth_predictor_16x64_neon);
    }
    aom_highbd_paeth_predictor_16x8 = Some(aom_highbd_paeth_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_16x8 = Some(aom_highbd_paeth_predictor_16x8_neon);
    }
    aom_highbd_paeth_predictor_32x16 = Some(aom_highbd_paeth_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_32x16 = Some(aom_highbd_paeth_predictor_32x16_neon);
    }
    aom_highbd_paeth_predictor_32x32 = Some(aom_highbd_paeth_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_32x32 = Some(aom_highbd_paeth_predictor_32x32_neon);
    }
    aom_highbd_paeth_predictor_32x64 = Some(aom_highbd_paeth_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_32x64 = Some(aom_highbd_paeth_predictor_32x64_neon);
    }
    aom_highbd_paeth_predictor_32x8 = Some(aom_highbd_paeth_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_32x8 = Some(aom_highbd_paeth_predictor_32x8_neon);
    }
    aom_highbd_paeth_predictor_4x16 = Some(aom_highbd_paeth_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_4x16 = Some(aom_highbd_paeth_predictor_4x16_neon);
    }
    aom_highbd_paeth_predictor_4x4 = Some(aom_highbd_paeth_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_4x4 = Some(aom_highbd_paeth_predictor_4x4_neon);
    }
    aom_highbd_paeth_predictor_4x8 = Some(aom_highbd_paeth_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_4x8 = Some(aom_highbd_paeth_predictor_4x8_neon);
    }
    aom_highbd_paeth_predictor_64x16 = Some(aom_highbd_paeth_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_64x16 = Some(aom_highbd_paeth_predictor_64x16_neon);
    }
    aom_highbd_paeth_predictor_64x32 = Some(aom_highbd_paeth_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_64x32 = Some(aom_highbd_paeth_predictor_64x32_neon);
    }
    aom_highbd_paeth_predictor_64x64 = Some(aom_highbd_paeth_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_64x64 = Some(aom_highbd_paeth_predictor_64x64_neon);
    }
    aom_highbd_paeth_predictor_8x16 = Some(aom_highbd_paeth_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_8x16 = Some(aom_highbd_paeth_predictor_8x16_neon);
    }
    aom_highbd_paeth_predictor_8x32 = Some(aom_highbd_paeth_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_8x32 = Some(aom_highbd_paeth_predictor_8x32_neon);
    }
    aom_highbd_paeth_predictor_8x4 = Some(aom_highbd_paeth_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_8x4 = Some(aom_highbd_paeth_predictor_8x4_neon);
    }
    aom_highbd_paeth_predictor_8x8 = Some(aom_highbd_paeth_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_paeth_predictor_8x8 = Some(aom_highbd_paeth_predictor_8x8_neon);
    }
    aom_highbd_quantize_b = Some(aom_highbd_quantize_b_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_quantize_b = Some(aom_highbd_quantize_b_neon);
    }
    aom_highbd_quantize_b_32x32 = Some(aom_highbd_quantize_b_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_quantize_b_32x32 = Some(aom_highbd_quantize_b_32x32_neon);
    }
    aom_highbd_quantize_b_32x32_adaptive = Some(aom_highbd_quantize_b_32x32_adaptive_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_quantize_b_32x32_adaptive = Some(aom_highbd_quantize_b_32x32_adaptive_neon);
    }
    aom_highbd_quantize_b_64x64 = Some(aom_highbd_quantize_b_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_quantize_b_64x64 = Some(aom_highbd_quantize_b_64x64_neon);
    }
    aom_highbd_quantize_b_64x64_adaptive = Some(aom_highbd_quantize_b_64x64_adaptive_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_quantize_b_64x64_adaptive = Some(aom_highbd_quantize_b_64x64_adaptive_neon);
    }
    aom_highbd_quantize_b_adaptive = Some(aom_highbd_quantize_b_adaptive_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_quantize_b_adaptive = Some(aom_highbd_quantize_b_adaptive_neon);
    }
    aom_highbd_smooth_h_predictor_16x16 = Some(aom_highbd_smooth_h_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_16x16 = Some(aom_highbd_smooth_h_predictor_16x16_neon);
    }
    aom_highbd_smooth_h_predictor_16x32 = Some(aom_highbd_smooth_h_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_16x32 = Some(aom_highbd_smooth_h_predictor_16x32_neon);
    }
    aom_highbd_smooth_h_predictor_16x4 = Some(aom_highbd_smooth_h_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_16x4 = Some(aom_highbd_smooth_h_predictor_16x4_neon);
    }
    aom_highbd_smooth_h_predictor_16x64 = Some(aom_highbd_smooth_h_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_16x64 = Some(aom_highbd_smooth_h_predictor_16x64_neon);
    }
    aom_highbd_smooth_h_predictor_16x8 = Some(aom_highbd_smooth_h_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_16x8 = Some(aom_highbd_smooth_h_predictor_16x8_neon);
    }
    aom_highbd_smooth_h_predictor_32x16 = Some(aom_highbd_smooth_h_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_32x16 = Some(aom_highbd_smooth_h_predictor_32x16_neon);
    }
    aom_highbd_smooth_h_predictor_32x32 = Some(aom_highbd_smooth_h_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_32x32 = Some(aom_highbd_smooth_h_predictor_32x32_neon);
    }
    aom_highbd_smooth_h_predictor_32x64 = Some(aom_highbd_smooth_h_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_32x64 = Some(aom_highbd_smooth_h_predictor_32x64_neon);
    }
    aom_highbd_smooth_h_predictor_32x8 = Some(aom_highbd_smooth_h_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_32x8 = Some(aom_highbd_smooth_h_predictor_32x8_neon);
    }
    aom_highbd_smooth_h_predictor_4x16 = Some(aom_highbd_smooth_h_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_4x16 = Some(aom_highbd_smooth_h_predictor_4x16_neon);
    }
    aom_highbd_smooth_h_predictor_4x4 = Some(aom_highbd_smooth_h_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_4x4 = Some(aom_highbd_smooth_h_predictor_4x4_neon);
    }
    aom_highbd_smooth_h_predictor_4x8 = Some(aom_highbd_smooth_h_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_4x8 = Some(aom_highbd_smooth_h_predictor_4x8_neon);
    }
    aom_highbd_smooth_h_predictor_64x16 = Some(aom_highbd_smooth_h_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_64x16 = Some(aom_highbd_smooth_h_predictor_64x16_neon);
    }
    aom_highbd_smooth_h_predictor_64x32 = Some(aom_highbd_smooth_h_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_64x32 = Some(aom_highbd_smooth_h_predictor_64x32_neon);
    }
    aom_highbd_smooth_h_predictor_64x64 = Some(aom_highbd_smooth_h_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_64x64 = Some(aom_highbd_smooth_h_predictor_64x64_neon);
    }
    aom_highbd_smooth_h_predictor_8x16 = Some(aom_highbd_smooth_h_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_8x16 = Some(aom_highbd_smooth_h_predictor_8x16_neon);
    }
    aom_highbd_smooth_h_predictor_8x32 = Some(aom_highbd_smooth_h_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_8x32 = Some(aom_highbd_smooth_h_predictor_8x32_neon);
    }
    aom_highbd_smooth_h_predictor_8x4 = Some(aom_highbd_smooth_h_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_8x4 = Some(aom_highbd_smooth_h_predictor_8x4_neon);
    }
    aom_highbd_smooth_h_predictor_8x8 = Some(aom_highbd_smooth_h_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_h_predictor_8x8 = Some(aom_highbd_smooth_h_predictor_8x8_neon);
    }
    aom_highbd_smooth_predictor_16x16 = Some(aom_highbd_smooth_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_16x16 = Some(aom_highbd_smooth_predictor_16x16_neon);
    }
    aom_highbd_smooth_predictor_16x32 = Some(aom_highbd_smooth_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_16x32 = Some(aom_highbd_smooth_predictor_16x32_neon);
    }
    aom_highbd_smooth_predictor_16x4 = Some(aom_highbd_smooth_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_16x4 = Some(aom_highbd_smooth_predictor_16x4_neon);
    }
    aom_highbd_smooth_predictor_16x64 = Some(aom_highbd_smooth_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_16x64 = Some(aom_highbd_smooth_predictor_16x64_neon);
    }
    aom_highbd_smooth_predictor_16x8 = Some(aom_highbd_smooth_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_16x8 = Some(aom_highbd_smooth_predictor_16x8_neon);
    }
    aom_highbd_smooth_predictor_32x16 = Some(aom_highbd_smooth_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_32x16 = Some(aom_highbd_smooth_predictor_32x16_neon);
    }
    aom_highbd_smooth_predictor_32x32 = Some(aom_highbd_smooth_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_32x32 = Some(aom_highbd_smooth_predictor_32x32_neon);
    }
    aom_highbd_smooth_predictor_32x64 = Some(aom_highbd_smooth_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_32x64 = Some(aom_highbd_smooth_predictor_32x64_neon);
    }
    aom_highbd_smooth_predictor_32x8 = Some(aom_highbd_smooth_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_32x8 = Some(aom_highbd_smooth_predictor_32x8_neon);
    }
    aom_highbd_smooth_predictor_4x16 = Some(aom_highbd_smooth_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_4x16 = Some(aom_highbd_smooth_predictor_4x16_neon);
    }
    aom_highbd_smooth_predictor_4x4 = Some(aom_highbd_smooth_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_4x4 = Some(aom_highbd_smooth_predictor_4x4_neon);
    }
    aom_highbd_smooth_predictor_4x8 = Some(aom_highbd_smooth_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_4x8 = Some(aom_highbd_smooth_predictor_4x8_neon);
    }
    aom_highbd_smooth_predictor_64x16 = Some(aom_highbd_smooth_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_64x16 = Some(aom_highbd_smooth_predictor_64x16_neon);
    }
    aom_highbd_smooth_predictor_64x32 = Some(aom_highbd_smooth_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_64x32 = Some(aom_highbd_smooth_predictor_64x32_neon);
    }
    aom_highbd_smooth_predictor_64x64 = Some(aom_highbd_smooth_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_64x64 = Some(aom_highbd_smooth_predictor_64x64_neon);
    }
    aom_highbd_smooth_predictor_8x16 = Some(aom_highbd_smooth_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_8x16 = Some(aom_highbd_smooth_predictor_8x16_neon);
    }
    aom_highbd_smooth_predictor_8x32 = Some(aom_highbd_smooth_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_8x32 = Some(aom_highbd_smooth_predictor_8x32_neon);
    }
    aom_highbd_smooth_predictor_8x4 = Some(aom_highbd_smooth_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_8x4 = Some(aom_highbd_smooth_predictor_8x4_neon);
    }
    aom_highbd_smooth_predictor_8x8 = Some(aom_highbd_smooth_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_predictor_8x8 = Some(aom_highbd_smooth_predictor_8x8_neon);
    }
    aom_highbd_smooth_v_predictor_16x16 = Some(aom_highbd_smooth_v_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_16x16 = Some(aom_highbd_smooth_v_predictor_16x16_neon);
    }
    aom_highbd_smooth_v_predictor_16x32 = Some(aom_highbd_smooth_v_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_16x32 = Some(aom_highbd_smooth_v_predictor_16x32_neon);
    }
    aom_highbd_smooth_v_predictor_16x4 = Some(aom_highbd_smooth_v_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_16x4 = Some(aom_highbd_smooth_v_predictor_16x4_neon);
    }
    aom_highbd_smooth_v_predictor_16x64 = Some(aom_highbd_smooth_v_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_16x64 = Some(aom_highbd_smooth_v_predictor_16x64_neon);
    }
    aom_highbd_smooth_v_predictor_16x8 = Some(aom_highbd_smooth_v_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_16x8 = Some(aom_highbd_smooth_v_predictor_16x8_neon);
    }
    aom_highbd_smooth_v_predictor_32x16 = Some(aom_highbd_smooth_v_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_32x16 = Some(aom_highbd_smooth_v_predictor_32x16_neon);
    }
    aom_highbd_smooth_v_predictor_32x32 = Some(aom_highbd_smooth_v_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_32x32 = Some(aom_highbd_smooth_v_predictor_32x32_neon);
    }
    aom_highbd_smooth_v_predictor_32x64 = Some(aom_highbd_smooth_v_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_32x64 = Some(aom_highbd_smooth_v_predictor_32x64_neon);
    }
    aom_highbd_smooth_v_predictor_32x8 = Some(aom_highbd_smooth_v_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_32x8 = Some(aom_highbd_smooth_v_predictor_32x8_neon);
    }
    aom_highbd_smooth_v_predictor_4x16 = Some(aom_highbd_smooth_v_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_4x16 = Some(aom_highbd_smooth_v_predictor_4x16_neon);
    }
    aom_highbd_smooth_v_predictor_4x4 = Some(aom_highbd_smooth_v_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_4x4 = Some(aom_highbd_smooth_v_predictor_4x4_neon);
    }
    aom_highbd_smooth_v_predictor_4x8 = Some(aom_highbd_smooth_v_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_4x8 = Some(aom_highbd_smooth_v_predictor_4x8_neon);
    }
    aom_highbd_smooth_v_predictor_64x16 = Some(aom_highbd_smooth_v_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_64x16 = Some(aom_highbd_smooth_v_predictor_64x16_neon);
    }
    aom_highbd_smooth_v_predictor_64x32 = Some(aom_highbd_smooth_v_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_64x32 = Some(aom_highbd_smooth_v_predictor_64x32_neon);
    }
    aom_highbd_smooth_v_predictor_64x64 = Some(aom_highbd_smooth_v_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_64x64 = Some(aom_highbd_smooth_v_predictor_64x64_neon);
    }
    aom_highbd_smooth_v_predictor_8x16 = Some(aom_highbd_smooth_v_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_8x16 = Some(aom_highbd_smooth_v_predictor_8x16_neon);
    }
    aom_highbd_smooth_v_predictor_8x32 = Some(aom_highbd_smooth_v_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_8x32 = Some(aom_highbd_smooth_v_predictor_8x32_neon);
    }
    aom_highbd_smooth_v_predictor_8x4 = Some(aom_highbd_smooth_v_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_8x4 = Some(aom_highbd_smooth_v_predictor_8x4_neon);
    }
    aom_highbd_smooth_v_predictor_8x8 = Some(aom_highbd_smooth_v_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_smooth_v_predictor_8x8 = Some(aom_highbd_smooth_v_predictor_8x8_neon);
    }
    aom_highbd_sse = Some(aom_highbd_sse_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_sse = Some(aom_highbd_sse_neon);
    }
    aom_highbd_subtract_block = Some(aom_highbd_subtract_block_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_subtract_block = Some(aom_highbd_subtract_block_neon);
    }
    aom_highbd_v_predictor_16x16 = Some(aom_highbd_v_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_16x16 = Some(aom_highbd_v_predictor_16x16_neon);
    }
    aom_highbd_v_predictor_16x32 = Some(aom_highbd_v_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_16x32 = Some(aom_highbd_v_predictor_16x32_neon);
    }
    aom_highbd_v_predictor_16x4 = Some(aom_highbd_v_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_16x4 = Some(aom_highbd_v_predictor_16x4_neon);
    }
    aom_highbd_v_predictor_16x64 = Some(aom_highbd_v_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_16x64 = Some(aom_highbd_v_predictor_16x64_neon);
    }
    aom_highbd_v_predictor_16x8 = Some(aom_highbd_v_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_16x8 = Some(aom_highbd_v_predictor_16x8_neon);
    }
    aom_highbd_v_predictor_32x16 = Some(aom_highbd_v_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_32x16 = Some(aom_highbd_v_predictor_32x16_neon);
    }
    aom_highbd_v_predictor_32x32 = Some(aom_highbd_v_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_32x32 = Some(aom_highbd_v_predictor_32x32_neon);
    }
    aom_highbd_v_predictor_32x64 = Some(aom_highbd_v_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_32x64 = Some(aom_highbd_v_predictor_32x64_neon);
    }
    aom_highbd_v_predictor_32x8 = Some(aom_highbd_v_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_32x8 = Some(aom_highbd_v_predictor_32x8_neon);
    }
    aom_highbd_v_predictor_4x16 = Some(aom_highbd_v_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_4x16 = Some(aom_highbd_v_predictor_4x16_neon);
    }
    aom_highbd_v_predictor_4x4 = Some(aom_highbd_v_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_4x4 = Some(aom_highbd_v_predictor_4x4_neon);
    }
    aom_highbd_v_predictor_4x8 = Some(aom_highbd_v_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_4x8 = Some(aom_highbd_v_predictor_4x8_neon);
    }
    aom_highbd_v_predictor_64x16 = Some(aom_highbd_v_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_64x16 = Some(aom_highbd_v_predictor_64x16_neon);
    }
    aom_highbd_v_predictor_64x32 = Some(aom_highbd_v_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_64x32 = Some(aom_highbd_v_predictor_64x32_neon);
    }
    aom_highbd_v_predictor_64x64 = Some(aom_highbd_v_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_64x64 = Some(aom_highbd_v_predictor_64x64_neon);
    }
    aom_highbd_v_predictor_8x16 = Some(aom_highbd_v_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_8x16 = Some(aom_highbd_v_predictor_8x16_neon);
    }
    aom_highbd_v_predictor_8x32 = Some(aom_highbd_v_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_8x32 = Some(aom_highbd_v_predictor_8x32_neon);
    }
    aom_highbd_v_predictor_8x4 = Some(aom_highbd_v_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_8x4 = Some(aom_highbd_v_predictor_8x4_neon);
    }
    aom_highbd_v_predictor_8x8 = Some(aom_highbd_v_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_highbd_v_predictor_8x8 = Some(aom_highbd_v_predictor_8x8_neon);
    }
    aom_lpf_horizontal_14 = Some(aom_lpf_horizontal_14_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_horizontal_14 = Some(aom_lpf_horizontal_14_neon);
    }
    aom_lpf_horizontal_14_dual = Some(aom_lpf_horizontal_14_dual_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_horizontal_14_dual = Some(aom_lpf_horizontal_14_dual_neon);
    }
    aom_lpf_horizontal_14_quad = Some(aom_lpf_horizontal_14_quad_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_horizontal_14_quad = Some(aom_lpf_horizontal_14_quad_neon);
    }
    aom_lpf_horizontal_4 = Some(aom_lpf_horizontal_4_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_horizontal_4 = Some(aom_lpf_horizontal_4_neon);
    }
    aom_lpf_horizontal_4_dual = Some(aom_lpf_horizontal_4_dual_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_horizontal_4_dual = Some(aom_lpf_horizontal_4_dual_neon);
    }
    aom_lpf_horizontal_4_quad = Some(aom_lpf_horizontal_4_quad_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_horizontal_4_quad = Some(aom_lpf_horizontal_4_quad_neon);
    }
    aom_lpf_horizontal_6 = Some(aom_lpf_horizontal_6_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_horizontal_6 = Some(aom_lpf_horizontal_6_neon);
    }
    aom_lpf_horizontal_6_dual = Some(aom_lpf_horizontal_6_dual_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_horizontal_6_dual = Some(aom_lpf_horizontal_6_dual_neon);
    }
    aom_lpf_horizontal_6_quad = Some(aom_lpf_horizontal_6_quad_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_horizontal_6_quad = Some(aom_lpf_horizontal_6_quad_neon);
    }
    aom_lpf_horizontal_8 = Some(aom_lpf_horizontal_8_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_horizontal_8 = Some(aom_lpf_horizontal_8_neon);
    }
    aom_lpf_horizontal_8_dual = Some(aom_lpf_horizontal_8_dual_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_horizontal_8_dual = Some(aom_lpf_horizontal_8_dual_neon);
    }
    aom_lpf_horizontal_8_quad = Some(aom_lpf_horizontal_8_quad_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_horizontal_8_quad = Some(aom_lpf_horizontal_8_quad_neon);
    }
    aom_lpf_vertical_14 = Some(aom_lpf_vertical_14_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_vertical_14 = Some(aom_lpf_vertical_14_neon);
    }
    aom_lpf_vertical_14_dual = Some(aom_lpf_vertical_14_dual_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_vertical_14_dual = Some(aom_lpf_vertical_14_dual_neon);
    }
    aom_lpf_vertical_14_quad = Some(aom_lpf_vertical_14_quad_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_vertical_14_quad = Some(aom_lpf_vertical_14_quad_neon);
    }
    aom_lpf_vertical_4 = Some(aom_lpf_vertical_4_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_vertical_4 = Some(aom_lpf_vertical_4_neon);
    }
    aom_lpf_vertical_4_dual = Some(aom_lpf_vertical_4_dual_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_vertical_4_dual = Some(aom_lpf_vertical_4_dual_neon);
    }
    aom_lpf_vertical_4_quad = Some(aom_lpf_vertical_4_quad_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_vertical_4_quad = Some(aom_lpf_vertical_4_quad_neon);
    }
    aom_lpf_vertical_6 = Some(aom_lpf_vertical_6_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_vertical_6 = Some(aom_lpf_vertical_6_neon);
    }
    aom_lpf_vertical_6_dual = Some(aom_lpf_vertical_6_dual_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_vertical_6_dual = Some(aom_lpf_vertical_6_dual_neon);
    }
    aom_lpf_vertical_6_quad = Some(aom_lpf_vertical_6_quad_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_vertical_6_quad = Some(aom_lpf_vertical_6_quad_neon);
    }
    aom_lpf_vertical_8 = Some(aom_lpf_vertical_8_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_vertical_8 = Some(aom_lpf_vertical_8_neon);
    }
    aom_lpf_vertical_8_dual = Some(aom_lpf_vertical_8_dual_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_vertical_8_dual = Some(aom_lpf_vertical_8_dual_neon);
    }
    aom_lpf_vertical_8_quad = Some(aom_lpf_vertical_8_quad_c);
    if flags & HAS_NEON != 0 {
        aom_lpf_vertical_8_quad = Some(aom_lpf_vertical_8_quad_neon);
    }
    aom_mse16x16 = Some(aom_mse16x16_c);
    if flags & HAS_NEON != 0 {
        aom_mse16x16 = Some(aom_mse16x16_neon);
    }
    aom_mse16x8 = Some(aom_mse16x8_c);
    if flags & HAS_NEON != 0 {
        aom_mse16x8 = Some(aom_mse16x8_neon);
    }
    aom_mse8x16 = Some(aom_mse8x16_c);
    if flags & HAS_NEON != 0 {
        aom_mse8x16 = Some(aom_mse8x16_neon);
    }
    aom_mse8x8 = Some(aom_mse8x8_c);
    if flags & HAS_NEON != 0 {
        aom_mse8x8 = Some(aom_mse8x8_neon);
    }
    aom_mse_16xh_16bit = Some(aom_mse_16xh_16bit_c);
    if flags & HAS_NEON != 0 {
        aom_mse_16xh_16bit = Some(aom_mse_16xh_16bit_neon);
    }
    aom_mse_wxh_16bit = Some(aom_mse_wxh_16bit_c);
    if flags & HAS_NEON != 0 {
        aom_mse_wxh_16bit = Some(aom_mse_wxh_16bit_neon);
    }
    aom_mse_wxh_16bit_highbd = Some(aom_mse_wxh_16bit_highbd_c);
    if flags & HAS_NEON != 0 {
        aom_mse_wxh_16bit_highbd = Some(aom_mse_wxh_16bit_highbd_neon);
    }
    aom_paeth_predictor_16x16 = Some(aom_paeth_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_16x16 = Some(aom_paeth_predictor_16x16_neon);
    }
    aom_paeth_predictor_16x32 = Some(aom_paeth_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_16x32 = Some(aom_paeth_predictor_16x32_neon);
    }
    aom_paeth_predictor_16x4 = Some(aom_paeth_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_16x4 = Some(aom_paeth_predictor_16x4_neon);
    }
    aom_paeth_predictor_16x64 = Some(aom_paeth_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_16x64 = Some(aom_paeth_predictor_16x64_neon);
    }
    aom_paeth_predictor_16x8 = Some(aom_paeth_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_16x8 = Some(aom_paeth_predictor_16x8_neon);
    }
    aom_paeth_predictor_32x16 = Some(aom_paeth_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_32x16 = Some(aom_paeth_predictor_32x16_neon);
    }
    aom_paeth_predictor_32x32 = Some(aom_paeth_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_32x32 = Some(aom_paeth_predictor_32x32_neon);
    }
    aom_paeth_predictor_32x64 = Some(aom_paeth_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_32x64 = Some(aom_paeth_predictor_32x64_neon);
    }
    aom_paeth_predictor_32x8 = Some(aom_paeth_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_32x8 = Some(aom_paeth_predictor_32x8_neon);
    }
    aom_paeth_predictor_4x16 = Some(aom_paeth_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_4x16 = Some(aom_paeth_predictor_4x16_neon);
    }
    aom_paeth_predictor_4x4 = Some(aom_paeth_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_4x4 = Some(aom_paeth_predictor_4x4_neon);
    }
    aom_paeth_predictor_4x8 = Some(aom_paeth_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_4x8 = Some(aom_paeth_predictor_4x8_neon);
    }
    aom_paeth_predictor_64x16 = Some(aom_paeth_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_64x16 = Some(aom_paeth_predictor_64x16_neon);
    }
    aom_paeth_predictor_64x32 = Some(aom_paeth_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_64x32 = Some(aom_paeth_predictor_64x32_neon);
    }
    aom_paeth_predictor_64x64 = Some(aom_paeth_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_64x64 = Some(aom_paeth_predictor_64x64_neon);
    }
    aom_paeth_predictor_8x16 = Some(aom_paeth_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_8x16 = Some(aom_paeth_predictor_8x16_neon);
    }
    aom_paeth_predictor_8x32 = Some(aom_paeth_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_8x32 = Some(aom_paeth_predictor_8x32_neon);
    }
    aom_paeth_predictor_8x4 = Some(aom_paeth_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_8x4 = Some(aom_paeth_predictor_8x4_neon);
    }
    aom_paeth_predictor_8x8 = Some(aom_paeth_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_paeth_predictor_8x8 = Some(aom_paeth_predictor_8x8_neon);
    }
    aom_quantize_b = Some(aom_quantize_b_c);
    if flags & HAS_NEON != 0 {
        aom_quantize_b = Some(aom_quantize_b_neon);
    }
    aom_quantize_b_32x32 = Some(aom_quantize_b_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_quantize_b_32x32 = Some(aom_quantize_b_32x32_neon);
    }
    aom_quantize_b_64x64 = Some(aom_quantize_b_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_quantize_b_64x64 = Some(aom_quantize_b_64x64_neon);
    }
    aom_smooth_h_predictor_16x16 = Some(aom_smooth_h_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_16x16 = Some(aom_smooth_h_predictor_16x16_neon);
    }
    aom_smooth_h_predictor_16x32 = Some(aom_smooth_h_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_16x32 = Some(aom_smooth_h_predictor_16x32_neon);
    }
    aom_smooth_h_predictor_16x4 = Some(aom_smooth_h_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_16x4 = Some(aom_smooth_h_predictor_16x4_neon);
    }
    aom_smooth_h_predictor_16x64 = Some(aom_smooth_h_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_16x64 = Some(aom_smooth_h_predictor_16x64_neon);
    }
    aom_smooth_h_predictor_16x8 = Some(aom_smooth_h_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_16x8 = Some(aom_smooth_h_predictor_16x8_neon);
    }
    aom_smooth_h_predictor_32x16 = Some(aom_smooth_h_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_32x16 = Some(aom_smooth_h_predictor_32x16_neon);
    }
    aom_smooth_h_predictor_32x32 = Some(aom_smooth_h_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_32x32 = Some(aom_smooth_h_predictor_32x32_neon);
    }
    aom_smooth_h_predictor_32x64 = Some(aom_smooth_h_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_32x64 = Some(aom_smooth_h_predictor_32x64_neon);
    }
    aom_smooth_h_predictor_32x8 = Some(aom_smooth_h_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_32x8 = Some(aom_smooth_h_predictor_32x8_neon);
    }
    aom_smooth_h_predictor_4x16 = Some(aom_smooth_h_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_4x16 = Some(aom_smooth_h_predictor_4x16_neon);
    }
    aom_smooth_h_predictor_4x4 = Some(aom_smooth_h_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_4x4 = Some(aom_smooth_h_predictor_4x4_neon);
    }
    aom_smooth_h_predictor_4x8 = Some(aom_smooth_h_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_4x8 = Some(aom_smooth_h_predictor_4x8_neon);
    }
    aom_smooth_h_predictor_64x16 = Some(aom_smooth_h_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_64x16 = Some(aom_smooth_h_predictor_64x16_neon);
    }
    aom_smooth_h_predictor_64x32 = Some(aom_smooth_h_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_64x32 = Some(aom_smooth_h_predictor_64x32_neon);
    }
    aom_smooth_h_predictor_64x64 = Some(aom_smooth_h_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_64x64 = Some(aom_smooth_h_predictor_64x64_neon);
    }
    aom_smooth_h_predictor_8x16 = Some(aom_smooth_h_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_8x16 = Some(aom_smooth_h_predictor_8x16_neon);
    }
    aom_smooth_h_predictor_8x32 = Some(aom_smooth_h_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_8x32 = Some(aom_smooth_h_predictor_8x32_neon);
    }
    aom_smooth_h_predictor_8x4 = Some(aom_smooth_h_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_8x4 = Some(aom_smooth_h_predictor_8x4_neon);
    }
    aom_smooth_h_predictor_8x8 = Some(aom_smooth_h_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_h_predictor_8x8 = Some(aom_smooth_h_predictor_8x8_neon);
    }
    aom_smooth_predictor_16x16 = Some(aom_smooth_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_16x16 = Some(aom_smooth_predictor_16x16_neon);
    }
    aom_smooth_predictor_16x32 = Some(aom_smooth_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_16x32 = Some(aom_smooth_predictor_16x32_neon);
    }
    aom_smooth_predictor_16x4 = Some(aom_smooth_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_16x4 = Some(aom_smooth_predictor_16x4_neon);
    }
    aom_smooth_predictor_16x64 = Some(aom_smooth_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_16x64 = Some(aom_smooth_predictor_16x64_neon);
    }
    aom_smooth_predictor_16x8 = Some(aom_smooth_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_16x8 = Some(aom_smooth_predictor_16x8_neon);
    }
    aom_smooth_predictor_32x16 = Some(aom_smooth_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_32x16 = Some(aom_smooth_predictor_32x16_neon);
    }
    aom_smooth_predictor_32x32 = Some(aom_smooth_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_32x32 = Some(aom_smooth_predictor_32x32_neon);
    }
    aom_smooth_predictor_32x64 = Some(aom_smooth_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_32x64 = Some(aom_smooth_predictor_32x64_neon);
    }
    aom_smooth_predictor_32x8 = Some(aom_smooth_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_32x8 = Some(aom_smooth_predictor_32x8_neon);
    }
    aom_smooth_predictor_4x16 = Some(aom_smooth_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_4x16 = Some(aom_smooth_predictor_4x16_neon);
    }
    aom_smooth_predictor_4x4 = Some(aom_smooth_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_4x4 = Some(aom_smooth_predictor_4x4_neon);
    }
    aom_smooth_predictor_4x8 = Some(aom_smooth_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_4x8 = Some(aom_smooth_predictor_4x8_neon);
    }
    aom_smooth_predictor_64x16 = Some(aom_smooth_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_64x16 = Some(aom_smooth_predictor_64x16_neon);
    }
    aom_smooth_predictor_64x32 = Some(aom_smooth_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_64x32 = Some(aom_smooth_predictor_64x32_neon);
    }
    aom_smooth_predictor_64x64 = Some(aom_smooth_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_64x64 = Some(aom_smooth_predictor_64x64_neon);
    }
    aom_smooth_predictor_8x16 = Some(aom_smooth_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_8x16 = Some(aom_smooth_predictor_8x16_neon);
    }
    aom_smooth_predictor_8x32 = Some(aom_smooth_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_8x32 = Some(aom_smooth_predictor_8x32_neon);
    }
    aom_smooth_predictor_8x4 = Some(aom_smooth_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_8x4 = Some(aom_smooth_predictor_8x4_neon);
    }
    aom_smooth_predictor_8x8 = Some(aom_smooth_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_predictor_8x8 = Some(aom_smooth_predictor_8x8_neon);
    }
    aom_smooth_v_predictor_16x16 = Some(aom_smooth_v_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_16x16 = Some(aom_smooth_v_predictor_16x16_neon);
    }
    aom_smooth_v_predictor_16x32 = Some(aom_smooth_v_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_16x32 = Some(aom_smooth_v_predictor_16x32_neon);
    }
    aom_smooth_v_predictor_16x4 = Some(aom_smooth_v_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_16x4 = Some(aom_smooth_v_predictor_16x4_neon);
    }
    aom_smooth_v_predictor_16x64 = Some(aom_smooth_v_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_16x64 = Some(aom_smooth_v_predictor_16x64_neon);
    }
    aom_smooth_v_predictor_16x8 = Some(aom_smooth_v_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_16x8 = Some(aom_smooth_v_predictor_16x8_neon);
    }
    aom_smooth_v_predictor_32x16 = Some(aom_smooth_v_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_32x16 = Some(aom_smooth_v_predictor_32x16_neon);
    }
    aom_smooth_v_predictor_32x32 = Some(aom_smooth_v_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_32x32 = Some(aom_smooth_v_predictor_32x32_neon);
    }
    aom_smooth_v_predictor_32x64 = Some(aom_smooth_v_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_32x64 = Some(aom_smooth_v_predictor_32x64_neon);
    }
    aom_smooth_v_predictor_32x8 = Some(aom_smooth_v_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_32x8 = Some(aom_smooth_v_predictor_32x8_neon);
    }
    aom_smooth_v_predictor_4x16 = Some(aom_smooth_v_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_4x16 = Some(aom_smooth_v_predictor_4x16_neon);
    }
    aom_smooth_v_predictor_4x4 = Some(aom_smooth_v_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_4x4 = Some(aom_smooth_v_predictor_4x4_neon);
    }
    aom_smooth_v_predictor_4x8 = Some(aom_smooth_v_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_4x8 = Some(aom_smooth_v_predictor_4x8_neon);
    }
    aom_smooth_v_predictor_64x16 = Some(aom_smooth_v_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_64x16 = Some(aom_smooth_v_predictor_64x16_neon);
    }
    aom_smooth_v_predictor_64x32 = Some(aom_smooth_v_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_64x32 = Some(aom_smooth_v_predictor_64x32_neon);
    }
    aom_smooth_v_predictor_64x64 = Some(aom_smooth_v_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_64x64 = Some(aom_smooth_v_predictor_64x64_neon);
    }
    aom_smooth_v_predictor_8x16 = Some(aom_smooth_v_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_8x16 = Some(aom_smooth_v_predictor_8x16_neon);
    }
    aom_smooth_v_predictor_8x32 = Some(aom_smooth_v_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_8x32 = Some(aom_smooth_v_predictor_8x32_neon);
    }
    aom_smooth_v_predictor_8x4 = Some(aom_smooth_v_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_8x4 = Some(aom_smooth_v_predictor_8x4_neon);
    }
    aom_smooth_v_predictor_8x8 = Some(aom_smooth_v_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_smooth_v_predictor_8x8 = Some(aom_smooth_v_predictor_8x8_neon);
    }
    aom_sse = Some(aom_sse_c);
    if flags & HAS_NEON != 0 {
        aom_sse = Some(aom_sse_neon);
    }
    aom_subtract_block = Some(aom_subtract_block_c);
    if flags & HAS_NEON != 0 {
        aom_subtract_block = Some(aom_subtract_block_neon);
    }
    aom_sum_squares_2d_i16 = Some(aom_sum_squares_2d_i16_c);
    if flags & HAS_NEON != 0 {
        aom_sum_squares_2d_i16 = Some(aom_sum_squares_2d_i16_neon);
    }
    aom_sum_squares_i16 = Some(aom_sum_squares_i16_c);
    if flags & HAS_NEON != 0 {
        aom_sum_squares_i16 = Some(aom_sum_squares_i16_neon);
    }
    aom_sum_sse_2d_i16 = Some(aom_sum_sse_2d_i16_c);
    if flags & HAS_NEON != 0 {
        aom_sum_sse_2d_i16 = Some(aom_sum_sse_2d_i16_neon);
    }
    aom_v_predictor_16x16 = Some(aom_v_predictor_16x16_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_16x16 = Some(aom_v_predictor_16x16_neon);
    }
    aom_v_predictor_16x32 = Some(aom_v_predictor_16x32_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_16x32 = Some(aom_v_predictor_16x32_neon);
    }
    aom_v_predictor_16x4 = Some(aom_v_predictor_16x4_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_16x4 = Some(aom_v_predictor_16x4_neon);
    }
    aom_v_predictor_16x64 = Some(aom_v_predictor_16x64_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_16x64 = Some(aom_v_predictor_16x64_neon);
    }
    aom_v_predictor_16x8 = Some(aom_v_predictor_16x8_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_16x8 = Some(aom_v_predictor_16x8_neon);
    }
    aom_v_predictor_32x16 = Some(aom_v_predictor_32x16_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_32x16 = Some(aom_v_predictor_32x16_neon);
    }
    aom_v_predictor_32x32 = Some(aom_v_predictor_32x32_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_32x32 = Some(aom_v_predictor_32x32_neon);
    }
    aom_v_predictor_32x64 = Some(aom_v_predictor_32x64_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_32x64 = Some(aom_v_predictor_32x64_neon);
    }
    aom_v_predictor_32x8 = Some(aom_v_predictor_32x8_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_32x8 = Some(aom_v_predictor_32x8_neon);
    }
    aom_v_predictor_4x16 = Some(aom_v_predictor_4x16_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_4x16 = Some(aom_v_predictor_4x16_neon);
    }
    aom_v_predictor_4x4 = Some(aom_v_predictor_4x4_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_4x4 = Some(aom_v_predictor_4x4_neon);
    }
    aom_v_predictor_4x8 = Some(aom_v_predictor_4x8_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_4x8 = Some(aom_v_predictor_4x8_neon);
    }
    aom_v_predictor_64x16 = Some(aom_v_predictor_64x16_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_64x16 = Some(aom_v_predictor_64x16_neon);
    }
    aom_v_predictor_64x32 = Some(aom_v_predictor_64x32_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_64x32 = Some(aom_v_predictor_64x32_neon);
    }
    aom_v_predictor_64x64 = Some(aom_v_predictor_64x64_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_64x64 = Some(aom_v_predictor_64x64_neon);
    }
    aom_v_predictor_8x16 = Some(aom_v_predictor_8x16_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_8x16 = Some(aom_v_predictor_8x16_neon);
    }
    aom_v_predictor_8x32 = Some(aom_v_predictor_8x32_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_8x32 = Some(aom_v_predictor_8x32_neon);
    }
    aom_v_predictor_8x4 = Some(aom_v_predictor_8x4_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_8x4 = Some(aom_v_predictor_8x4_neon);
    }
    aom_v_predictor_8x8 = Some(aom_v_predictor_8x8_c);
    if flags & HAS_NEON != 0 {
        aom_v_predictor_8x8 = Some(aom_v_predictor_8x8_neon);
    }
    aom_var_2d_u16 = Some(aom_var_2d_u16_c);
    if flags & HAS_NEON != 0 {
        aom_var_2d_u16 = Some(aom_var_2d_u16_neon);
    }
    aom_var_2d_u8 = Some(aom_var_2d_u8_c);
    if flags & HAS_NEON != 0 {
        aom_var_2d_u8 = Some(aom_var_2d_u8_neon);
    }
    aom_variance128x128 = Some(aom_variance128x128_c);
    if flags & HAS_NEON != 0 {
        aom_variance128x128 = Some(aom_variance128x128_neon);
    }
    aom_variance128x64 = Some(aom_variance128x64_c);
    if flags & HAS_NEON != 0 {
        aom_variance128x64 = Some(aom_variance128x64_neon);
    }
    aom_variance16x16 = Some(aom_variance16x16_c);
    if flags & HAS_NEON != 0 {
        aom_variance16x16 = Some(aom_variance16x16_neon);
    }
    aom_variance16x32 = Some(aom_variance16x32_c);
    if flags & HAS_NEON != 0 {
        aom_variance16x32 = Some(aom_variance16x32_neon);
    }
    aom_variance16x4 = Some(aom_variance16x4_c);
    if flags & HAS_NEON != 0 {
        aom_variance16x4 = Some(aom_variance16x4_neon);
    }
    aom_variance16x64 = Some(aom_variance16x64_c);
    if flags & HAS_NEON != 0 {
        aom_variance16x64 = Some(aom_variance16x64_neon);
    }
    aom_variance16x8 = Some(aom_variance16x8_c);
    if flags & HAS_NEON != 0 {
        aom_variance16x8 = Some(aom_variance16x8_neon);
    }
    aom_variance32x16 = Some(aom_variance32x16_c);
    if flags & HAS_NEON != 0 {
        aom_variance32x16 = Some(aom_variance32x16_neon);
    }
    aom_variance32x32 = Some(aom_variance32x32_c);
    if flags & HAS_NEON != 0 {
        aom_variance32x32 = Some(aom_variance32x32_neon);
    }
    aom_variance32x64 = Some(aom_variance32x64_c);
    if flags & HAS_NEON != 0 {
        aom_variance32x64 = Some(aom_variance32x64_neon);
    }
    aom_variance32x8 = Some(aom_variance32x8_c);
    if flags & HAS_NEON != 0 {
        aom_variance32x8 = Some(aom_variance32x8_neon);
    }
    aom_variance4x16 = Some(aom_variance4x16_c);
    if flags & HAS_NEON != 0 {
        aom_variance4x16 = Some(aom_variance4x16_neon);
    }
    aom_variance4x4 = Some(aom_variance4x4_c);
    if flags & HAS_NEON != 0 {
        aom_variance4x4 = Some(aom_variance4x4_neon);
    }
    aom_variance4x8 = Some(aom_variance4x8_c);
    if flags & HAS_NEON != 0 {
        aom_variance4x8 = Some(aom_variance4x8_neon);
    }
    aom_variance64x128 = Some(aom_variance64x128_c);
    if flags & HAS_NEON != 0 {
        aom_variance64x128 = Some(aom_variance64x128_neon);
    }
    aom_variance64x16 = Some(aom_variance64x16_c);
    if flags & HAS_NEON != 0 {
        aom_variance64x16 = Some(aom_variance64x16_neon);
    }
    aom_variance64x32 = Some(aom_variance64x32_c);
    if flags & HAS_NEON != 0 {
        aom_variance64x32 = Some(aom_variance64x32_neon);
    }
    aom_variance64x64 = Some(aom_variance64x64_c);
    if flags & HAS_NEON != 0 {
        aom_variance64x64 = Some(aom_variance64x64_neon);
    }
    aom_variance8x16 = Some(aom_variance8x16_c);
    if flags & HAS_NEON != 0 {
        aom_variance8x16 = Some(aom_variance8x16_neon);
    }
    aom_variance8x32 = Some(aom_variance8x32_c);
    if flags & HAS_NEON != 0 {
        aom_variance8x32 = Some(aom_variance8x32_neon);
    }
    aom_variance8x4 = Some(aom_variance8x4_c);
    if flags & HAS_NEON != 0 {
        aom_variance8x4 = Some(aom_variance8x4_neon);
    }
    aom_variance8x8 = Some(aom_variance8x8_c);
    if flags & HAS_NEON != 0 {
        aom_variance8x8 = Some(aom_variance8x8_neon);
    }
}
#[cfg(target_arch = "x86_64")]
unsafe extern "C-unwind" fn setup_rtcd_internal() {
    let flags: i32 = x86_simd_caps();
    aom_dc_128_predictor_16x32 = Some(aom_dc_128_predictor_16x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_16x32 = Some(aom_dc_128_predictor_16x32_sse2);
    }
    aom_dc_128_predictor_16x4 = Some(aom_dc_128_predictor_16x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_16x4 = Some(aom_dc_128_predictor_16x4_sse2);
    }
    aom_dc_128_predictor_16x64 = Some(aom_dc_128_predictor_16x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_16x64 = Some(aom_dc_128_predictor_16x64_sse2);
    }
    aom_dc_128_predictor_16x8 = Some(aom_dc_128_predictor_16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_16x8 = Some(aom_dc_128_predictor_16x8_sse2);
    }
    aom_dc_128_predictor_32x16 = Some(aom_dc_128_predictor_32x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_32x16 = Some(aom_dc_128_predictor_32x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_128_predictor_32x16 = Some(aom_dc_128_predictor_32x16_avx2);
    }
    aom_dc_128_predictor_32x32 = Some(aom_dc_128_predictor_32x32_c);
    if flags & HAS_AVX2 != 0 {
        aom_dc_128_predictor_32x32 = Some(aom_dc_128_predictor_32x32_avx2);
    }
    aom_dc_128_predictor_32x64 = Some(aom_dc_128_predictor_32x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_32x64 = Some(aom_dc_128_predictor_32x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_128_predictor_32x64 = Some(aom_dc_128_predictor_32x64_avx2);
    }
    aom_dc_128_predictor_32x8 = Some(aom_dc_128_predictor_32x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_32x8 = Some(aom_dc_128_predictor_32x8_sse2);
    }
    aom_dc_128_predictor_4x16 = Some(aom_dc_128_predictor_4x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_4x16 = Some(aom_dc_128_predictor_4x16_sse2);
    }
    aom_dc_128_predictor_4x8 = Some(aom_dc_128_predictor_4x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_4x8 = Some(aom_dc_128_predictor_4x8_sse2);
    }
    aom_dc_128_predictor_64x16 = Some(aom_dc_128_predictor_64x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_64x16 = Some(aom_dc_128_predictor_64x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_128_predictor_64x16 = Some(aom_dc_128_predictor_64x16_avx2);
    }
    aom_dc_128_predictor_64x32 = Some(aom_dc_128_predictor_64x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_64x32 = Some(aom_dc_128_predictor_64x32_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_128_predictor_64x32 = Some(aom_dc_128_predictor_64x32_avx2);
    }
    aom_dc_128_predictor_64x64 = Some(aom_dc_128_predictor_64x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_64x64 = Some(aom_dc_128_predictor_64x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_128_predictor_64x64 = Some(aom_dc_128_predictor_64x64_avx2);
    }
    aom_dc_128_predictor_8x16 = Some(aom_dc_128_predictor_8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_8x16 = Some(aom_dc_128_predictor_8x16_sse2);
    }
    aom_dc_128_predictor_8x32 = Some(aom_dc_128_predictor_8x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_8x32 = Some(aom_dc_128_predictor_8x32_sse2);
    }
    aom_dc_128_predictor_8x4 = Some(aom_dc_128_predictor_8x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_128_predictor_8x4 = Some(aom_dc_128_predictor_8x4_sse2);
    }
    aom_dc_left_predictor_16x32 = Some(aom_dc_left_predictor_16x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_16x32 = Some(aom_dc_left_predictor_16x32_sse2);
    }
    aom_dc_left_predictor_16x4 = Some(aom_dc_left_predictor_16x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_16x4 = Some(aom_dc_left_predictor_16x4_sse2);
    }
    aom_dc_left_predictor_16x64 = Some(aom_dc_left_predictor_16x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_16x64 = Some(aom_dc_left_predictor_16x64_sse2);
    }
    aom_dc_left_predictor_16x8 = Some(aom_dc_left_predictor_16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_16x8 = Some(aom_dc_left_predictor_16x8_sse2);
    }
    aom_dc_left_predictor_32x16 = Some(aom_dc_left_predictor_32x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_32x16 = Some(aom_dc_left_predictor_32x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_left_predictor_32x16 = Some(aom_dc_left_predictor_32x16_avx2);
    }
    aom_dc_left_predictor_32x32 = Some(aom_dc_left_predictor_32x32_c);
    if flags & HAS_AVX2 != 0 {
        aom_dc_left_predictor_32x32 = Some(aom_dc_left_predictor_32x32_avx2);
    }
    aom_dc_left_predictor_32x64 = Some(aom_dc_left_predictor_32x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_32x64 = Some(aom_dc_left_predictor_32x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_left_predictor_32x64 = Some(aom_dc_left_predictor_32x64_avx2);
    }
    aom_dc_left_predictor_32x8 = Some(aom_dc_left_predictor_32x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_32x8 = Some(aom_dc_left_predictor_32x8_sse2);
    }
    aom_dc_left_predictor_4x16 = Some(aom_dc_left_predictor_4x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_4x16 = Some(aom_dc_left_predictor_4x16_sse2);
    }
    aom_dc_left_predictor_4x8 = Some(aom_dc_left_predictor_4x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_4x8 = Some(aom_dc_left_predictor_4x8_sse2);
    }
    aom_dc_left_predictor_64x16 = Some(aom_dc_left_predictor_64x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_64x16 = Some(aom_dc_left_predictor_64x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_left_predictor_64x16 = Some(aom_dc_left_predictor_64x16_avx2);
    }
    aom_dc_left_predictor_64x32 = Some(aom_dc_left_predictor_64x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_64x32 = Some(aom_dc_left_predictor_64x32_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_left_predictor_64x32 = Some(aom_dc_left_predictor_64x32_avx2);
    }
    aom_dc_left_predictor_64x64 = Some(aom_dc_left_predictor_64x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_64x64 = Some(aom_dc_left_predictor_64x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_left_predictor_64x64 = Some(aom_dc_left_predictor_64x64_avx2);
    }
    aom_dc_left_predictor_8x16 = Some(aom_dc_left_predictor_8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_8x16 = Some(aom_dc_left_predictor_8x16_sse2);
    }
    aom_dc_left_predictor_8x32 = Some(aom_dc_left_predictor_8x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_8x32 = Some(aom_dc_left_predictor_8x32_sse2);
    }
    aom_dc_left_predictor_8x4 = Some(aom_dc_left_predictor_8x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_left_predictor_8x4 = Some(aom_dc_left_predictor_8x4_sse2);
    }
    aom_dc_predictor_16x32 = Some(aom_dc_predictor_16x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_16x32 = Some(aom_dc_predictor_16x32_sse2);
    }
    aom_dc_predictor_16x4 = Some(aom_dc_predictor_16x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_16x4 = Some(aom_dc_predictor_16x4_sse2);
    }
    aom_dc_predictor_16x64 = Some(aom_dc_predictor_16x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_16x64 = Some(aom_dc_predictor_16x64_sse2);
    }
    aom_dc_predictor_16x8 = Some(aom_dc_predictor_16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_16x8 = Some(aom_dc_predictor_16x8_sse2);
    }
    aom_dc_predictor_32x16 = Some(aom_dc_predictor_32x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_32x16 = Some(aom_dc_predictor_32x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_predictor_32x16 = Some(aom_dc_predictor_32x16_avx2);
    }
    aom_dc_predictor_32x32 = Some(aom_dc_predictor_32x32_c);
    if flags & HAS_AVX2 != 0 {
        aom_dc_predictor_32x32 = Some(aom_dc_predictor_32x32_avx2);
    }
    aom_dc_predictor_32x64 = Some(aom_dc_predictor_32x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_32x64 = Some(aom_dc_predictor_32x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_predictor_32x64 = Some(aom_dc_predictor_32x64_avx2);
    }
    aom_dc_predictor_32x8 = Some(aom_dc_predictor_32x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_32x8 = Some(aom_dc_predictor_32x8_sse2);
    }
    aom_dc_predictor_4x16 = Some(aom_dc_predictor_4x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_4x16 = Some(aom_dc_predictor_4x16_sse2);
    }
    aom_dc_predictor_4x8 = Some(aom_dc_predictor_4x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_4x8 = Some(aom_dc_predictor_4x8_sse2);
    }
    aom_dc_predictor_64x16 = Some(aom_dc_predictor_64x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_64x16 = Some(aom_dc_predictor_64x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_predictor_64x16 = Some(aom_dc_predictor_64x16_avx2);
    }
    aom_dc_predictor_64x32 = Some(aom_dc_predictor_64x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_64x32 = Some(aom_dc_predictor_64x32_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_predictor_64x32 = Some(aom_dc_predictor_64x32_avx2);
    }
    aom_dc_predictor_64x64 = Some(aom_dc_predictor_64x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_64x64 = Some(aom_dc_predictor_64x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_predictor_64x64 = Some(aom_dc_predictor_64x64_avx2);
    }
    aom_dc_predictor_8x16 = Some(aom_dc_predictor_8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_8x16 = Some(aom_dc_predictor_8x16_sse2);
    }
    aom_dc_predictor_8x32 = Some(aom_dc_predictor_8x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_8x32 = Some(aom_dc_predictor_8x32_sse2);
    }
    aom_dc_predictor_8x4 = Some(aom_dc_predictor_8x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_predictor_8x4 = Some(aom_dc_predictor_8x4_sse2);
    }
    aom_dc_top_predictor_16x32 = Some(aom_dc_top_predictor_16x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_16x32 = Some(aom_dc_top_predictor_16x32_sse2);
    }
    aom_dc_top_predictor_16x4 = Some(aom_dc_top_predictor_16x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_16x4 = Some(aom_dc_top_predictor_16x4_sse2);
    }
    aom_dc_top_predictor_16x64 = Some(aom_dc_top_predictor_16x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_16x64 = Some(aom_dc_top_predictor_16x64_sse2);
    }
    aom_dc_top_predictor_16x8 = Some(aom_dc_top_predictor_16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_16x8 = Some(aom_dc_top_predictor_16x8_sse2);
    }
    aom_dc_top_predictor_32x16 = Some(aom_dc_top_predictor_32x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_32x16 = Some(aom_dc_top_predictor_32x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_top_predictor_32x16 = Some(aom_dc_top_predictor_32x16_avx2);
    }
    aom_dc_top_predictor_32x32 = Some(aom_dc_top_predictor_32x32_c);
    if flags & HAS_AVX2 != 0 {
        aom_dc_top_predictor_32x32 = Some(aom_dc_top_predictor_32x32_avx2);
    }
    aom_dc_top_predictor_32x64 = Some(aom_dc_top_predictor_32x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_32x64 = Some(aom_dc_top_predictor_32x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_top_predictor_32x64 = Some(aom_dc_top_predictor_32x64_avx2);
    }
    aom_dc_top_predictor_32x8 = Some(aom_dc_top_predictor_32x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_32x8 = Some(aom_dc_top_predictor_32x8_sse2);
    }
    aom_dc_top_predictor_4x16 = Some(aom_dc_top_predictor_4x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_4x16 = Some(aom_dc_top_predictor_4x16_sse2);
    }
    aom_dc_top_predictor_4x8 = Some(aom_dc_top_predictor_4x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_4x8 = Some(aom_dc_top_predictor_4x8_sse2);
    }
    aom_dc_top_predictor_64x16 = Some(aom_dc_top_predictor_64x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_64x16 = Some(aom_dc_top_predictor_64x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_top_predictor_64x16 = Some(aom_dc_top_predictor_64x16_avx2);
    }
    aom_dc_top_predictor_64x32 = Some(aom_dc_top_predictor_64x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_64x32 = Some(aom_dc_top_predictor_64x32_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_top_predictor_64x32 = Some(aom_dc_top_predictor_64x32_avx2);
    }
    aom_dc_top_predictor_64x64 = Some(aom_dc_top_predictor_64x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_64x64 = Some(aom_dc_top_predictor_64x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_dc_top_predictor_64x64 = Some(aom_dc_top_predictor_64x64_avx2);
    }
    aom_dc_top_predictor_8x16 = Some(aom_dc_top_predictor_8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_8x16 = Some(aom_dc_top_predictor_8x16_sse2);
    }
    aom_dc_top_predictor_8x32 = Some(aom_dc_top_predictor_8x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_8x32 = Some(aom_dc_top_predictor_8x32_sse2);
    }
    aom_dc_top_predictor_8x4 = Some(aom_dc_top_predictor_8x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_dc_top_predictor_8x4 = Some(aom_dc_top_predictor_8x4_sse2);
    }
    aom_get_blk_sse_sum = Some(aom_get_blk_sse_sum_c);
    if flags & HAS_SSE2 != 0 {
        aom_get_blk_sse_sum = Some(aom_get_blk_sse_sum_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_get_blk_sse_sum = Some(aom_get_blk_sse_sum_avx2);
    }
    aom_get_var_sse_sum_16x16_dual = Some(aom_get_var_sse_sum_16x16_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_get_var_sse_sum_16x16_dual = Some(aom_get_var_sse_sum_16x16_dual_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_get_var_sse_sum_16x16_dual = Some(aom_get_var_sse_sum_16x16_dual_avx2);
    }
    aom_get_var_sse_sum_8x8_quad = Some(aom_get_var_sse_sum_8x8_quad_c);
    if flags & HAS_SSE2 != 0 {
        aom_get_var_sse_sum_8x8_quad = Some(aom_get_var_sse_sum_8x8_quad_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_get_var_sse_sum_8x8_quad = Some(aom_get_var_sse_sum_8x8_quad_avx2);
    }
    aom_h_predictor_16x32 = Some(aom_h_predictor_16x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_16x32 = Some(aom_h_predictor_16x32_sse2);
    }
    aom_h_predictor_16x4 = Some(aom_h_predictor_16x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_16x4 = Some(aom_h_predictor_16x4_sse2);
    }
    aom_h_predictor_16x64 = Some(aom_h_predictor_16x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_16x64 = Some(aom_h_predictor_16x64_sse2);
    }
    aom_h_predictor_16x8 = Some(aom_h_predictor_16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_16x8 = Some(aom_h_predictor_16x8_sse2);
    }
    aom_h_predictor_32x16 = Some(aom_h_predictor_32x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_32x16 = Some(aom_h_predictor_32x16_sse2);
    }
    aom_h_predictor_32x32 = Some(aom_h_predictor_32x32_c);
    if flags & HAS_AVX2 != 0 {
        aom_h_predictor_32x32 = Some(aom_h_predictor_32x32_avx2);
    }
    aom_h_predictor_32x64 = Some(aom_h_predictor_32x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_32x64 = Some(aom_h_predictor_32x64_sse2);
    }
    aom_h_predictor_32x8 = Some(aom_h_predictor_32x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_32x8 = Some(aom_h_predictor_32x8_sse2);
    }
    aom_h_predictor_4x16 = Some(aom_h_predictor_4x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_4x16 = Some(aom_h_predictor_4x16_sse2);
    }
    aom_h_predictor_4x8 = Some(aom_h_predictor_4x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_4x8 = Some(aom_h_predictor_4x8_sse2);
    }
    aom_h_predictor_64x16 = Some(aom_h_predictor_64x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_64x16 = Some(aom_h_predictor_64x16_sse2);
    }
    aom_h_predictor_64x32 = Some(aom_h_predictor_64x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_64x32 = Some(aom_h_predictor_64x32_sse2);
    }
    aom_h_predictor_64x64 = Some(aom_h_predictor_64x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_64x64 = Some(aom_h_predictor_64x64_sse2);
    }
    aom_h_predictor_8x16 = Some(aom_h_predictor_8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_8x16 = Some(aom_h_predictor_8x16_sse2);
    }
    aom_h_predictor_8x32 = Some(aom_h_predictor_8x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_8x32 = Some(aom_h_predictor_8x32_sse2);
    }
    aom_h_predictor_8x4 = Some(aom_h_predictor_8x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_h_predictor_8x4 = Some(aom_h_predictor_8x4_sse2);
    }
    aom_hadamard_16x16 = Some(aom_hadamard_16x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_hadamard_16x16 = Some(aom_hadamard_16x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_hadamard_16x16 = Some(aom_hadamard_16x16_avx2);
    }
    aom_hadamard_32x32 = Some(aom_hadamard_32x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_hadamard_32x32 = Some(aom_hadamard_32x32_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_hadamard_32x32 = Some(aom_hadamard_32x32_avx2);
    }
    aom_hadamard_4x4 = Some(aom_hadamard_4x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_hadamard_4x4 = Some(aom_hadamard_4x4_sse2);
    }
    aom_hadamard_8x8 = Some(aom_hadamard_8x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_hadamard_8x8 = Some(aom_hadamard_8x8_sse2);
    }
    aom_hadamard_lp_16x16 = Some(aom_hadamard_lp_16x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_hadamard_lp_16x16 = Some(aom_hadamard_lp_16x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_hadamard_lp_16x16 = Some(aom_hadamard_lp_16x16_avx2);
    }
    aom_hadamard_lp_8x8 = Some(aom_hadamard_lp_8x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_hadamard_lp_8x8 = Some(aom_hadamard_lp_8x8_sse2);
    }
    aom_hadamard_lp_8x8_dual = Some(aom_hadamard_lp_8x8_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_hadamard_lp_8x8_dual = Some(aom_hadamard_lp_8x8_dual_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_hadamard_lp_8x8_dual = Some(aom_hadamard_lp_8x8_dual_avx2);
    }
    aom_highbd_10_mse16x16 = Some(aom_highbd_10_mse16x16_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_mse16x16 = Some(aom_highbd_10_mse16x16_avx2);
    }
    aom_highbd_10_variance128x128 = Some(aom_highbd_10_variance128x128_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance128x128 = Some(aom_highbd_10_variance128x128_avx2);
    }
    aom_highbd_10_variance128x64 = Some(aom_highbd_10_variance128x64_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance128x64 = Some(aom_highbd_10_variance128x64_avx2);
    }
    aom_highbd_10_variance16x16 = Some(aom_highbd_10_variance16x16_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance16x16 = Some(aom_highbd_10_variance16x16_avx2);
    }
    aom_highbd_10_variance16x32 = Some(aom_highbd_10_variance16x32_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance16x32 = Some(aom_highbd_10_variance16x32_avx2);
    }
    aom_highbd_10_variance16x64 = Some(aom_highbd_10_variance16x64_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance16x64 = Some(aom_highbd_10_variance16x64_avx2);
    }
    aom_highbd_10_variance16x8 = Some(aom_highbd_10_variance16x8_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance16x8 = Some(aom_highbd_10_variance16x8_avx2);
    }
    aom_highbd_10_variance32x16 = Some(aom_highbd_10_variance32x16_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance32x16 = Some(aom_highbd_10_variance32x16_avx2);
    }
    aom_highbd_10_variance32x32 = Some(aom_highbd_10_variance32x32_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance32x32 = Some(aom_highbd_10_variance32x32_avx2);
    }
    aom_highbd_10_variance32x64 = Some(aom_highbd_10_variance32x64_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance32x64 = Some(aom_highbd_10_variance32x64_avx2);
    }
    aom_highbd_10_variance32x8 = Some(aom_highbd_10_variance32x8_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance32x8 = Some(aom_highbd_10_variance32x8_avx2);
    }
    aom_highbd_10_variance4x4 = Some(aom_highbd_10_variance4x4_c);
    if flags & HAS_SSE4_1 != 0 {
        aom_highbd_10_variance4x4 = Some(aom_highbd_10_variance4x4_sse4_1);
    }
    aom_highbd_10_variance64x128 = Some(aom_highbd_10_variance64x128_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance64x128 = Some(aom_highbd_10_variance64x128_avx2);
    }
    aom_highbd_10_variance64x16 = Some(aom_highbd_10_variance64x16_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance64x16 = Some(aom_highbd_10_variance64x16_avx2);
    }
    aom_highbd_10_variance64x32 = Some(aom_highbd_10_variance64x32_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance64x32 = Some(aom_highbd_10_variance64x32_avx2);
    }
    aom_highbd_10_variance64x64 = Some(aom_highbd_10_variance64x64_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance64x64 = Some(aom_highbd_10_variance64x64_avx2);
    }
    aom_highbd_10_variance8x16 = Some(aom_highbd_10_variance8x16_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance8x16 = Some(aom_highbd_10_variance8x16_avx2);
    }
    aom_highbd_10_variance8x32 = Some(aom_highbd_10_variance8x32_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance8x32 = Some(aom_highbd_10_variance8x32_avx2);
    }
    aom_highbd_10_variance8x8 = Some(aom_highbd_10_variance8x8_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_10_variance8x8 = Some(aom_highbd_10_variance8x8_avx2);
    }
    aom_highbd_12_variance4x4 = Some(aom_highbd_12_variance4x4_c);
    if flags & HAS_SSE4_1 != 0 {
        aom_highbd_12_variance4x4 = Some(aom_highbd_12_variance4x4_sse4_1);
    }
    aom_highbd_8_variance4x4 = Some(aom_highbd_8_variance4x4_c);
    if flags & HAS_SSE4_1 != 0 {
        aom_highbd_8_variance4x4 = Some(aom_highbd_8_variance4x4_sse4_1);
    }
    aom_highbd_dc_128_predictor_16x16 = Some(aom_highbd_dc_128_predictor_16x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_128_predictor_16x16 = Some(aom_highbd_dc_128_predictor_16x16_sse2);
    }
    aom_highbd_dc_128_predictor_16x32 = Some(aom_highbd_dc_128_predictor_16x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_128_predictor_16x32 = Some(aom_highbd_dc_128_predictor_16x32_sse2);
    }
    aom_highbd_dc_128_predictor_16x8 = Some(aom_highbd_dc_128_predictor_16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_128_predictor_16x8 = Some(aom_highbd_dc_128_predictor_16x8_sse2);
    }
    aom_highbd_dc_128_predictor_32x16 = Some(aom_highbd_dc_128_predictor_32x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_128_predictor_32x16 = Some(aom_highbd_dc_128_predictor_32x16_sse2);
    }
    aom_highbd_dc_128_predictor_32x32 = Some(aom_highbd_dc_128_predictor_32x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_128_predictor_32x32 = Some(aom_highbd_dc_128_predictor_32x32_sse2);
    }
    aom_highbd_dc_128_predictor_4x4 = Some(aom_highbd_dc_128_predictor_4x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_128_predictor_4x4 = Some(aom_highbd_dc_128_predictor_4x4_sse2);
    }
    aom_highbd_dc_128_predictor_4x8 = Some(aom_highbd_dc_128_predictor_4x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_128_predictor_4x8 = Some(aom_highbd_dc_128_predictor_4x8_sse2);
    }
    aom_highbd_dc_128_predictor_8x16 = Some(aom_highbd_dc_128_predictor_8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_128_predictor_8x16 = Some(aom_highbd_dc_128_predictor_8x16_sse2);
    }
    aom_highbd_dc_128_predictor_8x4 = Some(aom_highbd_dc_128_predictor_8x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_128_predictor_8x4 = Some(aom_highbd_dc_128_predictor_8x4_sse2);
    }
    aom_highbd_dc_128_predictor_8x8 = Some(aom_highbd_dc_128_predictor_8x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_128_predictor_8x8 = Some(aom_highbd_dc_128_predictor_8x8_sse2);
    }
    aom_highbd_dc_left_predictor_16x16 = Some(aom_highbd_dc_left_predictor_16x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_left_predictor_16x16 = Some(aom_highbd_dc_left_predictor_16x16_sse2);
    }
    aom_highbd_dc_left_predictor_16x32 = Some(aom_highbd_dc_left_predictor_16x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_left_predictor_16x32 = Some(aom_highbd_dc_left_predictor_16x32_sse2);
    }
    aom_highbd_dc_left_predictor_16x8 = Some(aom_highbd_dc_left_predictor_16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_left_predictor_16x8 = Some(aom_highbd_dc_left_predictor_16x8_sse2);
    }
    aom_highbd_dc_left_predictor_32x16 = Some(aom_highbd_dc_left_predictor_32x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_left_predictor_32x16 = Some(aom_highbd_dc_left_predictor_32x16_sse2);
    }
    aom_highbd_dc_left_predictor_32x32 = Some(aom_highbd_dc_left_predictor_32x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_left_predictor_32x32 = Some(aom_highbd_dc_left_predictor_32x32_sse2);
    }
    aom_highbd_dc_left_predictor_4x4 = Some(aom_highbd_dc_left_predictor_4x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_left_predictor_4x4 = Some(aom_highbd_dc_left_predictor_4x4_sse2);
    }
    aom_highbd_dc_left_predictor_4x8 = Some(aom_highbd_dc_left_predictor_4x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_left_predictor_4x8 = Some(aom_highbd_dc_left_predictor_4x8_sse2);
    }
    aom_highbd_dc_left_predictor_8x16 = Some(aom_highbd_dc_left_predictor_8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_left_predictor_8x16 = Some(aom_highbd_dc_left_predictor_8x16_sse2);
    }
    aom_highbd_dc_left_predictor_8x4 = Some(aom_highbd_dc_left_predictor_8x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_left_predictor_8x4 = Some(aom_highbd_dc_left_predictor_8x4_sse2);
    }
    aom_highbd_dc_left_predictor_8x8 = Some(aom_highbd_dc_left_predictor_8x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_left_predictor_8x8 = Some(aom_highbd_dc_left_predictor_8x8_sse2);
    }
    aom_highbd_dc_predictor_16x32 = Some(aom_highbd_dc_predictor_16x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_predictor_16x32 = Some(aom_highbd_dc_predictor_16x32_sse2);
    }
    aom_highbd_dc_predictor_16x8 = Some(aom_highbd_dc_predictor_16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_predictor_16x8 = Some(aom_highbd_dc_predictor_16x8_sse2);
    }
    aom_highbd_dc_predictor_32x16 = Some(aom_highbd_dc_predictor_32x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_predictor_32x16 = Some(aom_highbd_dc_predictor_32x16_sse2);
    }
    aom_highbd_dc_predictor_4x8 = Some(aom_highbd_dc_predictor_4x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_predictor_4x8 = Some(aom_highbd_dc_predictor_4x8_sse2);
    }
    aom_highbd_dc_predictor_8x16 = Some(aom_highbd_dc_predictor_8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_predictor_8x16 = Some(aom_highbd_dc_predictor_8x16_sse2);
    }
    aom_highbd_dc_predictor_8x4 = Some(aom_highbd_dc_predictor_8x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_predictor_8x4 = Some(aom_highbd_dc_predictor_8x4_sse2);
    }
    aom_highbd_dc_top_predictor_16x16 = Some(aom_highbd_dc_top_predictor_16x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_top_predictor_16x16 = Some(aom_highbd_dc_top_predictor_16x16_sse2);
    }
    aom_highbd_dc_top_predictor_16x32 = Some(aom_highbd_dc_top_predictor_16x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_top_predictor_16x32 = Some(aom_highbd_dc_top_predictor_16x32_sse2);
    }
    aom_highbd_dc_top_predictor_16x8 = Some(aom_highbd_dc_top_predictor_16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_top_predictor_16x8 = Some(aom_highbd_dc_top_predictor_16x8_sse2);
    }
    aom_highbd_dc_top_predictor_32x16 = Some(aom_highbd_dc_top_predictor_32x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_top_predictor_32x16 = Some(aom_highbd_dc_top_predictor_32x16_sse2);
    }
    aom_highbd_dc_top_predictor_32x32 = Some(aom_highbd_dc_top_predictor_32x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_top_predictor_32x32 = Some(aom_highbd_dc_top_predictor_32x32_sse2);
    }
    aom_highbd_dc_top_predictor_4x4 = Some(aom_highbd_dc_top_predictor_4x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_top_predictor_4x4 = Some(aom_highbd_dc_top_predictor_4x4_sse2);
    }
    aom_highbd_dc_top_predictor_4x8 = Some(aom_highbd_dc_top_predictor_4x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_top_predictor_4x8 = Some(aom_highbd_dc_top_predictor_4x8_sse2);
    }
    aom_highbd_dc_top_predictor_8x16 = Some(aom_highbd_dc_top_predictor_8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_top_predictor_8x16 = Some(aom_highbd_dc_top_predictor_8x16_sse2);
    }
    aom_highbd_dc_top_predictor_8x4 = Some(aom_highbd_dc_top_predictor_8x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_top_predictor_8x4 = Some(aom_highbd_dc_top_predictor_8x4_sse2);
    }
    aom_highbd_dc_top_predictor_8x8 = Some(aom_highbd_dc_top_predictor_8x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_dc_top_predictor_8x8 = Some(aom_highbd_dc_top_predictor_8x8_sse2);
    }
    aom_highbd_h_predictor_16x16 = Some(aom_highbd_h_predictor_16x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_h_predictor_16x16 = Some(aom_highbd_h_predictor_16x16_sse2);
    }
    aom_highbd_h_predictor_16x32 = Some(aom_highbd_h_predictor_16x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_h_predictor_16x32 = Some(aom_highbd_h_predictor_16x32_sse2);
    }
    aom_highbd_h_predictor_16x8 = Some(aom_highbd_h_predictor_16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_h_predictor_16x8 = Some(aom_highbd_h_predictor_16x8_sse2);
    }
    aom_highbd_h_predictor_32x16 = Some(aom_highbd_h_predictor_32x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_h_predictor_32x16 = Some(aom_highbd_h_predictor_32x16_sse2);
    }
    aom_highbd_h_predictor_32x32 = Some(aom_highbd_h_predictor_32x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_h_predictor_32x32 = Some(aom_highbd_h_predictor_32x32_sse2);
    }
    aom_highbd_h_predictor_4x4 = Some(aom_highbd_h_predictor_4x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_h_predictor_4x4 = Some(aom_highbd_h_predictor_4x4_sse2);
    }
    aom_highbd_h_predictor_4x8 = Some(aom_highbd_h_predictor_4x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_h_predictor_4x8 = Some(aom_highbd_h_predictor_4x8_sse2);
    }
    aom_highbd_h_predictor_8x16 = Some(aom_highbd_h_predictor_8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_h_predictor_8x16 = Some(aom_highbd_h_predictor_8x16_sse2);
    }
    aom_highbd_h_predictor_8x4 = Some(aom_highbd_h_predictor_8x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_h_predictor_8x4 = Some(aom_highbd_h_predictor_8x4_sse2);
    }
    aom_highbd_h_predictor_8x8 = Some(aom_highbd_h_predictor_8x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_h_predictor_8x8 = Some(aom_highbd_h_predictor_8x8_sse2);
    }
    aom_highbd_hadamard_16x16 = Some(aom_highbd_hadamard_16x16_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_hadamard_16x16 = Some(aom_highbd_hadamard_16x16_avx2);
    }
    aom_highbd_hadamard_32x32 = Some(aom_highbd_hadamard_32x32_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_hadamard_32x32 = Some(aom_highbd_hadamard_32x32_avx2);
    }
    aom_highbd_hadamard_8x8 = Some(aom_highbd_hadamard_8x8_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_hadamard_8x8 = Some(aom_highbd_hadamard_8x8_avx2);
    }
    aom_highbd_lpf_horizontal_14 = Some(aom_highbd_lpf_horizontal_14_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_horizontal_14 = Some(aom_highbd_lpf_horizontal_14_sse2);
    }
    aom_highbd_lpf_horizontal_14_dual = Some(aom_highbd_lpf_horizontal_14_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_horizontal_14_dual = Some(aom_highbd_lpf_horizontal_14_dual_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_highbd_lpf_horizontal_14_dual = Some(aom_highbd_lpf_horizontal_14_dual_avx2);
    }
    aom_highbd_lpf_horizontal_4 = Some(aom_highbd_lpf_horizontal_4_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_horizontal_4 = Some(aom_highbd_lpf_horizontal_4_sse2);
    }
    aom_highbd_lpf_horizontal_4_dual = Some(aom_highbd_lpf_horizontal_4_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_horizontal_4_dual = Some(aom_highbd_lpf_horizontal_4_dual_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_highbd_lpf_horizontal_4_dual = Some(aom_highbd_lpf_horizontal_4_dual_avx2);
    }
    aom_highbd_lpf_horizontal_6 = Some(aom_highbd_lpf_horizontal_6_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_horizontal_6 = Some(aom_highbd_lpf_horizontal_6_sse2);
    }
    aom_highbd_lpf_horizontal_6_dual = Some(aom_highbd_lpf_horizontal_6_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_horizontal_6_dual = Some(aom_highbd_lpf_horizontal_6_dual_sse2);
    }
    aom_highbd_lpf_horizontal_8 = Some(aom_highbd_lpf_horizontal_8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_horizontal_8 = Some(aom_highbd_lpf_horizontal_8_sse2);
    }
    aom_highbd_lpf_horizontal_8_dual = Some(aom_highbd_lpf_horizontal_8_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_horizontal_8_dual = Some(aom_highbd_lpf_horizontal_8_dual_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_highbd_lpf_horizontal_8_dual = Some(aom_highbd_lpf_horizontal_8_dual_avx2);
    }
    aom_highbd_lpf_vertical_14 = Some(aom_highbd_lpf_vertical_14_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_vertical_14 = Some(aom_highbd_lpf_vertical_14_sse2);
    }
    aom_highbd_lpf_vertical_14_dual = Some(aom_highbd_lpf_vertical_14_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_vertical_14_dual = Some(aom_highbd_lpf_vertical_14_dual_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_highbd_lpf_vertical_14_dual = Some(aom_highbd_lpf_vertical_14_dual_avx2);
    }
    aom_highbd_lpf_vertical_4 = Some(aom_highbd_lpf_vertical_4_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_vertical_4 = Some(aom_highbd_lpf_vertical_4_sse2);
    }
    aom_highbd_lpf_vertical_4_dual = Some(aom_highbd_lpf_vertical_4_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_vertical_4_dual = Some(aom_highbd_lpf_vertical_4_dual_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_highbd_lpf_vertical_4_dual = Some(aom_highbd_lpf_vertical_4_dual_avx2);
    }
    aom_highbd_lpf_vertical_6 = Some(aom_highbd_lpf_vertical_6_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_vertical_6 = Some(aom_highbd_lpf_vertical_6_sse2);
    }
    aom_highbd_lpf_vertical_6_dual = Some(aom_highbd_lpf_vertical_6_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_vertical_6_dual = Some(aom_highbd_lpf_vertical_6_dual_sse2);
    }
    aom_highbd_lpf_vertical_8 = Some(aom_highbd_lpf_vertical_8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_vertical_8 = Some(aom_highbd_lpf_vertical_8_sse2);
    }
    aom_highbd_lpf_vertical_8_dual = Some(aom_highbd_lpf_vertical_8_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_lpf_vertical_8_dual = Some(aom_highbd_lpf_vertical_8_dual_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_highbd_lpf_vertical_8_dual = Some(aom_highbd_lpf_vertical_8_dual_avx2);
    }
    aom_highbd_quantize_b = Some(aom_highbd_quantize_b_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_quantize_b = Some(aom_highbd_quantize_b_avx2);
    }
    aom_highbd_quantize_b_32x32 = Some(aom_highbd_quantize_b_32x32_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_quantize_b_32x32 = Some(aom_highbd_quantize_b_32x32_avx2);
    }
    aom_highbd_quantize_b_32x32_adaptive = Some(aom_highbd_quantize_b_32x32_adaptive_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_quantize_b_32x32_adaptive = Some(aom_highbd_quantize_b_32x32_adaptive_avx2);
    }
    aom_highbd_quantize_b_64x64 = Some(aom_highbd_quantize_b_64x64_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_quantize_b_64x64 = Some(aom_highbd_quantize_b_64x64_avx2);
    }
    aom_highbd_quantize_b_64x64_adaptive = Some(aom_highbd_quantize_b_64x64_adaptive_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_quantize_b_64x64_adaptive = Some(aom_highbd_quantize_b_64x64_adaptive_sse2);
    }
    aom_highbd_quantize_b_adaptive = Some(aom_highbd_quantize_b_adaptive_c);
    if flags & HAS_AVX2 != 0 {
        aom_highbd_quantize_b_adaptive = Some(aom_highbd_quantize_b_adaptive_avx2);
    }
    aom_highbd_sse = Some(aom_highbd_sse_c);
    if flags & HAS_SSE4_1 != 0 {
        aom_highbd_sse = Some(aom_highbd_sse_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        aom_highbd_sse = Some(aom_highbd_sse_avx2);
    }
    aom_highbd_subtract_block = Some(aom_highbd_subtract_block_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_subtract_block = Some(aom_highbd_subtract_block_sse2);
    }
    aom_highbd_v_predictor_16x32 = Some(aom_highbd_v_predictor_16x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_v_predictor_16x32 = Some(aom_highbd_v_predictor_16x32_sse2);
    }
    aom_highbd_v_predictor_16x8 = Some(aom_highbd_v_predictor_16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_v_predictor_16x8 = Some(aom_highbd_v_predictor_16x8_sse2);
    }
    aom_highbd_v_predictor_32x16 = Some(aom_highbd_v_predictor_32x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_v_predictor_32x16 = Some(aom_highbd_v_predictor_32x16_sse2);
    }
    aom_highbd_v_predictor_4x8 = Some(aom_highbd_v_predictor_4x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_v_predictor_4x8 = Some(aom_highbd_v_predictor_4x8_sse2);
    }
    aom_highbd_v_predictor_8x16 = Some(aom_highbd_v_predictor_8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_v_predictor_8x16 = Some(aom_highbd_v_predictor_8x16_sse2);
    }
    aom_highbd_v_predictor_8x4 = Some(aom_highbd_v_predictor_8x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_highbd_v_predictor_8x4 = Some(aom_highbd_v_predictor_8x4_sse2);
    }
    aom_lpf_horizontal_14 = Some(aom_lpf_horizontal_14_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_horizontal_14 = Some(aom_lpf_horizontal_14_sse2);
    }
    aom_lpf_horizontal_14_dual = Some(aom_lpf_horizontal_14_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_horizontal_14_dual = Some(aom_lpf_horizontal_14_dual_sse2);
    }
    aom_lpf_horizontal_14_quad = Some(aom_lpf_horizontal_14_quad_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_horizontal_14_quad = Some(aom_lpf_horizontal_14_quad_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_lpf_horizontal_14_quad = Some(aom_lpf_horizontal_14_quad_avx2);
    }
    aom_lpf_horizontal_4 = Some(aom_lpf_horizontal_4_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_horizontal_4 = Some(aom_lpf_horizontal_4_sse2);
    }
    aom_lpf_horizontal_4_dual = Some(aom_lpf_horizontal_4_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_horizontal_4_dual = Some(aom_lpf_horizontal_4_dual_sse2);
    }
    aom_lpf_horizontal_4_quad = Some(aom_lpf_horizontal_4_quad_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_horizontal_4_quad = Some(aom_lpf_horizontal_4_quad_sse2);
    }
    aom_lpf_horizontal_6 = Some(aom_lpf_horizontal_6_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_horizontal_6 = Some(aom_lpf_horizontal_6_sse2);
    }
    aom_lpf_horizontal_6_dual = Some(aom_lpf_horizontal_6_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_horizontal_6_dual = Some(aom_lpf_horizontal_6_dual_sse2);
    }
    aom_lpf_horizontal_6_quad = Some(aom_lpf_horizontal_6_quad_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_horizontal_6_quad = Some(aom_lpf_horizontal_6_quad_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_lpf_horizontal_6_quad = Some(aom_lpf_horizontal_6_quad_avx2);
    }
    aom_lpf_horizontal_8 = Some(aom_lpf_horizontal_8_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_horizontal_8 = Some(aom_lpf_horizontal_8_sse2);
    }
    aom_lpf_horizontal_8_dual = Some(aom_lpf_horizontal_8_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_horizontal_8_dual = Some(aom_lpf_horizontal_8_dual_sse2);
    }
    aom_lpf_horizontal_8_quad = Some(aom_lpf_horizontal_8_quad_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_horizontal_8_quad = Some(aom_lpf_horizontal_8_quad_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_lpf_horizontal_8_quad = Some(aom_lpf_horizontal_8_quad_avx2);
    }
    aom_lpf_vertical_14 = Some(aom_lpf_vertical_14_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_vertical_14 = Some(aom_lpf_vertical_14_sse2);
    }
    aom_lpf_vertical_14_dual = Some(aom_lpf_vertical_14_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_vertical_14_dual = Some(aom_lpf_vertical_14_dual_sse2);
    }
    aom_lpf_vertical_14_quad = Some(aom_lpf_vertical_14_quad_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_vertical_14_quad = Some(aom_lpf_vertical_14_quad_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_lpf_vertical_14_quad = Some(aom_lpf_vertical_14_quad_avx2);
    }
    aom_lpf_vertical_4 = Some(aom_lpf_vertical_4_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_vertical_4 = Some(aom_lpf_vertical_4_sse2);
    }
    aom_lpf_vertical_4_dual = Some(aom_lpf_vertical_4_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_vertical_4_dual = Some(aom_lpf_vertical_4_dual_sse2);
    }
    aom_lpf_vertical_4_quad = Some(aom_lpf_vertical_4_quad_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_vertical_4_quad = Some(aom_lpf_vertical_4_quad_sse2);
    }
    aom_lpf_vertical_6 = Some(aom_lpf_vertical_6_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_vertical_6 = Some(aom_lpf_vertical_6_sse2);
    }
    aom_lpf_vertical_6_dual = Some(aom_lpf_vertical_6_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_vertical_6_dual = Some(aom_lpf_vertical_6_dual_sse2);
    }
    aom_lpf_vertical_6_quad = Some(aom_lpf_vertical_6_quad_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_vertical_6_quad = Some(aom_lpf_vertical_6_quad_sse2);
    }
    aom_lpf_vertical_8 = Some(aom_lpf_vertical_8_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_vertical_8 = Some(aom_lpf_vertical_8_sse2);
    }
    aom_lpf_vertical_8_dual = Some(aom_lpf_vertical_8_dual_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_vertical_8_dual = Some(aom_lpf_vertical_8_dual_sse2);
    }
    aom_lpf_vertical_8_quad = Some(aom_lpf_vertical_8_quad_c);
    if flags & HAS_SSE2 != 0 {
        aom_lpf_vertical_8_quad = Some(aom_lpf_vertical_8_quad_sse2);
    }
    aom_mse16x16 = Some(aom_mse16x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_mse16x16 = Some(aom_mse16x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_mse16x16 = Some(aom_mse16x16_avx2);
    }
    aom_mse16x8 = Some(aom_mse16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_mse16x8 = Some(aom_mse16x8_sse2);
    }
    aom_mse8x16 = Some(aom_mse8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_mse8x16 = Some(aom_mse8x16_sse2);
    }
    aom_mse8x8 = Some(aom_mse8x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_mse8x8 = Some(aom_mse8x8_sse2);
    }
    aom_mse_16xh_16bit = Some(aom_mse_16xh_16bit_c);
    if flags & HAS_SSE2 != 0 {
        aom_mse_16xh_16bit = Some(aom_mse_16xh_16bit_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_mse_16xh_16bit = Some(aom_mse_16xh_16bit_avx2);
    }
    aom_mse_wxh_16bit = Some(aom_mse_wxh_16bit_c);
    if flags & HAS_SSE2 != 0 {
        aom_mse_wxh_16bit = Some(aom_mse_wxh_16bit_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_mse_wxh_16bit = Some(aom_mse_wxh_16bit_avx2);
    }
    aom_mse_wxh_16bit_highbd = Some(aom_mse_wxh_16bit_highbd_c);
    if flags & HAS_SSE2 != 0 {
        aom_mse_wxh_16bit_highbd = Some(aom_mse_wxh_16bit_highbd_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_mse_wxh_16bit_highbd = Some(aom_mse_wxh_16bit_highbd_avx2);
    }
    aom_paeth_predictor_16x16 = Some(aom_paeth_predictor_16x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_16x16 = Some(aom_paeth_predictor_16x16_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        aom_paeth_predictor_16x16 = Some(aom_paeth_predictor_16x16_avx2);
    }
    aom_paeth_predictor_16x32 = Some(aom_paeth_predictor_16x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_16x32 = Some(aom_paeth_predictor_16x32_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        aom_paeth_predictor_16x32 = Some(aom_paeth_predictor_16x32_avx2);
    }
    aom_paeth_predictor_16x4 = Some(aom_paeth_predictor_16x4_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_16x4 = Some(aom_paeth_predictor_16x4_ssse3);
    }
    aom_paeth_predictor_16x64 = Some(aom_paeth_predictor_16x64_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_16x64 = Some(aom_paeth_predictor_16x64_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        aom_paeth_predictor_16x64 = Some(aom_paeth_predictor_16x64_avx2);
    }
    aom_paeth_predictor_16x8 = Some(aom_paeth_predictor_16x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_16x8 = Some(aom_paeth_predictor_16x8_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        aom_paeth_predictor_16x8 = Some(aom_paeth_predictor_16x8_avx2);
    }
    aom_paeth_predictor_32x16 = Some(aom_paeth_predictor_32x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_32x16 = Some(aom_paeth_predictor_32x16_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        aom_paeth_predictor_32x16 = Some(aom_paeth_predictor_32x16_avx2);
    }
    aom_paeth_predictor_32x32 = Some(aom_paeth_predictor_32x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_32x32 = Some(aom_paeth_predictor_32x32_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        aom_paeth_predictor_32x32 = Some(aom_paeth_predictor_32x32_avx2);
    }
    aom_paeth_predictor_32x64 = Some(aom_paeth_predictor_32x64_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_32x64 = Some(aom_paeth_predictor_32x64_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        aom_paeth_predictor_32x64 = Some(aom_paeth_predictor_32x64_avx2);
    }
    aom_paeth_predictor_32x8 = Some(aom_paeth_predictor_32x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_32x8 = Some(aom_paeth_predictor_32x8_ssse3);
    }
    aom_paeth_predictor_4x16 = Some(aom_paeth_predictor_4x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_4x16 = Some(aom_paeth_predictor_4x16_ssse3);
    }
    aom_paeth_predictor_4x4 = Some(aom_paeth_predictor_4x4_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_4x4 = Some(aom_paeth_predictor_4x4_ssse3);
    }
    aom_paeth_predictor_4x8 = Some(aom_paeth_predictor_4x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_4x8 = Some(aom_paeth_predictor_4x8_ssse3);
    }
    aom_paeth_predictor_64x16 = Some(aom_paeth_predictor_64x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_64x16 = Some(aom_paeth_predictor_64x16_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        aom_paeth_predictor_64x16 = Some(aom_paeth_predictor_64x16_avx2);
    }
    aom_paeth_predictor_64x32 = Some(aom_paeth_predictor_64x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_64x32 = Some(aom_paeth_predictor_64x32_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        aom_paeth_predictor_64x32 = Some(aom_paeth_predictor_64x32_avx2);
    }
    aom_paeth_predictor_64x64 = Some(aom_paeth_predictor_64x64_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_64x64 = Some(aom_paeth_predictor_64x64_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        aom_paeth_predictor_64x64 = Some(aom_paeth_predictor_64x64_avx2);
    }
    aom_paeth_predictor_8x16 = Some(aom_paeth_predictor_8x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_8x16 = Some(aom_paeth_predictor_8x16_ssse3);
    }
    aom_paeth_predictor_8x32 = Some(aom_paeth_predictor_8x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_8x32 = Some(aom_paeth_predictor_8x32_ssse3);
    }
    aom_paeth_predictor_8x4 = Some(aom_paeth_predictor_8x4_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_8x4 = Some(aom_paeth_predictor_8x4_ssse3);
    }
    aom_paeth_predictor_8x8 = Some(aom_paeth_predictor_8x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_paeth_predictor_8x8 = Some(aom_paeth_predictor_8x8_ssse3);
    }
    aom_quantize_b = Some(aom_quantize_b_c);
    if flags & HAS_SSE2 != 0 {
        aom_quantize_b = Some(aom_quantize_b_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_quantize_b = Some(aom_quantize_b_avx2);
    }
    aom_quantize_b_32x32 = Some(aom_quantize_b_32x32_c);
    if flags & HAS_AVX2 != 0 {
        aom_quantize_b_32x32 = Some(aom_quantize_b_32x32_avx2);
    }
    aom_quantize_b_64x64 = Some(aom_quantize_b_64x64_c);
    if flags & HAS_SSSE3 != 0 {
        aom_quantize_b_64x64 = Some(aom_quantize_b_64x64_ssse3);
    }
    if flags & HAS_AVX2 != 0 {
        aom_quantize_b_64x64 = Some(aom_quantize_b_64x64_avx2);
    }
    aom_smooth_h_predictor_16x16 = Some(aom_smooth_h_predictor_16x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_16x16 = Some(aom_smooth_h_predictor_16x16_ssse3);
    }
    aom_smooth_h_predictor_16x32 = Some(aom_smooth_h_predictor_16x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_16x32 = Some(aom_smooth_h_predictor_16x32_ssse3);
    }
    aom_smooth_h_predictor_16x4 = Some(aom_smooth_h_predictor_16x4_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_16x4 = Some(aom_smooth_h_predictor_16x4_ssse3);
    }
    aom_smooth_h_predictor_16x64 = Some(aom_smooth_h_predictor_16x64_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_16x64 = Some(aom_smooth_h_predictor_16x64_ssse3);
    }
    aom_smooth_h_predictor_16x8 = Some(aom_smooth_h_predictor_16x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_16x8 = Some(aom_smooth_h_predictor_16x8_ssse3);
    }
    aom_smooth_h_predictor_32x16 = Some(aom_smooth_h_predictor_32x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_32x16 = Some(aom_smooth_h_predictor_32x16_ssse3);
    }
    aom_smooth_h_predictor_32x32 = Some(aom_smooth_h_predictor_32x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_32x32 = Some(aom_smooth_h_predictor_32x32_ssse3);
    }
    aom_smooth_h_predictor_32x64 = Some(aom_smooth_h_predictor_32x64_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_32x64 = Some(aom_smooth_h_predictor_32x64_ssse3);
    }
    aom_smooth_h_predictor_32x8 = Some(aom_smooth_h_predictor_32x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_32x8 = Some(aom_smooth_h_predictor_32x8_ssse3);
    }
    aom_smooth_h_predictor_4x16 = Some(aom_smooth_h_predictor_4x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_4x16 = Some(aom_smooth_h_predictor_4x16_ssse3);
    }
    aom_smooth_h_predictor_4x4 = Some(aom_smooth_h_predictor_4x4_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_4x4 = Some(aom_smooth_h_predictor_4x4_ssse3);
    }
    aom_smooth_h_predictor_4x8 = Some(aom_smooth_h_predictor_4x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_4x8 = Some(aom_smooth_h_predictor_4x8_ssse3);
    }
    aom_smooth_h_predictor_64x16 = Some(aom_smooth_h_predictor_64x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_64x16 = Some(aom_smooth_h_predictor_64x16_ssse3);
    }
    aom_smooth_h_predictor_64x32 = Some(aom_smooth_h_predictor_64x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_64x32 = Some(aom_smooth_h_predictor_64x32_ssse3);
    }
    aom_smooth_h_predictor_64x64 = Some(aom_smooth_h_predictor_64x64_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_64x64 = Some(aom_smooth_h_predictor_64x64_ssse3);
    }
    aom_smooth_h_predictor_8x16 = Some(aom_smooth_h_predictor_8x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_8x16 = Some(aom_smooth_h_predictor_8x16_ssse3);
    }
    aom_smooth_h_predictor_8x32 = Some(aom_smooth_h_predictor_8x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_8x32 = Some(aom_smooth_h_predictor_8x32_ssse3);
    }
    aom_smooth_h_predictor_8x4 = Some(aom_smooth_h_predictor_8x4_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_8x4 = Some(aom_smooth_h_predictor_8x4_ssse3);
    }
    aom_smooth_h_predictor_8x8 = Some(aom_smooth_h_predictor_8x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_h_predictor_8x8 = Some(aom_smooth_h_predictor_8x8_ssse3);
    }
    aom_smooth_predictor_16x16 = Some(aom_smooth_predictor_16x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_16x16 = Some(aom_smooth_predictor_16x16_ssse3);
    }
    aom_smooth_predictor_16x32 = Some(aom_smooth_predictor_16x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_16x32 = Some(aom_smooth_predictor_16x32_ssse3);
    }
    aom_smooth_predictor_16x4 = Some(aom_smooth_predictor_16x4_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_16x4 = Some(aom_smooth_predictor_16x4_ssse3);
    }
    aom_smooth_predictor_16x64 = Some(aom_smooth_predictor_16x64_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_16x64 = Some(aom_smooth_predictor_16x64_ssse3);
    }
    aom_smooth_predictor_16x8 = Some(aom_smooth_predictor_16x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_16x8 = Some(aom_smooth_predictor_16x8_ssse3);
    }
    aom_smooth_predictor_32x16 = Some(aom_smooth_predictor_32x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_32x16 = Some(aom_smooth_predictor_32x16_ssse3);
    }
    aom_smooth_predictor_32x32 = Some(aom_smooth_predictor_32x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_32x32 = Some(aom_smooth_predictor_32x32_ssse3);
    }
    aom_smooth_predictor_32x64 = Some(aom_smooth_predictor_32x64_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_32x64 = Some(aom_smooth_predictor_32x64_ssse3);
    }
    aom_smooth_predictor_32x8 = Some(aom_smooth_predictor_32x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_32x8 = Some(aom_smooth_predictor_32x8_ssse3);
    }
    aom_smooth_predictor_4x16 = Some(aom_smooth_predictor_4x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_4x16 = Some(aom_smooth_predictor_4x16_ssse3);
    }
    aom_smooth_predictor_4x4 = Some(aom_smooth_predictor_4x4_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_4x4 = Some(aom_smooth_predictor_4x4_ssse3);
    }
    aom_smooth_predictor_4x8 = Some(aom_smooth_predictor_4x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_4x8 = Some(aom_smooth_predictor_4x8_ssse3);
    }
    aom_smooth_predictor_64x16 = Some(aom_smooth_predictor_64x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_64x16 = Some(aom_smooth_predictor_64x16_ssse3);
    }
    aom_smooth_predictor_64x32 = Some(aom_smooth_predictor_64x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_64x32 = Some(aom_smooth_predictor_64x32_ssse3);
    }
    aom_smooth_predictor_64x64 = Some(aom_smooth_predictor_64x64_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_64x64 = Some(aom_smooth_predictor_64x64_ssse3);
    }
    aom_smooth_predictor_8x16 = Some(aom_smooth_predictor_8x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_8x16 = Some(aom_smooth_predictor_8x16_ssse3);
    }
    aom_smooth_predictor_8x32 = Some(aom_smooth_predictor_8x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_8x32 = Some(aom_smooth_predictor_8x32_ssse3);
    }
    aom_smooth_predictor_8x4 = Some(aom_smooth_predictor_8x4_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_8x4 = Some(aom_smooth_predictor_8x4_ssse3);
    }
    aom_smooth_predictor_8x8 = Some(aom_smooth_predictor_8x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_predictor_8x8 = Some(aom_smooth_predictor_8x8_ssse3);
    }
    aom_smooth_v_predictor_16x16 = Some(aom_smooth_v_predictor_16x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_16x16 = Some(aom_smooth_v_predictor_16x16_ssse3);
    }
    aom_smooth_v_predictor_16x32 = Some(aom_smooth_v_predictor_16x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_16x32 = Some(aom_smooth_v_predictor_16x32_ssse3);
    }
    aom_smooth_v_predictor_16x4 = Some(aom_smooth_v_predictor_16x4_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_16x4 = Some(aom_smooth_v_predictor_16x4_ssse3);
    }
    aom_smooth_v_predictor_16x64 = Some(aom_smooth_v_predictor_16x64_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_16x64 = Some(aom_smooth_v_predictor_16x64_ssse3);
    }
    aom_smooth_v_predictor_16x8 = Some(aom_smooth_v_predictor_16x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_16x8 = Some(aom_smooth_v_predictor_16x8_ssse3);
    }
    aom_smooth_v_predictor_32x16 = Some(aom_smooth_v_predictor_32x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_32x16 = Some(aom_smooth_v_predictor_32x16_ssse3);
    }
    aom_smooth_v_predictor_32x32 = Some(aom_smooth_v_predictor_32x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_32x32 = Some(aom_smooth_v_predictor_32x32_ssse3);
    }
    aom_smooth_v_predictor_32x64 = Some(aom_smooth_v_predictor_32x64_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_32x64 = Some(aom_smooth_v_predictor_32x64_ssse3);
    }
    aom_smooth_v_predictor_32x8 = Some(aom_smooth_v_predictor_32x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_32x8 = Some(aom_smooth_v_predictor_32x8_ssse3);
    }
    aom_smooth_v_predictor_4x16 = Some(aom_smooth_v_predictor_4x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_4x16 = Some(aom_smooth_v_predictor_4x16_ssse3);
    }
    aom_smooth_v_predictor_4x4 = Some(aom_smooth_v_predictor_4x4_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_4x4 = Some(aom_smooth_v_predictor_4x4_ssse3);
    }
    aom_smooth_v_predictor_4x8 = Some(aom_smooth_v_predictor_4x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_4x8 = Some(aom_smooth_v_predictor_4x8_ssse3);
    }
    aom_smooth_v_predictor_64x16 = Some(aom_smooth_v_predictor_64x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_64x16 = Some(aom_smooth_v_predictor_64x16_ssse3);
    }
    aom_smooth_v_predictor_64x32 = Some(aom_smooth_v_predictor_64x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_64x32 = Some(aom_smooth_v_predictor_64x32_ssse3);
    }
    aom_smooth_v_predictor_64x64 = Some(aom_smooth_v_predictor_64x64_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_64x64 = Some(aom_smooth_v_predictor_64x64_ssse3);
    }
    aom_smooth_v_predictor_8x16 = Some(aom_smooth_v_predictor_8x16_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_8x16 = Some(aom_smooth_v_predictor_8x16_ssse3);
    }
    aom_smooth_v_predictor_8x32 = Some(aom_smooth_v_predictor_8x32_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_8x32 = Some(aom_smooth_v_predictor_8x32_ssse3);
    }
    aom_smooth_v_predictor_8x4 = Some(aom_smooth_v_predictor_8x4_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_8x4 = Some(aom_smooth_v_predictor_8x4_ssse3);
    }
    aom_smooth_v_predictor_8x8 = Some(aom_smooth_v_predictor_8x8_c);
    if flags & HAS_SSSE3 != 0 {
        aom_smooth_v_predictor_8x8 = Some(aom_smooth_v_predictor_8x8_ssse3);
    }
    aom_sse = Some(aom_sse_c);
    if flags & HAS_SSE4_1 != 0 {
        aom_sse = Some(aom_sse_sse4_1);
    }
    if flags & HAS_AVX2 != 0 {
        aom_sse = Some(aom_sse_avx2);
    }
    aom_subtract_block = Some(aom_subtract_block_c);
    if flags & HAS_AVX2 != 0 {
        aom_subtract_block = Some(aom_subtract_block_avx2);
    }
    aom_sum_squares_2d_i16 = Some(aom_sum_squares_2d_i16_c);
    if flags & HAS_SSE2 != 0 {
        aom_sum_squares_2d_i16 = Some(aom_sum_squares_2d_i16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_sum_squares_2d_i16 = Some(aom_sum_squares_2d_i16_avx2);
    }
    aom_sum_squares_i16 = Some(aom_sum_squares_i16_c);
    if flags & HAS_SSE2 != 0 {
        aom_sum_squares_i16 = Some(aom_sum_squares_i16_sse2);
    }
    aom_sum_sse_2d_i16 = Some(aom_sum_sse_2d_i16_c);
    if flags & HAS_SSE2 != 0 {
        aom_sum_sse_2d_i16 = Some(aom_sum_sse_2d_i16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_sum_sse_2d_i16 = Some(aom_sum_sse_2d_i16_avx2);
    }
    aom_v_predictor_16x32 = Some(aom_v_predictor_16x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_16x32 = Some(aom_v_predictor_16x32_sse2);
    }
    aom_v_predictor_16x4 = Some(aom_v_predictor_16x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_16x4 = Some(aom_v_predictor_16x4_sse2);
    }
    aom_v_predictor_16x64 = Some(aom_v_predictor_16x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_16x64 = Some(aom_v_predictor_16x64_sse2);
    }
    aom_v_predictor_16x8 = Some(aom_v_predictor_16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_16x8 = Some(aom_v_predictor_16x8_sse2);
    }
    aom_v_predictor_32x16 = Some(aom_v_predictor_32x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_32x16 = Some(aom_v_predictor_32x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_v_predictor_32x16 = Some(aom_v_predictor_32x16_avx2);
    }
    aom_v_predictor_32x32 = Some(aom_v_predictor_32x32_c);
    if flags & HAS_AVX2 != 0 {
        aom_v_predictor_32x32 = Some(aom_v_predictor_32x32_avx2);
    }
    aom_v_predictor_32x64 = Some(aom_v_predictor_32x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_32x64 = Some(aom_v_predictor_32x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_v_predictor_32x64 = Some(aom_v_predictor_32x64_avx2);
    }
    aom_v_predictor_32x8 = Some(aom_v_predictor_32x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_32x8 = Some(aom_v_predictor_32x8_sse2);
    }
    aom_v_predictor_4x16 = Some(aom_v_predictor_4x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_4x16 = Some(aom_v_predictor_4x16_sse2);
    }
    aom_v_predictor_4x8 = Some(aom_v_predictor_4x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_4x8 = Some(aom_v_predictor_4x8_sse2);
    }
    aom_v_predictor_64x16 = Some(aom_v_predictor_64x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_64x16 = Some(aom_v_predictor_64x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_v_predictor_64x16 = Some(aom_v_predictor_64x16_avx2);
    }
    aom_v_predictor_64x32 = Some(aom_v_predictor_64x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_64x32 = Some(aom_v_predictor_64x32_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_v_predictor_64x32 = Some(aom_v_predictor_64x32_avx2);
    }
    aom_v_predictor_64x64 = Some(aom_v_predictor_64x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_64x64 = Some(aom_v_predictor_64x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_v_predictor_64x64 = Some(aom_v_predictor_64x64_avx2);
    }
    aom_v_predictor_8x16 = Some(aom_v_predictor_8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_8x16 = Some(aom_v_predictor_8x16_sse2);
    }
    aom_v_predictor_8x32 = Some(aom_v_predictor_8x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_8x32 = Some(aom_v_predictor_8x32_sse2);
    }
    aom_v_predictor_8x4 = Some(aom_v_predictor_8x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_v_predictor_8x4 = Some(aom_v_predictor_8x4_sse2);
    }
    aom_var_2d_u16 = Some(aom_var_2d_u16_c);
    if flags & HAS_SSE2 != 0 {
        aom_var_2d_u16 = Some(aom_var_2d_u16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_var_2d_u16 = Some(aom_var_2d_u16_avx2);
    }
    aom_var_2d_u8 = Some(aom_var_2d_u8_c);
    if flags & HAS_SSE2 != 0 {
        aom_var_2d_u8 = Some(aom_var_2d_u8_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_var_2d_u8 = Some(aom_var_2d_u8_avx2);
    }
    aom_variance128x128 = Some(aom_variance128x128_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance128x128 = Some(aom_variance128x128_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance128x128 = Some(aom_variance128x128_avx2);
    }
    aom_variance128x64 = Some(aom_variance128x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance128x64 = Some(aom_variance128x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance128x64 = Some(aom_variance128x64_avx2);
    }
    aom_variance16x16 = Some(aom_variance16x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance16x16 = Some(aom_variance16x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance16x16 = Some(aom_variance16x16_avx2);
    }
    aom_variance16x32 = Some(aom_variance16x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance16x32 = Some(aom_variance16x32_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance16x32 = Some(aom_variance16x32_avx2);
    }
    aom_variance16x4 = Some(aom_variance16x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance16x4 = Some(aom_variance16x4_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance16x4 = Some(aom_variance16x4_avx2);
    }
    aom_variance16x64 = Some(aom_variance16x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance16x64 = Some(aom_variance16x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance16x64 = Some(aom_variance16x64_avx2);
    }
    aom_variance16x8 = Some(aom_variance16x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance16x8 = Some(aom_variance16x8_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance16x8 = Some(aom_variance16x8_avx2);
    }
    aom_variance32x16 = Some(aom_variance32x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance32x16 = Some(aom_variance32x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance32x16 = Some(aom_variance32x16_avx2);
    }
    aom_variance32x32 = Some(aom_variance32x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance32x32 = Some(aom_variance32x32_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance32x32 = Some(aom_variance32x32_avx2);
    }
    aom_variance32x64 = Some(aom_variance32x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance32x64 = Some(aom_variance32x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance32x64 = Some(aom_variance32x64_avx2);
    }
    aom_variance32x8 = Some(aom_variance32x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance32x8 = Some(aom_variance32x8_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance32x8 = Some(aom_variance32x8_avx2);
    }
    aom_variance4x16 = Some(aom_variance4x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance4x16 = Some(aom_variance4x16_sse2);
    }
    aom_variance4x4 = Some(aom_variance4x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance4x4 = Some(aom_variance4x4_sse2);
    }
    aom_variance4x8 = Some(aom_variance4x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance4x8 = Some(aom_variance4x8_sse2);
    }
    aom_variance64x128 = Some(aom_variance64x128_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance64x128 = Some(aom_variance64x128_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance64x128 = Some(aom_variance64x128_avx2);
    }
    aom_variance64x16 = Some(aom_variance64x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance64x16 = Some(aom_variance64x16_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance64x16 = Some(aom_variance64x16_avx2);
    }
    aom_variance64x32 = Some(aom_variance64x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance64x32 = Some(aom_variance64x32_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance64x32 = Some(aom_variance64x32_avx2);
    }
    aom_variance64x64 = Some(aom_variance64x64_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance64x64 = Some(aom_variance64x64_sse2);
    }
    if flags & HAS_AVX2 != 0 {
        aom_variance64x64 = Some(aom_variance64x64_avx2);
    }
    aom_variance8x16 = Some(aom_variance8x16_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance8x16 = Some(aom_variance8x16_sse2);
    }
    aom_variance8x32 = Some(aom_variance8x32_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance8x32 = Some(aom_variance8x32_sse2);
    }
    aom_variance8x4 = Some(aom_variance8x4_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance8x4 = Some(aom_variance8x4_sse2);
    }
    aom_variance8x8 = Some(aom_variance8x8_c);
    if flags & HAS_SSE2 != 0 {
        aom_variance8x8 = Some(aom_variance8x8_sse2);
    }
}
unsafe extern "C-unwind" fn aom_once(func: Option<unsafe extern "C-unwind" fn() -> ()>) {
    static LOCK: std::sync::Once = std::sync::Once::new();
    LOCK.call_once(|| {
        if let Some(routine) = func {
            unsafe { routine() }
        }
    });
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_dsp_rtcd")]
pub unsafe extern "C-unwind" fn aom_dsp_rtcd() {
    aom_once(Some(setup_rtcd_internal));
}
