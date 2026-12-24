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

// Ported from upstream/aom/av1/common/reconintra.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

#[cfg(target_arch = "aarch64")]
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_dc_128_predictor_16x16, aom_dc_128_predictor_4x4, aom_dc_128_predictor_8x8,
    aom_dc_left_predictor_16x16, aom_dc_left_predictor_4x4, aom_dc_left_predictor_8x8,
    aom_dc_predictor_16x16, aom_dc_predictor_4x4, aom_dc_predictor_8x8, aom_dc_top_predictor_16x16,
    aom_dc_top_predictor_4x4, aom_dc_top_predictor_8x8, aom_h_predictor_16x16, aom_h_predictor_4x4,
    aom_h_predictor_8x8, aom_highbd_dc_128_predictor_16x4, aom_highbd_dc_128_predictor_16x64,
    aom_highbd_dc_128_predictor_32x64, aom_highbd_dc_128_predictor_32x8,
    aom_highbd_dc_128_predictor_4x16, aom_highbd_dc_128_predictor_64x16,
    aom_highbd_dc_128_predictor_64x32, aom_highbd_dc_128_predictor_64x64,
    aom_highbd_dc_128_predictor_8x32, aom_highbd_dc_left_predictor_16x4,
    aom_highbd_dc_left_predictor_16x64, aom_highbd_dc_left_predictor_32x64,
    aom_highbd_dc_left_predictor_32x8, aom_highbd_dc_left_predictor_4x16,
    aom_highbd_dc_left_predictor_64x16, aom_highbd_dc_left_predictor_64x32,
    aom_highbd_dc_left_predictor_64x64, aom_highbd_dc_left_predictor_8x32,
    aom_highbd_dc_predictor_16x16, aom_highbd_dc_predictor_16x4, aom_highbd_dc_predictor_16x64,
    aom_highbd_dc_predictor_32x32, aom_highbd_dc_predictor_32x64, aom_highbd_dc_predictor_32x8,
    aom_highbd_dc_predictor_4x16, aom_highbd_dc_predictor_4x4, aom_highbd_dc_predictor_64x16,
    aom_highbd_dc_predictor_64x32, aom_highbd_dc_predictor_64x64, aom_highbd_dc_predictor_8x32,
    aom_highbd_dc_predictor_8x8, aom_highbd_dc_top_predictor_16x4,
    aom_highbd_dc_top_predictor_16x64, aom_highbd_dc_top_predictor_32x64,
    aom_highbd_dc_top_predictor_32x8, aom_highbd_dc_top_predictor_4x16,
    aom_highbd_dc_top_predictor_64x16, aom_highbd_dc_top_predictor_64x32,
    aom_highbd_dc_top_predictor_64x64, aom_highbd_dc_top_predictor_8x32,
    aom_highbd_h_predictor_16x4, aom_highbd_h_predictor_16x64, aom_highbd_h_predictor_32x64,
    aom_highbd_h_predictor_32x8, aom_highbd_h_predictor_4x16, aom_highbd_h_predictor_64x16,
    aom_highbd_h_predictor_64x32, aom_highbd_h_predictor_64x64, aom_highbd_h_predictor_8x32,
    aom_highbd_paeth_predictor_16x16, aom_highbd_paeth_predictor_16x32,
    aom_highbd_paeth_predictor_16x4, aom_highbd_paeth_predictor_16x64,
    aom_highbd_paeth_predictor_16x8, aom_highbd_paeth_predictor_32x16,
    aom_highbd_paeth_predictor_32x32, aom_highbd_paeth_predictor_32x64,
    aom_highbd_paeth_predictor_32x8, aom_highbd_paeth_predictor_4x16,
    aom_highbd_paeth_predictor_4x4, aom_highbd_paeth_predictor_4x8,
    aom_highbd_paeth_predictor_64x16, aom_highbd_paeth_predictor_64x32,
    aom_highbd_paeth_predictor_64x64, aom_highbd_paeth_predictor_8x16,
    aom_highbd_paeth_predictor_8x32, aom_highbd_paeth_predictor_8x4,
    aom_highbd_paeth_predictor_8x8, aom_highbd_smooth_h_predictor_16x16,
    aom_highbd_smooth_h_predictor_16x32, aom_highbd_smooth_h_predictor_16x4,
    aom_highbd_smooth_h_predictor_16x64, aom_highbd_smooth_h_predictor_16x8,
    aom_highbd_smooth_h_predictor_32x16, aom_highbd_smooth_h_predictor_32x32,
    aom_highbd_smooth_h_predictor_32x64, aom_highbd_smooth_h_predictor_32x8,
    aom_highbd_smooth_h_predictor_4x16, aom_highbd_smooth_h_predictor_4x4,
    aom_highbd_smooth_h_predictor_4x8, aom_highbd_smooth_h_predictor_64x16,
    aom_highbd_smooth_h_predictor_64x32, aom_highbd_smooth_h_predictor_64x64,
    aom_highbd_smooth_h_predictor_8x16, aom_highbd_smooth_h_predictor_8x32,
    aom_highbd_smooth_h_predictor_8x4, aom_highbd_smooth_h_predictor_8x8,
    aom_highbd_smooth_predictor_16x16, aom_highbd_smooth_predictor_16x32,
    aom_highbd_smooth_predictor_16x4, aom_highbd_smooth_predictor_16x64,
    aom_highbd_smooth_predictor_16x8, aom_highbd_smooth_predictor_32x16,
    aom_highbd_smooth_predictor_32x32, aom_highbd_smooth_predictor_32x64,
    aom_highbd_smooth_predictor_32x8, aom_highbd_smooth_predictor_4x16,
    aom_highbd_smooth_predictor_4x4, aom_highbd_smooth_predictor_4x8,
    aom_highbd_smooth_predictor_64x16, aom_highbd_smooth_predictor_64x32,
    aom_highbd_smooth_predictor_64x64, aom_highbd_smooth_predictor_8x16,
    aom_highbd_smooth_predictor_8x32, aom_highbd_smooth_predictor_8x4,
    aom_highbd_smooth_predictor_8x8, aom_highbd_smooth_v_predictor_16x16,
    aom_highbd_smooth_v_predictor_16x32, aom_highbd_smooth_v_predictor_16x4,
    aom_highbd_smooth_v_predictor_16x64, aom_highbd_smooth_v_predictor_16x8,
    aom_highbd_smooth_v_predictor_32x16, aom_highbd_smooth_v_predictor_32x32,
    aom_highbd_smooth_v_predictor_32x64, aom_highbd_smooth_v_predictor_32x8,
    aom_highbd_smooth_v_predictor_4x16, aom_highbd_smooth_v_predictor_4x4,
    aom_highbd_smooth_v_predictor_4x8, aom_highbd_smooth_v_predictor_64x16,
    aom_highbd_smooth_v_predictor_64x32, aom_highbd_smooth_v_predictor_64x64,
    aom_highbd_smooth_v_predictor_8x16, aom_highbd_smooth_v_predictor_8x32,
    aom_highbd_smooth_v_predictor_8x4, aom_highbd_smooth_v_predictor_8x8,
    aom_highbd_v_predictor_16x16, aom_highbd_v_predictor_16x4, aom_highbd_v_predictor_16x64,
    aom_highbd_v_predictor_32x32, aom_highbd_v_predictor_32x64, aom_highbd_v_predictor_32x8,
    aom_highbd_v_predictor_4x16, aom_highbd_v_predictor_4x4, aom_highbd_v_predictor_64x16,
    aom_highbd_v_predictor_64x32, aom_highbd_v_predictor_64x64, aom_highbd_v_predictor_8x32,
    aom_highbd_v_predictor_8x8, aom_v_predictor_16x16, aom_v_predictor_4x4, aom_v_predictor_8x8,
};
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_dc_128_predictor_16x32, aom_dc_128_predictor_16x4, aom_dc_128_predictor_16x64,
    aom_dc_128_predictor_16x8, aom_dc_128_predictor_32x16, aom_dc_128_predictor_32x32,
    aom_dc_128_predictor_32x64, aom_dc_128_predictor_32x8, aom_dc_128_predictor_4x16,
    aom_dc_128_predictor_4x8, aom_dc_128_predictor_64x16, aom_dc_128_predictor_64x32,
    aom_dc_128_predictor_64x64, aom_dc_128_predictor_8x16, aom_dc_128_predictor_8x32,
    aom_dc_128_predictor_8x4, aom_dc_left_predictor_16x32, aom_dc_left_predictor_16x4,
    aom_dc_left_predictor_16x64, aom_dc_left_predictor_16x8, aom_dc_left_predictor_32x16,
    aom_dc_left_predictor_32x32, aom_dc_left_predictor_32x64, aom_dc_left_predictor_32x8,
    aom_dc_left_predictor_4x16, aom_dc_left_predictor_4x8, aom_dc_left_predictor_64x16,
    aom_dc_left_predictor_64x32, aom_dc_left_predictor_64x64, aom_dc_left_predictor_8x16,
    aom_dc_left_predictor_8x32, aom_dc_left_predictor_8x4, aom_dc_predictor_16x32,
    aom_dc_predictor_16x4, aom_dc_predictor_16x64, aom_dc_predictor_16x8, aom_dc_predictor_32x16,
    aom_dc_predictor_32x32, aom_dc_predictor_32x64, aom_dc_predictor_32x8, aom_dc_predictor_4x16,
    aom_dc_predictor_4x8, aom_dc_predictor_64x16, aom_dc_predictor_64x32, aom_dc_predictor_64x64,
    aom_dc_predictor_8x16, aom_dc_predictor_8x32, aom_dc_predictor_8x4, aom_dc_top_predictor_16x32,
    aom_dc_top_predictor_16x4, aom_dc_top_predictor_16x64, aom_dc_top_predictor_16x8,
    aom_dc_top_predictor_32x16, aom_dc_top_predictor_32x32, aom_dc_top_predictor_32x64,
    aom_dc_top_predictor_32x8, aom_dc_top_predictor_4x16, aom_dc_top_predictor_4x8,
    aom_dc_top_predictor_64x16, aom_dc_top_predictor_64x32, aom_dc_top_predictor_64x64,
    aom_dc_top_predictor_8x16, aom_dc_top_predictor_8x32, aom_dc_top_predictor_8x4,
    aom_h_predictor_16x32, aom_h_predictor_16x4, aom_h_predictor_16x64, aom_h_predictor_16x8,
    aom_h_predictor_32x16, aom_h_predictor_32x32, aom_h_predictor_32x64, aom_h_predictor_32x8,
    aom_h_predictor_4x16, aom_h_predictor_4x8, aom_h_predictor_64x16, aom_h_predictor_64x32,
    aom_h_predictor_64x64, aom_h_predictor_8x16, aom_h_predictor_8x32, aom_h_predictor_8x4,
    aom_highbd_dc_128_predictor_16x16, aom_highbd_dc_128_predictor_16x32,
    aom_highbd_dc_128_predictor_16x8, aom_highbd_dc_128_predictor_32x16,
    aom_highbd_dc_128_predictor_32x32, aom_highbd_dc_128_predictor_4x4,
    aom_highbd_dc_128_predictor_4x8, aom_highbd_dc_128_predictor_8x16,
    aom_highbd_dc_128_predictor_8x4, aom_highbd_dc_128_predictor_8x8,
    aom_highbd_dc_left_predictor_16x16, aom_highbd_dc_left_predictor_16x32,
    aom_highbd_dc_left_predictor_16x8, aom_highbd_dc_left_predictor_32x16,
    aom_highbd_dc_left_predictor_32x32, aom_highbd_dc_left_predictor_4x4,
    aom_highbd_dc_left_predictor_4x8, aom_highbd_dc_left_predictor_8x16,
    aom_highbd_dc_left_predictor_8x4, aom_highbd_dc_left_predictor_8x8,
    aom_highbd_dc_predictor_16x32, aom_highbd_dc_predictor_16x8, aom_highbd_dc_predictor_32x16,
    aom_highbd_dc_predictor_4x8, aom_highbd_dc_predictor_8x16, aom_highbd_dc_predictor_8x4,
    aom_highbd_dc_top_predictor_16x16, aom_highbd_dc_top_predictor_16x32,
    aom_highbd_dc_top_predictor_16x8, aom_highbd_dc_top_predictor_32x16,
    aom_highbd_dc_top_predictor_32x32, aom_highbd_dc_top_predictor_4x4,
    aom_highbd_dc_top_predictor_4x8, aom_highbd_dc_top_predictor_8x16,
    aom_highbd_dc_top_predictor_8x4, aom_highbd_dc_top_predictor_8x8, aom_highbd_h_predictor_16x16,
    aom_highbd_h_predictor_16x32, aom_highbd_h_predictor_16x8, aom_highbd_h_predictor_32x16,
    aom_highbd_h_predictor_32x32, aom_highbd_h_predictor_4x4, aom_highbd_h_predictor_4x8,
    aom_highbd_h_predictor_8x16, aom_highbd_h_predictor_8x4, aom_highbd_h_predictor_8x8,
    aom_highbd_v_predictor_16x32, aom_highbd_v_predictor_16x8, aom_highbd_v_predictor_32x16,
    aom_highbd_v_predictor_4x8, aom_highbd_v_predictor_8x16, aom_highbd_v_predictor_8x4,
    aom_paeth_predictor_16x16, aom_paeth_predictor_16x32, aom_paeth_predictor_16x4,
    aom_paeth_predictor_16x64, aom_paeth_predictor_16x8, aom_paeth_predictor_32x16,
    aom_paeth_predictor_32x32, aom_paeth_predictor_32x64, aom_paeth_predictor_32x8,
    aom_paeth_predictor_4x16, aom_paeth_predictor_4x4, aom_paeth_predictor_4x8,
    aom_paeth_predictor_64x16, aom_paeth_predictor_64x32, aom_paeth_predictor_64x64,
    aom_paeth_predictor_8x16, aom_paeth_predictor_8x32, aom_paeth_predictor_8x4,
    aom_paeth_predictor_8x8, aom_smooth_h_predictor_16x16, aom_smooth_h_predictor_16x32,
    aom_smooth_h_predictor_16x4, aom_smooth_h_predictor_16x64, aom_smooth_h_predictor_16x8,
    aom_smooth_h_predictor_32x16, aom_smooth_h_predictor_32x32, aom_smooth_h_predictor_32x64,
    aom_smooth_h_predictor_32x8, aom_smooth_h_predictor_4x16, aom_smooth_h_predictor_4x4,
    aom_smooth_h_predictor_4x8, aom_smooth_h_predictor_64x16, aom_smooth_h_predictor_64x32,
    aom_smooth_h_predictor_64x64, aom_smooth_h_predictor_8x16, aom_smooth_h_predictor_8x32,
    aom_smooth_h_predictor_8x4, aom_smooth_h_predictor_8x8, aom_smooth_predictor_16x16,
    aom_smooth_predictor_16x32, aom_smooth_predictor_16x4, aom_smooth_predictor_16x64,
    aom_smooth_predictor_16x8, aom_smooth_predictor_32x16, aom_smooth_predictor_32x32,
    aom_smooth_predictor_32x64, aom_smooth_predictor_32x8, aom_smooth_predictor_4x16,
    aom_smooth_predictor_4x4, aom_smooth_predictor_4x8, aom_smooth_predictor_64x16,
    aom_smooth_predictor_64x32, aom_smooth_predictor_64x64, aom_smooth_predictor_8x16,
    aom_smooth_predictor_8x32, aom_smooth_predictor_8x4, aom_smooth_predictor_8x8,
    aom_smooth_v_predictor_16x16, aom_smooth_v_predictor_16x32, aom_smooth_v_predictor_16x4,
    aom_smooth_v_predictor_16x64, aom_smooth_v_predictor_16x8, aom_smooth_v_predictor_32x16,
    aom_smooth_v_predictor_32x32, aom_smooth_v_predictor_32x64, aom_smooth_v_predictor_32x8,
    aom_smooth_v_predictor_4x16, aom_smooth_v_predictor_4x4, aom_smooth_v_predictor_4x8,
    aom_smooth_v_predictor_64x16, aom_smooth_v_predictor_64x32, aom_smooth_v_predictor_64x64,
    aom_smooth_v_predictor_8x16, aom_smooth_v_predictor_8x32, aom_smooth_v_predictor_8x4,
    aom_smooth_v_predictor_8x8, aom_v_predictor_16x32, aom_v_predictor_16x4, aom_v_predictor_16x64,
    aom_v_predictor_16x8, aom_v_predictor_32x16, aom_v_predictor_32x32, aom_v_predictor_32x64,
    aom_v_predictor_32x8, aom_v_predictor_4x16, aom_v_predictor_4x8, aom_v_predictor_64x16,
    aom_v_predictor_64x32, aom_v_predictor_64x64, aom_v_predictor_8x16, aom_v_predictor_8x32,
    aom_v_predictor_8x4,
};
#[cfg(target_arch = "x86_64")]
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
use crate::av1::common::av1_rtcd::{
    av1_dr_prediction_z1, av1_dr_prediction_z2, av1_dr_prediction_z3, av1_filter_intra_edge,
    av1_filter_intra_predictor, av1_highbd_dr_prediction_z1, av1_highbd_dr_prediction_z2,
    av1_highbd_dr_prediction_z3, av1_highbd_filter_intra_edge, av1_highbd_upsample_intra_edge,
    av1_upsample_intra_edge,
};
use crate::av1::common::cfl::{av1_cfl_predict_block, cfl_load_dc_pred, cfl_store_dc_pred};
#[cfg(debug_assertions)]
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::types::*;
use libc::{abs, memcpy, memset};

pub type intra_high_pred_fn =
    Option<unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> ()>;
pub type intra_pred_fn =
    Option<unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> ()>;
pub const NEED_BOTTOMLEFT: u32 = 32;
pub const NEED_ABOVELEFT: u32 = 16;
pub const NEED_ABOVE: u32 = 4;
pub const NEED_LEFT: u32 = 2;
pub const NEED_ABOVERIGHT: u32 = 8;
#[inline]
extern "C-unwind" fn clip_pixel(val: i32) -> u8 {
    return (if val > 255 {
        255
    } else if val < 0 {
        0
    } else {
        val
    }) as u8;
}
#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
#[inline]
extern "C-unwind" fn clip_pixel_highbd(val: i32, bd: i32) -> u16 {
    match bd {
        10 => {
            return clamp(val, 0, 1023) as u16;
        }
        12 => {
            return clamp(val, 0, 4095) as u16;
        }
        8 | _ => {
            return clamp(val, 0, 255) as u16;
        }
    };
}
static mi_size_wide_log2: [u8; 22] = [
    0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 0, 2, 1, 3, 2, 4,
];
static mi_size_high_log2: [u8; 22] = [
    0, 1, 0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5, 4, 5, 2, 0, 3, 1, 4, 2,
];
static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
static mi_size_high: [u8; 22] = [
    1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 4, 1, 8, 2, 16, 4,
];
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
#[cfg(debug_assertions)]
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
static tx_size_wide_unit: [i32; 19] = [1, 2, 4, 8, 16, 1, 2, 2, 4, 4, 8, 8, 16, 1, 4, 2, 8, 4, 16];
static tx_size_high_unit: [i32; 19] = [1, 2, 4, 8, 16, 2, 1, 4, 2, 8, 4, 16, 8, 4, 1, 8, 2, 16, 4];
#[inline]
unsafe extern "C-unwind" fn aom_memset16(
    dest: *mut core::ffi::c_void,
    val: i32,
    length: usize,
) -> *mut core::ffi::c_void {
    let mut i: usize = 0;
    let mut dest16: *mut u16 = dest as *mut u16;
    i = 0 as usize;
    while i < length {
        let fresh0 = dest16;
        dest16 = dest16.offset(1);
        *fresh0 = val as u16;
        i = i.wrapping_add(1);
    }
    return dest;
}
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_uv_mode(mode: UV_PREDICTION_MODE) -> PREDICTION_MODE {
    if cfg!(debug_assertions) as i32 != 0 && !((mode as i32) < UV_INTRA_MODES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mode < UV_INTRA_MODES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            350 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_uv_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    static uv2y: [PREDICTION_MODE; 16] = [
        DC_PRED as i32 as PREDICTION_MODE,
        V_PRED as i32 as PREDICTION_MODE,
        H_PRED as i32 as PREDICTION_MODE,
        D45_PRED as i32 as PREDICTION_MODE,
        D135_PRED as i32 as PREDICTION_MODE,
        D113_PRED as i32 as PREDICTION_MODE,
        D157_PRED as i32 as PREDICTION_MODE,
        D203_PRED as i32 as PREDICTION_MODE,
        D67_PRED as i32 as PREDICTION_MODE,
        SMOOTH_PRED as i32 as PREDICTION_MODE,
        SMOOTH_V_PRED as i32 as PREDICTION_MODE,
        SMOOTH_H_PRED as i32 as PREDICTION_MODE,
        PAETH_PRED as i32 as PREDICTION_MODE,
        DC_PRED as i32 as PREDICTION_MODE,
        INTRA_INVALID as i32 as PREDICTION_MODE,
        INTRA_INVALID as i32 as PREDICTION_MODE,
    ];
    return uv2y[mode as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}
static mode_to_angle_map: [u8; 13] = [0, 90, 180, 45, 135, 113, 157, 203, 67, 0, 0, 0, 0];
#[cfg(debug_assertions)]
#[inline]
unsafe extern "C-unwind" fn get_plane_block_size(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> BLOCK_SIZE {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1194 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_x >= 0 && subsampling_x < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_x >= 0 && subsampling_x < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1195 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_y >= 0 && subsampling_y < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_y >= 0 && subsampling_y < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1196 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return av1_ss_size_lookup[bsize as usize][subsampling_x as usize][subsampling_y as usize];
}
unsafe extern "C-unwind" fn aom_once(func: Option<unsafe extern "C-unwind" fn() -> ()>) {
    static LOCK: std::sync::Once = std::sync::Once::new();
    LOCK.call_once(|| {
        if let Some(routine) = func {
            unsafe { routine() }
        }
    });
}
#[cfg(debug_assertions)]
#[inline]
unsafe extern "C-unwind" fn is_cfl_allowed(xd: *const MACROBLOCKD) -> CFL_ALLOWED_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.h\0" as *const u8 as *const core::ffi::c_char,
            22 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"is_cfl_allowed\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
        let ssx: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_x;
        let ssy: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_y;
        let plane_bsize: i32 = get_plane_block_size(bsize, ssx, ssy) as i32;
        return (plane_bsize == BLOCK_4X4 as i32) as i32 as CFL_ALLOWED_TYPE;
    }
    return (block_size_wide[bsize as usize] as i32 <= 32
        && block_size_high[bsize as usize] as i32 <= 32) as i32 as CFL_ALLOWED_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn get_cfl_pred_type(plane: i32) -> CFL_PRED_TYPE {
    if cfg!(debug_assertions) as i32 != 0 && !(plane > 0) {
        crate::platform::ferrisma_assert_fail(
            b"plane > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.h\0" as *const u8 as *const core::ffi::c_char,
            65 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_cfl_pred_type\0"))
                .as_ptr(),
        );
    } else {
    };
    return (plane - 1) as CFL_PRED_TYPE;
}
#[inline]
extern "C-unwind" fn av1_is_directional_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= V_PRED as i32 && mode as i32 <= D67_PRED as i32) as i32;
}
static dr_intra_derivative: [i16; 90] = [
    0, 0, 0, 1023, 0, 0, 547, 0, 0, 372, 0, 0, 0, 0, 273, 0, 0, 215, 0, 0, 178, 0, 0, 151, 0, 0,
    132, 0, 0, 116, 0, 0, 102, 0, 0, 0, 90, 0, 0, 80, 0, 0, 71, 0, 0, 64, 0, 0, 57, 0, 0, 51, 0, 0,
    45, 0, 0, 0, 40, 0, 0, 35, 0, 0, 31, 0, 0, 27, 0, 0, 23, 0, 0, 19, 0, 0, 15, 0, 0, 0, 0, 11, 0,
    0, 7, 0, 0, 3, 0, 0,
];
#[inline]
extern "C-unwind" fn av1_get_dx(angle: i32) -> i32 {
    if angle > 0 && angle < 90 {
        return dr_intra_derivative[angle as usize] as i32;
    } else if angle > 90 && angle < 180 {
        return dr_intra_derivative[(180 - angle) as usize] as i32;
    } else {
        return 1;
    };
}
#[inline]
extern "C-unwind" fn av1_get_dy(angle: i32) -> i32 {
    if angle > 90 && angle < 180 {
        return dr_intra_derivative[(angle - 90) as usize] as i32;
    } else if angle > 180 && angle < 270 {
        return dr_intra_derivative[(270 - angle) as usize] as i32;
    } else {
        return 1;
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_use_intra_edge_upsample(
    bs0: i32,
    bs1: i32,
    delta: i32,
    type_0: i32,
) -> i32 {
    let d: i32 = abs(delta) as i32;
    let blk_wh: i32 = bs0 + bs1;
    if d == 0 || d >= 40 {
        return 0;
    }
    return if type_0 != 0 {
        (blk_wh <= 8) as i32
    } else {
        (blk_wh <= 16) as i32
    };
}
pub const INTRA_EDGE_TAPS: i32 = 5;
pub const NUM_INTRA_NEIGHBOUR_PIXELS: i32 = MAX_TX_SIZE * 2 + 32;
static extend_modes: [u8; 13] = [
    (NEED_ABOVE as i32 | NEED_LEFT as i32) as u8,
    NEED_ABOVE as i32 as u8,
    NEED_LEFT as i32 as u8,
    (NEED_ABOVE as i32 | NEED_ABOVERIGHT as i32) as u8,
    (NEED_LEFT as i32 | NEED_ABOVE as i32 | NEED_ABOVELEFT as i32) as u8,
    (NEED_LEFT as i32 | NEED_ABOVE as i32 | NEED_ABOVELEFT as i32) as u8,
    (NEED_LEFT as i32 | NEED_ABOVE as i32 | NEED_ABOVELEFT as i32) as u8,
    (NEED_LEFT as i32 | NEED_BOTTOMLEFT as i32) as u8,
    (NEED_ABOVE as i32 | NEED_ABOVERIGHT as i32) as u8,
    (NEED_LEFT as i32 | NEED_ABOVE as i32) as u8,
    (NEED_LEFT as i32 | NEED_ABOVE as i32) as u8,
    (NEED_LEFT as i32 | NEED_ABOVE as i32) as u8,
    (NEED_LEFT as i32 | NEED_ABOVE as i32 | NEED_ABOVELEFT as i32) as u8,
];
static has_tr_4x4: [u8; 128] = [
    255, 255, 255, 255, 85, 85, 85, 85, 119, 119, 119, 119, 85, 85, 85, 85, 127, 127, 127, 127, 85,
    85, 85, 85, 119, 119, 119, 119, 85, 85, 85, 85, 255, 127, 255, 127, 85, 85, 85, 85, 119, 119,
    119, 119, 85, 85, 85, 85, 127, 127, 127, 127, 85, 85, 85, 85, 119, 119, 119, 119, 85, 85, 85,
    85, 255, 255, 255, 127, 85, 85, 85, 85, 119, 119, 119, 119, 85, 85, 85, 85, 127, 127, 127, 127,
    85, 85, 85, 85, 119, 119, 119, 119, 85, 85, 85, 85, 255, 127, 255, 127, 85, 85, 85, 85, 119,
    119, 119, 119, 85, 85, 85, 85, 127, 127, 127, 127, 85, 85, 85, 85, 119, 119, 119, 119, 85, 85,
    85, 85,
];
static has_tr_4x8: [u8; 64] = [
    255, 255, 255, 255, 119, 119, 119, 119, 127, 127, 127, 127, 119, 119, 119, 119, 255, 127, 255,
    127, 119, 119, 119, 119, 127, 127, 127, 127, 119, 119, 119, 119, 255, 255, 255, 127, 119, 119,
    119, 119, 127, 127, 127, 127, 119, 119, 119, 119, 255, 127, 255, 127, 119, 119, 119, 119, 127,
    127, 127, 127, 119, 119, 119, 119,
];
static has_tr_8x4: [u8; 64] = [
    255, 255, 0, 0, 85, 85, 0, 0, 119, 119, 0, 0, 85, 85, 0, 0, 127, 127, 0, 0, 85, 85, 0, 0, 119,
    119, 0, 0, 85, 85, 0, 0, 255, 127, 0, 0, 85, 85, 0, 0, 119, 119, 0, 0, 85, 85, 0, 0, 127, 127,
    0, 0, 85, 85, 0, 0, 119, 119, 0, 0, 85, 85, 0, 0,
];
static has_tr_8x8: [u8; 32] = [
    255, 255, 85, 85, 119, 119, 85, 85, 127, 127, 85, 85, 119, 119, 85, 85, 255, 127, 85, 85, 119,
    119, 85, 85, 127, 127, 85, 85, 119, 119, 85, 85,
];
static has_tr_8x16: [u8; 16] = [
    255, 255, 119, 119, 127, 127, 119, 119, 255, 127, 119, 119, 127, 127, 119, 119,
];
static has_tr_16x8: [u8; 16] = [255, 0, 85, 0, 119, 0, 85, 0, 127, 0, 85, 0, 119, 0, 85, 0];
static has_tr_16x16: [u8; 8] = [255, 85, 119, 85, 127, 85, 119, 85];
static has_tr_16x32: [u8; 4] = [255, 119, 127, 119];
static has_tr_32x16: [u8; 4] = [15, 5, 7, 5];
static has_tr_32x32: [u8; 2] = [95, 87];
static has_tr_32x64: [u8; 1] = [127];
static has_tr_64x32: [u8; 1] = [19];
static has_tr_64x64: [u8; 1] = [7];
static has_tr_64x128: [u8; 1] = [3];
static has_tr_128x64: [u8; 1] = [1];
static has_tr_128x128: [u8; 1] = [1];
static has_tr_4x16: [u8; 32] = [
    255, 255, 255, 255, 127, 127, 127, 127, 255, 127, 255, 127, 127, 127, 127, 127, 255, 255, 255,
    127, 127, 127, 127, 127, 255, 127, 255, 127, 127, 127, 127, 127,
];
static has_tr_16x4: [u8; 32] = [
    255, 0, 0, 0, 85, 0, 0, 0, 119, 0, 0, 0, 85, 0, 0, 0, 127, 0, 0, 0, 85, 0, 0, 0, 119, 0, 0, 0,
    85, 0, 0, 0,
];
static has_tr_8x32: [u8; 8] = [255, 255, 127, 127, 255, 127, 127, 127];
static has_tr_32x8: [u8; 8] = [15, 0, 5, 0, 7, 0, 5, 0];
static has_tr_16x64: [u8; 2] = [255, 127];
static has_tr_64x16: [u8; 2] = [3, 1];
static mut has_tr_tables: [*const u8; 22] = [
    core::ptr::addr_of!(has_tr_4x4).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_4x8).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_8x4).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_8x8).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_8x16).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_16x8).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_16x16).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_16x32).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_32x16).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_32x32).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_32x64).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_64x32).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_64x64).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_64x128).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_128x64).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_128x128).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_4x16).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_16x4).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_8x32).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_32x8).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_16x64).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_64x16).cast::<u8>() as *const u8,
];
static has_tr_vert_8x8: [u8; 32] = [
    255, 255, 0, 0, 119, 119, 0, 0, 127, 127, 0, 0, 119, 119, 0, 0, 255, 127, 0, 0, 119, 119, 0, 0,
    127, 127, 0, 0, 119, 119, 0, 0,
];
static has_tr_vert_16x16: [u8; 8] = [255, 0, 119, 0, 127, 0, 119, 0];
static has_tr_vert_32x32: [u8; 2] = [15, 7];
static has_tr_vert_64x64: [u8; 1] = [3];
static mut has_tr_vert_tables: [*const u8; 16] = [
    0 as *const u8,
    core::ptr::addr_of!(has_tr_4x8).cast::<u8>() as *const u8,
    0 as *const u8,
    core::ptr::addr_of!(has_tr_vert_8x8).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_8x16).cast::<u8>() as *const u8,
    0 as *const u8,
    core::ptr::addr_of!(has_tr_vert_16x16).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_16x32).cast::<u8>() as *const u8,
    0 as *const u8,
    core::ptr::addr_of!(has_tr_vert_32x32).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_32x64).cast::<u8>() as *const u8,
    0 as *const u8,
    core::ptr::addr_of!(has_tr_vert_64x64).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_tr_64x128).cast::<u8>() as *const u8,
    0 as *const u8,
    core::ptr::addr_of!(has_tr_128x128).cast::<u8>() as *const u8,
];
unsafe extern "C-unwind" fn get_has_tr_table(
    partition: PARTITION_TYPE,
    bsize: BLOCK_SIZE,
) -> *const u8 {
    let mut ret: *const u8 = 0 as *const u8;
    if partition as i32 == PARTITION_VERT_A as i32 || partition as i32 == PARTITION_VERT_B as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES as i32) {
            crate::platform::ferrisma_assert_fail(
                b"bsize < BLOCK_SIZES\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
                187 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"get_has_tr_table\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        ret = has_tr_vert_tables[bsize as usize];
    } else {
        ret = has_tr_tables[bsize as usize];
    }
    if cfg!(debug_assertions) as i32 != 0 && ret.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"ret\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            192 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"get_has_tr_table\0"))
                .as_ptr(),
        );
    } else {
    };
    return ret;
}
unsafe extern "C-unwind" fn has_top_right(
    sb_size: BLOCK_SIZE,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    top_available: i32,
    right_available: i32,
    partition: PARTITION_TYPE,
    txsz: TX_SIZE,
    row_off: i32,
    col_off: i32,
    ss_x: i32,
    ss_y: i32,
) -> i32 {
    if top_available == 0 || right_available == 0 {
        return 0;
    }
    let bw_unit: i32 = mi_size_wide[bsize as usize] as i32;
    let plane_bw_unit: i32 = if bw_unit >> ss_x > 1 {
        bw_unit >> ss_x
    } else {
        1
    };
    let top_right_count_unit: i32 = tx_size_wide_unit[txsz as usize];
    if row_off > 0 {
        if block_size_wide[bsize as usize] as i32
            > block_size_wide[BLOCK_64X64 as i32 as usize] as i32
        {
            if row_off == mi_size_high[BLOCK_64X64 as i32 as usize] as i32 >> ss_y
                && col_off + top_right_count_unit
                    == mi_size_wide[BLOCK_64X64 as i32 as usize] as i32 >> ss_x
            {
                return 1;
            }
            let plane_bw_unit_64: i32 = mi_size_wide[BLOCK_64X64 as i32 as usize] as i32 >> ss_x;
            let col_off_64: i32 = col_off % plane_bw_unit_64;
            return (col_off_64 + top_right_count_unit < plane_bw_unit_64) as i32;
        }
        return (col_off + top_right_count_unit < plane_bw_unit) as i32;
    } else {
        if col_off + top_right_count_unit < plane_bw_unit {
            return 1;
        }
        let bw_in_mi_log2: i32 = mi_size_wide_log2[bsize as usize] as i32;
        let bh_in_mi_log2: i32 = mi_size_high_log2[bsize as usize] as i32;
        let sb_mi_size: i32 = mi_size_high[sb_size as usize] as i32;
        let blk_row_in_sb: i32 = (mi_row & sb_mi_size - 1) >> bh_in_mi_log2;
        let blk_col_in_sb: i32 = (mi_col & sb_mi_size - 1) >> bw_in_mi_log2;
        if blk_row_in_sb == 0 {
            return 1;
        }
        if (blk_col_in_sb + 1) << bw_in_mi_log2 >= sb_mi_size {
            return 0;
        }
        let this_blk_index: i32 =
            ((blk_row_in_sb + 0) << MAX_MIB_SIZE_LOG2 - bw_in_mi_log2) + blk_col_in_sb + 0;
        let idx1: i32 = this_blk_index / 8;
        let idx2: i32 = this_blk_index % 8;
        let has_tr_table: *const u8 = get_has_tr_table(partition, bsize);
        return *has_tr_table.offset(idx1 as isize) as i32 >> idx2 & 1;
    };
}
static has_bl_4x4: [u8; 128] = [
    84, 85, 85, 85, 16, 17, 17, 17, 84, 85, 85, 85, 0, 1, 1, 1, 84, 85, 85, 85, 16, 17, 17, 17, 84,
    85, 85, 85, 0, 0, 1, 0, 84, 85, 85, 85, 16, 17, 17, 17, 84, 85, 85, 85, 0, 1, 1, 1, 84, 85, 85,
    85, 16, 17, 17, 17, 84, 85, 85, 85, 0, 0, 0, 0, 84, 85, 85, 85, 16, 17, 17, 17, 84, 85, 85, 85,
    0, 1, 1, 1, 84, 85, 85, 85, 16, 17, 17, 17, 84, 85, 85, 85, 0, 0, 1, 0, 84, 85, 85, 85, 16, 17,
    17, 17, 84, 85, 85, 85, 0, 1, 1, 1, 84, 85, 85, 85, 16, 17, 17, 17, 84, 85, 85, 85, 0, 0, 0, 0,
];
static has_bl_4x8: [u8; 64] = [
    16, 17, 17, 17, 0, 1, 1, 1, 16, 17, 17, 17, 0, 0, 1, 0, 16, 17, 17, 17, 0, 1, 1, 1, 16, 17, 17,
    17, 0, 0, 0, 0, 16, 17, 17, 17, 0, 1, 1, 1, 16, 17, 17, 17, 0, 0, 1, 0, 16, 17, 17, 17, 0, 1,
    1, 1, 16, 17, 17, 17, 0, 0, 0, 0,
];
static has_bl_8x4: [u8; 64] = [
    254, 255, 84, 85, 254, 255, 16, 17, 254, 255, 84, 85, 254, 255, 0, 1, 254, 255, 84, 85, 254,
    255, 16, 17, 254, 255, 84, 85, 254, 255, 0, 0, 254, 255, 84, 85, 254, 255, 16, 17, 254, 255,
    84, 85, 254, 255, 0, 1, 254, 255, 84, 85, 254, 255, 16, 17, 254, 255, 84, 85, 254, 255, 0, 0,
];
static has_bl_8x8: [u8; 32] = [
    84, 85, 16, 17, 84, 85, 0, 1, 84, 85, 16, 17, 84, 85, 0, 0, 84, 85, 16, 17, 84, 85, 0, 1, 84,
    85, 16, 17, 84, 85, 0, 0,
];
static has_bl_8x16: [u8; 16] = [16, 17, 0, 1, 16, 17, 0, 0, 16, 17, 0, 1, 16, 17, 0, 0];
static has_bl_16x8: [u8; 16] = [
    254, 84, 254, 16, 254, 84, 254, 0, 254, 84, 254, 16, 254, 84, 254, 0,
];
static has_bl_16x16: [u8; 8] = [84, 16, 84, 0, 84, 16, 84, 0];
static has_bl_16x32: [u8; 4] = [16, 0, 16, 0];
static has_bl_32x16: [u8; 4] = [78, 14, 78, 14];
static has_bl_32x32: [u8; 2] = [4, 4];
static has_bl_32x64: [u8; 1] = [0];
static has_bl_64x32: [u8; 1] = [34];
static has_bl_64x64: [u8; 1] = [0];
static has_bl_64x128: [u8; 1] = [0];
static has_bl_128x64: [u8; 1] = [0];
static has_bl_128x128: [u8; 1] = [0];
static has_bl_4x16: [u8; 32] = [
    0, 1, 1, 1, 0, 0, 1, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 1, 0, 0, 1, 1, 1, 0, 0, 0, 0,
];
static has_bl_16x4: [u8; 32] = [
    254, 254, 254, 84, 254, 254, 254, 16, 254, 254, 254, 84, 254, 254, 254, 0, 254, 254, 254, 84,
    254, 254, 254, 16, 254, 254, 254, 84, 254, 254, 254, 0,
];
static has_bl_8x32: [u8; 8] = [0, 1, 0, 0, 0, 1, 0, 0];
static has_bl_32x8: [u8; 8] = [238, 78, 238, 14, 238, 78, 238, 14];
static has_bl_16x64: [u8; 2] = [0, 0];
static has_bl_64x16: [u8; 2] = [42, 42];
static mut has_bl_tables: [*const u8; 22] = [
    core::ptr::addr_of!(has_bl_4x4).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_4x8).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_8x4).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_8x8).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_8x16).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_16x8).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_16x16).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_16x32).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_32x16).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_32x32).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_32x64).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_64x32).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_64x64).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_64x128).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_128x64).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_128x128).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_4x16).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_16x4).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_8x32).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_32x8).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_16x64).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_64x16).cast::<u8>() as *const u8,
];
static has_bl_vert_8x8: [u8; 32] = [
    254, 255, 16, 17, 254, 255, 0, 1, 254, 255, 16, 17, 254, 255, 0, 0, 254, 255, 16, 17, 254, 255,
    0, 1, 254, 255, 16, 17, 254, 255, 0, 0,
];
static has_bl_vert_16x16: [u8; 8] = [254, 16, 254, 0, 254, 16, 254, 0];
static has_bl_vert_32x32: [u8; 2] = [14, 14];
static has_bl_vert_64x64: [u8; 1] = [2];
static mut has_bl_vert_tables: [*const u8; 16] = [
    0 as *const u8,
    core::ptr::addr_of!(has_bl_4x8).cast::<u8>() as *const u8,
    0 as *const u8,
    core::ptr::addr_of!(has_bl_vert_8x8).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_8x16).cast::<u8>() as *const u8,
    0 as *const u8,
    core::ptr::addr_of!(has_bl_vert_16x16).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_16x32).cast::<u8>() as *const u8,
    0 as *const u8,
    core::ptr::addr_of!(has_bl_vert_32x32).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_32x64).cast::<u8>() as *const u8,
    0 as *const u8,
    core::ptr::addr_of!(has_bl_vert_64x64).cast::<u8>() as *const u8,
    core::ptr::addr_of!(has_bl_64x128).cast::<u8>() as *const u8,
    0 as *const u8,
    core::ptr::addr_of!(has_bl_128x128).cast::<u8>() as *const u8,
];
unsafe extern "C-unwind" fn get_has_bl_table(
    partition: PARTITION_TYPE,
    bsize: BLOCK_SIZE,
) -> *const u8 {
    let mut ret: *const u8 = 0 as *const u8;
    if partition as i32 == PARTITION_VERT_A as i32 || partition as i32 == PARTITION_VERT_B as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES as i32) {
            crate::platform::ferrisma_assert_fail(
                b"bsize < BLOCK_SIZES\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
                372 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"get_has_bl_table\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        ret = has_bl_vert_tables[bsize as usize];
    } else {
        ret = has_bl_tables[bsize as usize];
    }
    if cfg!(debug_assertions) as i32 != 0 && ret.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"ret\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            377 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"get_has_bl_table\0"))
                .as_ptr(),
        );
    } else {
    };
    return ret;
}
unsafe extern "C-unwind" fn has_bottom_left(
    sb_size: BLOCK_SIZE,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    bottom_available: i32,
    left_available: i32,
    partition: PARTITION_TYPE,
    txsz: TX_SIZE,
    row_off: i32,
    col_off: i32,
    ss_x: i32,
    ss_y: i32,
) -> i32 {
    if bottom_available == 0 || left_available == 0 {
        return 0;
    }
    if block_size_wide[bsize as usize] as i32 > block_size_wide[BLOCK_64X64 as i32 as usize] as i32
        && col_off > 0
    {
        let plane_bw_unit_64: i32 = mi_size_wide[BLOCK_64X64 as i32 as usize] as i32 >> ss_x;
        let col_off_64: i32 = col_off % plane_bw_unit_64;
        if col_off_64 == 0 {
            let plane_bh_unit_64: i32 = mi_size_high[BLOCK_64X64 as i32 as usize] as i32 >> ss_y;
            let row_off_64: i32 = row_off % plane_bh_unit_64;
            let plane_bh_unit: i32 =
                if mi_size_high[bsize as usize] as i32 >> ss_y < plane_bh_unit_64 {
                    mi_size_high[bsize as usize] as i32 >> ss_y
                } else {
                    plane_bh_unit_64
                };
            return (row_off_64 + tx_size_high_unit[txsz as usize] < plane_bh_unit) as i32;
        }
    }
    if col_off > 0 {
        return 0;
    } else {
        let bh_unit: i32 = mi_size_high[bsize as usize] as i32;
        let plane_bh_unit_0: i32 = if bh_unit >> ss_y > 1 {
            bh_unit >> ss_y
        } else {
            1
        };
        let bottom_left_count_unit: i32 = tx_size_high_unit[txsz as usize];
        if row_off + bottom_left_count_unit < plane_bh_unit_0 {
            return 1;
        }
        let bw_in_mi_log2: i32 = mi_size_wide_log2[bsize as usize] as i32;
        let bh_in_mi_log2: i32 = mi_size_high_log2[bsize as usize] as i32;
        let sb_mi_size: i32 = mi_size_high[sb_size as usize] as i32;
        let blk_row_in_sb: i32 = (mi_row & sb_mi_size - 1) >> bh_in_mi_log2;
        let blk_col_in_sb: i32 = (mi_col & sb_mi_size - 1) >> bw_in_mi_log2;
        if blk_col_in_sb == 0 {
            let blk_start_row_off: i32 =
                blk_row_in_sb << bh_in_mi_log2 + MI_SIZE_LOG2 - MI_SIZE_LOG2 >> ss_y;
            let row_off_in_sb: i32 = blk_start_row_off + row_off;
            let sb_height_unit: i32 = sb_mi_size >> ss_y;
            return (row_off_in_sb + bottom_left_count_unit < sb_height_unit) as i32;
        }
        if (blk_row_in_sb + 1) << bh_in_mi_log2 >= sb_mi_size {
            return 0;
        }
        let this_blk_index: i32 =
            ((blk_row_in_sb + 0) << MAX_MIB_SIZE_LOG2 - bw_in_mi_log2) + blk_col_in_sb + 0;
        let idx1: i32 = this_blk_index / 8;
        let idx2: i32 = this_blk_index % 8;
        let has_bl_table: *const u8 = get_has_bl_table(partition, bsize);
        return *has_bl_table.offset(idx1 as isize) as i32 >> idx2 & 1;
    };
}
static mut pred: [[intra_pred_fn; 19]; 13] = [[None; 19]; 13];
static mut dc_pred: [[[intra_pred_fn; 19]; 2]; 2] = [[[None; 19]; 2]; 2];
static mut pred_high: [[intra_high_pred_fn; 19]; 13] = [[None; 19]; 13];
static mut dc_pred_high: [[[intra_high_pred_fn; 19]; 2]; 2] = [[[None; 19]; 2]; 2];
#[cfg(target_arch = "aarch64")]
unsafe extern "C-unwind" fn init_intra_predictors_internal() {
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[u8; 13]>() as usize)
            .wrapping_div(::core::mem::size_of::<u8>() as usize) as i32
            == INTRA_MODES as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(mode_to_angle_map) == INTRA_MODES\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            465 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"init_intra_predictors_internal\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    pred[V_PRED as i32 as usize][TX_4X4 as i32 as usize] = aom_v_predictor_4x4 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_8X8 as i32 as usize] = aom_v_predictor_8x8 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_16X16 as i32 as usize] = aom_v_predictor_16x16 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_32X32 as i32 as usize] = aom_v_predictor_32x32 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_64X64 as i32 as usize] = aom_v_predictor_64x64 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_4X8 as i32 as usize] = aom_v_predictor_4x8 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_8X4 as i32 as usize] = aom_v_predictor_8x4 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_8X16 as i32 as usize] = aom_v_predictor_8x16 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_16X8 as i32 as usize] = aom_v_predictor_16x8 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_16X32 as i32 as usize] = aom_v_predictor_16x32 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_32X16 as i32 as usize] = aom_v_predictor_32x16 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_32X64 as i32 as usize] = aom_v_predictor_32x64 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_64X32 as i32 as usize] = aom_v_predictor_64x32 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_4X16 as i32 as usize] = aom_v_predictor_4x16 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_16X4 as i32 as usize] = aom_v_predictor_16x4 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_8X32 as i32 as usize] = aom_v_predictor_8x32 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_32X8 as i32 as usize] = aom_v_predictor_32x8 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_16X64 as i32 as usize] = aom_v_predictor_16x64 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_64X16 as i32 as usize] = aom_v_predictor_64x16 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_4X4 as i32 as usize] = aom_h_predictor_4x4 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_8X8 as i32 as usize] = aom_h_predictor_8x8 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_16X16 as i32 as usize] = aom_h_predictor_16x16 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_32X32 as i32 as usize] = aom_h_predictor_32x32 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_64X64 as i32 as usize] = aom_h_predictor_64x64 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_4X8 as i32 as usize] = aom_h_predictor_4x8 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_8X4 as i32 as usize] = aom_h_predictor_8x4 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_8X16 as i32 as usize] = aom_h_predictor_8x16 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_16X8 as i32 as usize] = aom_h_predictor_16x8 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_16X32 as i32 as usize] = aom_h_predictor_16x32 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_32X16 as i32 as usize] = aom_h_predictor_32x16 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_32X64 as i32 as usize] = aom_h_predictor_32x64 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_64X32 as i32 as usize] = aom_h_predictor_64x32 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_4X16 as i32 as usize] = aom_h_predictor_4x16 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_16X4 as i32 as usize] = aom_h_predictor_16x4 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_8X32 as i32 as usize] = aom_h_predictor_8x32 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_32X8 as i32 as usize] = aom_h_predictor_32x8 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_16X64 as i32 as usize] = aom_h_predictor_16x64 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_64X16 as i32 as usize] = aom_h_predictor_64x16 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_paeth_predictor_4x4 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_paeth_predictor_8x8 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_paeth_predictor_16x16 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_paeth_predictor_32x32 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_paeth_predictor_64x64 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_paeth_predictor_4x8 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_paeth_predictor_8x4 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_paeth_predictor_8x16 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_paeth_predictor_16x8 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_paeth_predictor_16x32 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_paeth_predictor_32x16 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_paeth_predictor_32x64 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_paeth_predictor_64x32 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_paeth_predictor_4x16 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_paeth_predictor_16x4 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_paeth_predictor_8x32 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_paeth_predictor_32x8 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_paeth_predictor_16x64 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_paeth_predictor_64x16 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_smooth_predictor_4x4 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_smooth_predictor_8x8 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_smooth_predictor_16x16 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_smooth_predictor_32x32 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_smooth_predictor_64x64 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_smooth_predictor_4x8 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_smooth_predictor_8x4 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_smooth_predictor_8x16 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_smooth_predictor_16x8 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_smooth_predictor_16x32 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_smooth_predictor_32x16 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_smooth_predictor_32x64 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_smooth_predictor_64x32 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_smooth_predictor_4x16 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_smooth_predictor_16x4 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_smooth_predictor_8x32 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_smooth_predictor_32x8 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_smooth_predictor_16x64 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_smooth_predictor_64x16 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_smooth_v_predictor_4x4 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_smooth_v_predictor_8x8 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_smooth_v_predictor_16x16 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_smooth_v_predictor_32x32 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_smooth_v_predictor_64x64 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_smooth_v_predictor_4x8 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_smooth_v_predictor_8x4 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_smooth_v_predictor_8x16 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_smooth_v_predictor_16x8 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_smooth_v_predictor_16x32 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_smooth_v_predictor_32x16 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_smooth_v_predictor_32x64 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_smooth_v_predictor_64x32 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_smooth_v_predictor_4x16 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_smooth_v_predictor_16x4 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_smooth_v_predictor_8x32 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_smooth_v_predictor_32x8 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_smooth_v_predictor_16x64 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_smooth_v_predictor_64x16 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_smooth_h_predictor_4x4 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_smooth_h_predictor_8x8 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_smooth_h_predictor_16x16 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_smooth_h_predictor_32x32 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_smooth_h_predictor_64x64 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_smooth_h_predictor_4x8 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_smooth_h_predictor_8x4 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_smooth_h_predictor_8x16 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_smooth_h_predictor_16x8 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_smooth_h_predictor_16x32 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_smooth_h_predictor_32x16 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_smooth_h_predictor_32x64 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_smooth_h_predictor_64x32 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_smooth_h_predictor_4x16 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_smooth_h_predictor_16x4 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_smooth_h_predictor_8x32 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_smooth_h_predictor_32x8 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_smooth_h_predictor_16x64 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_smooth_h_predictor_64x16 as intra_pred_fn;
    dc_pred[0][0][TX_4X4 as i32 as usize] = aom_dc_128_predictor_4x4 as intra_pred_fn;
    dc_pred[0][0][TX_8X8 as i32 as usize] = aom_dc_128_predictor_8x8 as intra_pred_fn;
    dc_pred[0][0][TX_16X16 as i32 as usize] = aom_dc_128_predictor_16x16 as intra_pred_fn;
    dc_pred[0][0][TX_32X32 as i32 as usize] = aom_dc_128_predictor_32x32 as intra_pred_fn;
    dc_pred[0][0][TX_64X64 as i32 as usize] = aom_dc_128_predictor_64x64 as intra_pred_fn;
    dc_pred[0][0][TX_4X8 as i32 as usize] = aom_dc_128_predictor_4x8 as intra_pred_fn;
    dc_pred[0][0][TX_8X4 as i32 as usize] = aom_dc_128_predictor_8x4 as intra_pred_fn;
    dc_pred[0][0][TX_8X16 as i32 as usize] = aom_dc_128_predictor_8x16 as intra_pred_fn;
    dc_pred[0][0][TX_16X8 as i32 as usize] = aom_dc_128_predictor_16x8 as intra_pred_fn;
    dc_pred[0][0][TX_16X32 as i32 as usize] = aom_dc_128_predictor_16x32 as intra_pred_fn;
    dc_pred[0][0][TX_32X16 as i32 as usize] = aom_dc_128_predictor_32x16 as intra_pred_fn;
    dc_pred[0][0][TX_32X64 as i32 as usize] = aom_dc_128_predictor_32x64 as intra_pred_fn;
    dc_pred[0][0][TX_64X32 as i32 as usize] = aom_dc_128_predictor_64x32 as intra_pred_fn;
    dc_pred[0][0][TX_4X16 as i32 as usize] = aom_dc_128_predictor_4x16 as intra_pred_fn;
    dc_pred[0][0][TX_16X4 as i32 as usize] = aom_dc_128_predictor_16x4 as intra_pred_fn;
    dc_pred[0][0][TX_8X32 as i32 as usize] = aom_dc_128_predictor_8x32 as intra_pred_fn;
    dc_pred[0][0][TX_32X8 as i32 as usize] = aom_dc_128_predictor_32x8 as intra_pred_fn;
    dc_pred[0][0][TX_16X64 as i32 as usize] = aom_dc_128_predictor_16x64 as intra_pred_fn;
    dc_pred[0][0][TX_64X16 as i32 as usize] = aom_dc_128_predictor_64x16 as intra_pred_fn;
    dc_pred[0][1][TX_4X4 as i32 as usize] = aom_dc_top_predictor_4x4 as intra_pred_fn;
    dc_pred[0][1][TX_8X8 as i32 as usize] = aom_dc_top_predictor_8x8 as intra_pred_fn;
    dc_pred[0][1][TX_16X16 as i32 as usize] = aom_dc_top_predictor_16x16 as intra_pred_fn;
    dc_pred[0][1][TX_32X32 as i32 as usize] = aom_dc_top_predictor_32x32 as intra_pred_fn;
    dc_pred[0][1][TX_64X64 as i32 as usize] = aom_dc_top_predictor_64x64 as intra_pred_fn;
    dc_pred[0][1][TX_4X8 as i32 as usize] = aom_dc_top_predictor_4x8 as intra_pred_fn;
    dc_pred[0][1][TX_8X4 as i32 as usize] = aom_dc_top_predictor_8x4 as intra_pred_fn;
    dc_pred[0][1][TX_8X16 as i32 as usize] = aom_dc_top_predictor_8x16 as intra_pred_fn;
    dc_pred[0][1][TX_16X8 as i32 as usize] = aom_dc_top_predictor_16x8 as intra_pred_fn;
    dc_pred[0][1][TX_16X32 as i32 as usize] = aom_dc_top_predictor_16x32 as intra_pred_fn;
    dc_pred[0][1][TX_32X16 as i32 as usize] = aom_dc_top_predictor_32x16 as intra_pred_fn;
    dc_pred[0][1][TX_32X64 as i32 as usize] = aom_dc_top_predictor_32x64 as intra_pred_fn;
    dc_pred[0][1][TX_64X32 as i32 as usize] = aom_dc_top_predictor_64x32 as intra_pred_fn;
    dc_pred[0][1][TX_4X16 as i32 as usize] = aom_dc_top_predictor_4x16 as intra_pred_fn;
    dc_pred[0][1][TX_16X4 as i32 as usize] = aom_dc_top_predictor_16x4 as intra_pred_fn;
    dc_pred[0][1][TX_8X32 as i32 as usize] = aom_dc_top_predictor_8x32 as intra_pred_fn;
    dc_pred[0][1][TX_32X8 as i32 as usize] = aom_dc_top_predictor_32x8 as intra_pred_fn;
    dc_pred[0][1][TX_16X64 as i32 as usize] = aom_dc_top_predictor_16x64 as intra_pred_fn;
    dc_pred[0][1][TX_64X16 as i32 as usize] = aom_dc_top_predictor_64x16 as intra_pred_fn;
    dc_pred[1][0][TX_4X4 as i32 as usize] = aom_dc_left_predictor_4x4 as intra_pred_fn;
    dc_pred[1][0][TX_8X8 as i32 as usize] = aom_dc_left_predictor_8x8 as intra_pred_fn;
    dc_pred[1][0][TX_16X16 as i32 as usize] = aom_dc_left_predictor_16x16 as intra_pred_fn;
    dc_pred[1][0][TX_32X32 as i32 as usize] = aom_dc_left_predictor_32x32 as intra_pred_fn;
    dc_pred[1][0][TX_64X64 as i32 as usize] = aom_dc_left_predictor_64x64 as intra_pred_fn;
    dc_pred[1][0][TX_4X8 as i32 as usize] = aom_dc_left_predictor_4x8 as intra_pred_fn;
    dc_pred[1][0][TX_8X4 as i32 as usize] = aom_dc_left_predictor_8x4 as intra_pred_fn;
    dc_pred[1][0][TX_8X16 as i32 as usize] = aom_dc_left_predictor_8x16 as intra_pred_fn;
    dc_pred[1][0][TX_16X8 as i32 as usize] = aom_dc_left_predictor_16x8 as intra_pred_fn;
    dc_pred[1][0][TX_16X32 as i32 as usize] = aom_dc_left_predictor_16x32 as intra_pred_fn;
    dc_pred[1][0][TX_32X16 as i32 as usize] = aom_dc_left_predictor_32x16 as intra_pred_fn;
    dc_pred[1][0][TX_32X64 as i32 as usize] = aom_dc_left_predictor_32x64 as intra_pred_fn;
    dc_pred[1][0][TX_64X32 as i32 as usize] = aom_dc_left_predictor_64x32 as intra_pred_fn;
    dc_pred[1][0][TX_4X16 as i32 as usize] = aom_dc_left_predictor_4x16 as intra_pred_fn;
    dc_pred[1][0][TX_16X4 as i32 as usize] = aom_dc_left_predictor_16x4 as intra_pred_fn;
    dc_pred[1][0][TX_8X32 as i32 as usize] = aom_dc_left_predictor_8x32 as intra_pred_fn;
    dc_pred[1][0][TX_32X8 as i32 as usize] = aom_dc_left_predictor_32x8 as intra_pred_fn;
    dc_pred[1][0][TX_16X64 as i32 as usize] = aom_dc_left_predictor_16x64 as intra_pred_fn;
    dc_pred[1][0][TX_64X16 as i32 as usize] = aom_dc_left_predictor_64x16 as intra_pred_fn;
    dc_pred[1][1][TX_4X4 as i32 as usize] = aom_dc_predictor_4x4 as intra_pred_fn;
    dc_pred[1][1][TX_8X8 as i32 as usize] = aom_dc_predictor_8x8 as intra_pred_fn;
    dc_pred[1][1][TX_16X16 as i32 as usize] = aom_dc_predictor_16x16 as intra_pred_fn;
    dc_pred[1][1][TX_32X32 as i32 as usize] = aom_dc_predictor_32x32 as intra_pred_fn;
    dc_pred[1][1][TX_64X64 as i32 as usize] = aom_dc_predictor_64x64 as intra_pred_fn;
    dc_pred[1][1][TX_4X8 as i32 as usize] = aom_dc_predictor_4x8 as intra_pred_fn;
    dc_pred[1][1][TX_8X4 as i32 as usize] = aom_dc_predictor_8x4 as intra_pred_fn;
    dc_pred[1][1][TX_8X16 as i32 as usize] = aom_dc_predictor_8x16 as intra_pred_fn;
    dc_pred[1][1][TX_16X8 as i32 as usize] = aom_dc_predictor_16x8 as intra_pred_fn;
    dc_pred[1][1][TX_16X32 as i32 as usize] = aom_dc_predictor_16x32 as intra_pred_fn;
    dc_pred[1][1][TX_32X16 as i32 as usize] = aom_dc_predictor_32x16 as intra_pred_fn;
    dc_pred[1][1][TX_32X64 as i32 as usize] = aom_dc_predictor_32x64 as intra_pred_fn;
    dc_pred[1][1][TX_64X32 as i32 as usize] = aom_dc_predictor_64x32 as intra_pred_fn;
    dc_pred[1][1][TX_4X16 as i32 as usize] = aom_dc_predictor_4x16 as intra_pred_fn;
    dc_pred[1][1][TX_16X4 as i32 as usize] = aom_dc_predictor_16x4 as intra_pred_fn;
    dc_pred[1][1][TX_8X32 as i32 as usize] = aom_dc_predictor_8x32 as intra_pred_fn;
    dc_pred[1][1][TX_32X8 as i32 as usize] = aom_dc_predictor_32x8 as intra_pred_fn;
    dc_pred[1][1][TX_16X64 as i32 as usize] = aom_dc_predictor_16x64 as intra_pred_fn;
    dc_pred[1][1][TX_64X16 as i32 as usize] = aom_dc_predictor_64x16 as intra_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_highbd_v_predictor_4x4 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_highbd_v_predictor_8x8 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_highbd_v_predictor_16x16 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_highbd_v_predictor_32x32 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_highbd_v_predictor_64x64 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_highbd_v_predictor_4x8 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_highbd_v_predictor_8x4 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_highbd_v_predictor_8x16 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_highbd_v_predictor_16x8 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_highbd_v_predictor_16x32 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_highbd_v_predictor_32x16 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_highbd_v_predictor_32x64 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_highbd_v_predictor_64x32 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_highbd_v_predictor_4x16 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_highbd_v_predictor_16x4 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_highbd_v_predictor_8x32 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_highbd_v_predictor_32x8 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_highbd_v_predictor_16x64 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_highbd_v_predictor_64x16 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_highbd_h_predictor_4x4 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_highbd_h_predictor_8x8 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_highbd_h_predictor_16x16 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_highbd_h_predictor_32x32 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_highbd_h_predictor_64x64 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_highbd_h_predictor_4x8 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_highbd_h_predictor_8x4 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_highbd_h_predictor_8x16 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_highbd_h_predictor_16x8 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_highbd_h_predictor_16x32 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_highbd_h_predictor_32x16 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_highbd_h_predictor_32x64 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_highbd_h_predictor_64x32 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_highbd_h_predictor_4x16 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_highbd_h_predictor_16x4 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_highbd_h_predictor_8x32 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_highbd_h_predictor_32x8 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_highbd_h_predictor_16x64 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_highbd_h_predictor_64x16 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_highbd_paeth_predictor_4x4 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_highbd_paeth_predictor_8x8 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_highbd_paeth_predictor_16x16 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_highbd_paeth_predictor_32x32 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_highbd_paeth_predictor_64x64 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_highbd_paeth_predictor_4x8 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_highbd_paeth_predictor_8x4 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_highbd_paeth_predictor_8x16 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_highbd_paeth_predictor_16x8 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_highbd_paeth_predictor_16x32 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_highbd_paeth_predictor_32x16 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_highbd_paeth_predictor_32x64 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_highbd_paeth_predictor_64x32 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_highbd_paeth_predictor_4x16 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_highbd_paeth_predictor_16x4 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_highbd_paeth_predictor_8x32 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_highbd_paeth_predictor_32x8 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_highbd_paeth_predictor_16x64 as intra_high_pred_fn;
    pred_high[PAETH_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_highbd_paeth_predictor_64x16 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_highbd_smooth_predictor_4x4 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_highbd_smooth_predictor_8x8 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_highbd_smooth_predictor_16x16 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_highbd_smooth_predictor_32x32 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_highbd_smooth_predictor_64x64 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_highbd_smooth_predictor_4x8 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_highbd_smooth_predictor_8x4 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_highbd_smooth_predictor_8x16 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_highbd_smooth_predictor_16x8 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_highbd_smooth_predictor_16x32 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_highbd_smooth_predictor_32x16 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_highbd_smooth_predictor_32x64 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_highbd_smooth_predictor_64x32 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_highbd_smooth_predictor_4x16 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_highbd_smooth_predictor_16x4 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_highbd_smooth_predictor_8x32 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_highbd_smooth_predictor_32x8 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_highbd_smooth_predictor_16x64 as intra_high_pred_fn;
    pred_high[SMOOTH_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_highbd_smooth_predictor_64x16 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_highbd_smooth_v_predictor_4x4 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_highbd_smooth_v_predictor_8x8 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_highbd_smooth_v_predictor_16x16 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_highbd_smooth_v_predictor_32x32 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_highbd_smooth_v_predictor_64x64 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_highbd_smooth_v_predictor_4x8 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_highbd_smooth_v_predictor_8x4 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_highbd_smooth_v_predictor_8x16 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_highbd_smooth_v_predictor_16x8 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_highbd_smooth_v_predictor_16x32 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_highbd_smooth_v_predictor_32x16 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_highbd_smooth_v_predictor_32x64 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_highbd_smooth_v_predictor_64x32 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_highbd_smooth_v_predictor_4x16 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_highbd_smooth_v_predictor_16x4 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_highbd_smooth_v_predictor_8x32 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_highbd_smooth_v_predictor_32x8 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_highbd_smooth_v_predictor_16x64 as intra_high_pred_fn;
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_highbd_smooth_v_predictor_64x16 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_highbd_smooth_h_predictor_4x4 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_highbd_smooth_h_predictor_8x8 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_highbd_smooth_h_predictor_16x16 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_highbd_smooth_h_predictor_32x32 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_highbd_smooth_h_predictor_64x64 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_highbd_smooth_h_predictor_4x8 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_highbd_smooth_h_predictor_8x4 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_highbd_smooth_h_predictor_8x16 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_highbd_smooth_h_predictor_16x8 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_highbd_smooth_h_predictor_16x32 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_highbd_smooth_h_predictor_32x16 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_highbd_smooth_h_predictor_32x64 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_highbd_smooth_h_predictor_64x32 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_highbd_smooth_h_predictor_4x16 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_highbd_smooth_h_predictor_16x4 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_highbd_smooth_h_predictor_8x32 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_highbd_smooth_h_predictor_32x8 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_highbd_smooth_h_predictor_16x64 as intra_high_pred_fn;
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_highbd_smooth_h_predictor_64x16 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_4X4 as i32 as usize] =
        aom_highbd_dc_128_predictor_4x4 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_8X8 as i32 as usize] =
        aom_highbd_dc_128_predictor_8x8 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_16X16 as i32 as usize] =
        aom_highbd_dc_128_predictor_16x16 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_32X32 as i32 as usize] =
        aom_highbd_dc_128_predictor_32x32 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_64X64 as i32 as usize] =
        aom_highbd_dc_128_predictor_64x64 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_4X8 as i32 as usize] =
        aom_highbd_dc_128_predictor_4x8 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_8X4 as i32 as usize] =
        aom_highbd_dc_128_predictor_8x4 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_8X16 as i32 as usize] =
        aom_highbd_dc_128_predictor_8x16 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_16X8 as i32 as usize] =
        aom_highbd_dc_128_predictor_16x8 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_16X32 as i32 as usize] =
        aom_highbd_dc_128_predictor_16x32 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_32X16 as i32 as usize] =
        aom_highbd_dc_128_predictor_32x16 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_32X64 as i32 as usize] =
        aom_highbd_dc_128_predictor_32x64 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_64X32 as i32 as usize] =
        aom_highbd_dc_128_predictor_64x32 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_4X16 as i32 as usize] =
        aom_highbd_dc_128_predictor_4x16 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_16X4 as i32 as usize] =
        aom_highbd_dc_128_predictor_16x4 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_8X32 as i32 as usize] =
        aom_highbd_dc_128_predictor_8x32 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_32X8 as i32 as usize] =
        aom_highbd_dc_128_predictor_32x8 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_16X64 as i32 as usize] =
        aom_highbd_dc_128_predictor_16x64 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_64X16 as i32 as usize] =
        aom_highbd_dc_128_predictor_64x16 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_4X4 as i32 as usize] =
        aom_highbd_dc_top_predictor_4x4 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_8X8 as i32 as usize] =
        aom_highbd_dc_top_predictor_8x8 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_16X16 as i32 as usize] =
        aom_highbd_dc_top_predictor_16x16 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_32X32 as i32 as usize] =
        aom_highbd_dc_top_predictor_32x32 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_64X64 as i32 as usize] =
        aom_highbd_dc_top_predictor_64x64 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_4X8 as i32 as usize] =
        aom_highbd_dc_top_predictor_4x8 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_8X4 as i32 as usize] =
        aom_highbd_dc_top_predictor_8x4 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_8X16 as i32 as usize] =
        aom_highbd_dc_top_predictor_8x16 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_16X8 as i32 as usize] =
        aom_highbd_dc_top_predictor_16x8 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_16X32 as i32 as usize] =
        aom_highbd_dc_top_predictor_16x32 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_32X16 as i32 as usize] =
        aom_highbd_dc_top_predictor_32x16 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_32X64 as i32 as usize] =
        aom_highbd_dc_top_predictor_32x64 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_64X32 as i32 as usize] =
        aom_highbd_dc_top_predictor_64x32 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_4X16 as i32 as usize] =
        aom_highbd_dc_top_predictor_4x16 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_16X4 as i32 as usize] =
        aom_highbd_dc_top_predictor_16x4 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_8X32 as i32 as usize] =
        aom_highbd_dc_top_predictor_8x32 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_32X8 as i32 as usize] =
        aom_highbd_dc_top_predictor_32x8 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_16X64 as i32 as usize] =
        aom_highbd_dc_top_predictor_16x64 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_64X16 as i32 as usize] =
        aom_highbd_dc_top_predictor_64x16 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_4X4 as i32 as usize] =
        aom_highbd_dc_left_predictor_4x4 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_8X8 as i32 as usize] =
        aom_highbd_dc_left_predictor_8x8 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_16X16 as i32 as usize] =
        aom_highbd_dc_left_predictor_16x16 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_32X32 as i32 as usize] =
        aom_highbd_dc_left_predictor_32x32 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_64X64 as i32 as usize] =
        aom_highbd_dc_left_predictor_64x64 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_4X8 as i32 as usize] =
        aom_highbd_dc_left_predictor_4x8 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_8X4 as i32 as usize] =
        aom_highbd_dc_left_predictor_8x4 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_8X16 as i32 as usize] =
        aom_highbd_dc_left_predictor_8x16 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_16X8 as i32 as usize] =
        aom_highbd_dc_left_predictor_16x8 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_16X32 as i32 as usize] =
        aom_highbd_dc_left_predictor_16x32 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_32X16 as i32 as usize] =
        aom_highbd_dc_left_predictor_32x16 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_32X64 as i32 as usize] =
        aom_highbd_dc_left_predictor_32x64 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_64X32 as i32 as usize] =
        aom_highbd_dc_left_predictor_64x32 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_4X16 as i32 as usize] =
        aom_highbd_dc_left_predictor_4x16 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_16X4 as i32 as usize] =
        aom_highbd_dc_left_predictor_16x4 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_8X32 as i32 as usize] =
        aom_highbd_dc_left_predictor_8x32 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_32X8 as i32 as usize] =
        aom_highbd_dc_left_predictor_32x8 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_16X64 as i32 as usize] =
        aom_highbd_dc_left_predictor_16x64 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_64X16 as i32 as usize] =
        aom_highbd_dc_left_predictor_64x16 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_4X4 as i32 as usize] = aom_highbd_dc_predictor_4x4 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_8X8 as i32 as usize] = aom_highbd_dc_predictor_8x8 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_16X16 as i32 as usize] =
        aom_highbd_dc_predictor_16x16 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_32X32 as i32 as usize] =
        aom_highbd_dc_predictor_32x32 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_64X64 as i32 as usize] =
        aom_highbd_dc_predictor_64x64 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_4X8 as i32 as usize] = aom_highbd_dc_predictor_4x8 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_8X4 as i32 as usize] = aom_highbd_dc_predictor_8x4 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_8X16 as i32 as usize] =
        aom_highbd_dc_predictor_8x16 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_16X8 as i32 as usize] =
        aom_highbd_dc_predictor_16x8 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_16X32 as i32 as usize] =
        aom_highbd_dc_predictor_16x32 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_32X16 as i32 as usize] =
        aom_highbd_dc_predictor_32x16 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_32X64 as i32 as usize] =
        aom_highbd_dc_predictor_32x64 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_64X32 as i32 as usize] =
        aom_highbd_dc_predictor_64x32 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_4X16 as i32 as usize] =
        aom_highbd_dc_predictor_4x16 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_16X4 as i32 as usize] =
        aom_highbd_dc_predictor_16x4 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_8X32 as i32 as usize] =
        aom_highbd_dc_predictor_8x32 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_32X8 as i32 as usize] =
        aom_highbd_dc_predictor_32x8 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_16X64 as i32 as usize] =
        aom_highbd_dc_predictor_16x64 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_64X16 as i32 as usize] =
        aom_highbd_dc_predictor_64x16 as intra_high_pred_fn;
}
#[cfg(target_arch = "x86_64")]
unsafe extern "C-unwind" fn init_intra_predictors_internal() {
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[u8; 13]>() as usize)
            .wrapping_div(::core::mem::size_of::<u8>() as usize) as i32
            == INTRA_MODES as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(mode_to_angle_map) == INTRA_MODES\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            465 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"init_intra_predictors_internal\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    pred[V_PRED as i32 as usize][TX_4X4 as i32 as usize] = Some(aom_v_predictor_4x4_c);
    pred[V_PRED as i32 as usize][TX_8X8 as i32 as usize] = Some(aom_v_predictor_8x8_c);
    pred[V_PRED as i32 as usize][TX_16X16 as i32 as usize] = Some(aom_v_predictor_16x16_c);
    pred[V_PRED as i32 as usize][TX_32X32 as i32 as usize] = aom_v_predictor_32x32 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_64X64 as i32 as usize] = aom_v_predictor_64x64 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_4X8 as i32 as usize] = aom_v_predictor_4x8 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_8X4 as i32 as usize] = aom_v_predictor_8x4 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_8X16 as i32 as usize] = aom_v_predictor_8x16 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_16X8 as i32 as usize] = aom_v_predictor_16x8 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_16X32 as i32 as usize] = aom_v_predictor_16x32 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_32X16 as i32 as usize] = aom_v_predictor_32x16 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_32X64 as i32 as usize] = aom_v_predictor_32x64 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_64X32 as i32 as usize] = aom_v_predictor_64x32 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_4X16 as i32 as usize] = aom_v_predictor_4x16 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_16X4 as i32 as usize] = aom_v_predictor_16x4 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_8X32 as i32 as usize] = aom_v_predictor_8x32 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_32X8 as i32 as usize] = aom_v_predictor_32x8 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_16X64 as i32 as usize] = aom_v_predictor_16x64 as intra_pred_fn;
    pred[V_PRED as i32 as usize][TX_64X16 as i32 as usize] = aom_v_predictor_64x16 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_4X4 as i32 as usize] = Some(aom_h_predictor_4x4_c);
    pred[H_PRED as i32 as usize][TX_8X8 as i32 as usize] = Some(aom_h_predictor_8x8_c);
    pred[H_PRED as i32 as usize][TX_16X16 as i32 as usize] = Some(aom_h_predictor_16x16_c);
    pred[H_PRED as i32 as usize][TX_32X32 as i32 as usize] = aom_h_predictor_32x32 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_64X64 as i32 as usize] = aom_h_predictor_64x64 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_4X8 as i32 as usize] = aom_h_predictor_4x8 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_8X4 as i32 as usize] = aom_h_predictor_8x4 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_8X16 as i32 as usize] = aom_h_predictor_8x16 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_16X8 as i32 as usize] = aom_h_predictor_16x8 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_16X32 as i32 as usize] = aom_h_predictor_16x32 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_32X16 as i32 as usize] = aom_h_predictor_32x16 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_32X64 as i32 as usize] = aom_h_predictor_32x64 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_64X32 as i32 as usize] = aom_h_predictor_64x32 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_4X16 as i32 as usize] = aom_h_predictor_4x16 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_16X4 as i32 as usize] = aom_h_predictor_16x4 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_8X32 as i32 as usize] = aom_h_predictor_8x32 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_32X8 as i32 as usize] = aom_h_predictor_32x8 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_16X64 as i32 as usize] = aom_h_predictor_16x64 as intra_pred_fn;
    pred[H_PRED as i32 as usize][TX_64X16 as i32 as usize] = aom_h_predictor_64x16 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_paeth_predictor_4x4 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_paeth_predictor_8x8 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_paeth_predictor_16x16 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_paeth_predictor_32x32 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_paeth_predictor_64x64 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_paeth_predictor_4x8 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_paeth_predictor_8x4 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_paeth_predictor_8x16 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_paeth_predictor_16x8 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_paeth_predictor_16x32 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_paeth_predictor_32x16 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_paeth_predictor_32x64 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_paeth_predictor_64x32 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_paeth_predictor_4x16 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_paeth_predictor_16x4 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_paeth_predictor_8x32 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_paeth_predictor_32x8 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_paeth_predictor_16x64 as intra_pred_fn;
    pred[PAETH_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_paeth_predictor_64x16 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_smooth_predictor_4x4 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_smooth_predictor_8x8 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_smooth_predictor_16x16 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_smooth_predictor_32x32 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_smooth_predictor_64x64 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_smooth_predictor_4x8 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_smooth_predictor_8x4 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_smooth_predictor_8x16 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_smooth_predictor_16x8 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_smooth_predictor_16x32 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_smooth_predictor_32x16 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_smooth_predictor_32x64 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_smooth_predictor_64x32 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_smooth_predictor_4x16 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_smooth_predictor_16x4 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_smooth_predictor_8x32 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_smooth_predictor_32x8 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_smooth_predictor_16x64 as intra_pred_fn;
    pred[SMOOTH_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_smooth_predictor_64x16 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_smooth_v_predictor_4x4 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_smooth_v_predictor_8x8 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_smooth_v_predictor_16x16 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_smooth_v_predictor_32x32 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_smooth_v_predictor_64x64 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_smooth_v_predictor_4x8 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_smooth_v_predictor_8x4 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_smooth_v_predictor_8x16 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_smooth_v_predictor_16x8 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_smooth_v_predictor_16x32 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_smooth_v_predictor_32x16 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_smooth_v_predictor_32x64 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_smooth_v_predictor_64x32 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_smooth_v_predictor_4x16 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_smooth_v_predictor_16x4 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_smooth_v_predictor_8x32 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_smooth_v_predictor_32x8 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_smooth_v_predictor_16x64 as intra_pred_fn;
    pred[SMOOTH_V_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_smooth_v_predictor_64x16 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_smooth_h_predictor_4x4 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_smooth_h_predictor_8x8 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_smooth_h_predictor_16x16 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_smooth_h_predictor_32x32 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        aom_smooth_h_predictor_64x64 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_smooth_h_predictor_4x8 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_smooth_h_predictor_8x4 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_smooth_h_predictor_8x16 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_smooth_h_predictor_16x8 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_smooth_h_predictor_16x32 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_smooth_h_predictor_32x16 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        aom_smooth_h_predictor_32x64 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        aom_smooth_h_predictor_64x32 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        aom_smooth_h_predictor_4x16 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        aom_smooth_h_predictor_16x4 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        aom_smooth_h_predictor_8x32 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        aom_smooth_h_predictor_32x8 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        aom_smooth_h_predictor_16x64 as intra_pred_fn;
    pred[SMOOTH_H_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        aom_smooth_h_predictor_64x16 as intra_pred_fn;
    dc_pred[0][0][TX_4X4 as i32 as usize] = Some(aom_dc_128_predictor_4x4_c);
    dc_pred[0][0][TX_8X8 as i32 as usize] = Some(aom_dc_128_predictor_8x8_c);
    dc_pred[0][0][TX_16X16 as i32 as usize] = Some(aom_dc_128_predictor_16x16_c);
    dc_pred[0][0][TX_32X32 as i32 as usize] = aom_dc_128_predictor_32x32 as intra_pred_fn;
    dc_pred[0][0][TX_64X64 as i32 as usize] = aom_dc_128_predictor_64x64 as intra_pred_fn;
    dc_pred[0][0][TX_4X8 as i32 as usize] = aom_dc_128_predictor_4x8 as intra_pred_fn;
    dc_pred[0][0][TX_8X4 as i32 as usize] = aom_dc_128_predictor_8x4 as intra_pred_fn;
    dc_pred[0][0][TX_8X16 as i32 as usize] = aom_dc_128_predictor_8x16 as intra_pred_fn;
    dc_pred[0][0][TX_16X8 as i32 as usize] = aom_dc_128_predictor_16x8 as intra_pred_fn;
    dc_pred[0][0][TX_16X32 as i32 as usize] = aom_dc_128_predictor_16x32 as intra_pred_fn;
    dc_pred[0][0][TX_32X16 as i32 as usize] = aom_dc_128_predictor_32x16 as intra_pred_fn;
    dc_pred[0][0][TX_32X64 as i32 as usize] = aom_dc_128_predictor_32x64 as intra_pred_fn;
    dc_pred[0][0][TX_64X32 as i32 as usize] = aom_dc_128_predictor_64x32 as intra_pred_fn;
    dc_pred[0][0][TX_4X16 as i32 as usize] = aom_dc_128_predictor_4x16 as intra_pred_fn;
    dc_pred[0][0][TX_16X4 as i32 as usize] = aom_dc_128_predictor_16x4 as intra_pred_fn;
    dc_pred[0][0][TX_8X32 as i32 as usize] = aom_dc_128_predictor_8x32 as intra_pred_fn;
    dc_pred[0][0][TX_32X8 as i32 as usize] = aom_dc_128_predictor_32x8 as intra_pred_fn;
    dc_pred[0][0][TX_16X64 as i32 as usize] = aom_dc_128_predictor_16x64 as intra_pred_fn;
    dc_pred[0][0][TX_64X16 as i32 as usize] = aom_dc_128_predictor_64x16 as intra_pred_fn;
    dc_pred[0][1][TX_4X4 as i32 as usize] = Some(aom_dc_top_predictor_4x4_c);
    dc_pred[0][1][TX_8X8 as i32 as usize] = Some(aom_dc_top_predictor_8x8_c);
    dc_pred[0][1][TX_16X16 as i32 as usize] = Some(aom_dc_top_predictor_16x16_c);
    dc_pred[0][1][TX_32X32 as i32 as usize] = aom_dc_top_predictor_32x32 as intra_pred_fn;
    dc_pred[0][1][TX_64X64 as i32 as usize] = aom_dc_top_predictor_64x64 as intra_pred_fn;
    dc_pred[0][1][TX_4X8 as i32 as usize] = aom_dc_top_predictor_4x8 as intra_pred_fn;
    dc_pred[0][1][TX_8X4 as i32 as usize] = aom_dc_top_predictor_8x4 as intra_pred_fn;
    dc_pred[0][1][TX_8X16 as i32 as usize] = aom_dc_top_predictor_8x16 as intra_pred_fn;
    dc_pred[0][1][TX_16X8 as i32 as usize] = aom_dc_top_predictor_16x8 as intra_pred_fn;
    dc_pred[0][1][TX_16X32 as i32 as usize] = aom_dc_top_predictor_16x32 as intra_pred_fn;
    dc_pred[0][1][TX_32X16 as i32 as usize] = aom_dc_top_predictor_32x16 as intra_pred_fn;
    dc_pred[0][1][TX_32X64 as i32 as usize] = aom_dc_top_predictor_32x64 as intra_pred_fn;
    dc_pred[0][1][TX_64X32 as i32 as usize] = aom_dc_top_predictor_64x32 as intra_pred_fn;
    dc_pred[0][1][TX_4X16 as i32 as usize] = aom_dc_top_predictor_4x16 as intra_pred_fn;
    dc_pred[0][1][TX_16X4 as i32 as usize] = aom_dc_top_predictor_16x4 as intra_pred_fn;
    dc_pred[0][1][TX_8X32 as i32 as usize] = aom_dc_top_predictor_8x32 as intra_pred_fn;
    dc_pred[0][1][TX_32X8 as i32 as usize] = aom_dc_top_predictor_32x8 as intra_pred_fn;
    dc_pred[0][1][TX_16X64 as i32 as usize] = aom_dc_top_predictor_16x64 as intra_pred_fn;
    dc_pred[0][1][TX_64X16 as i32 as usize] = aom_dc_top_predictor_64x16 as intra_pred_fn;
    dc_pred[1][0][TX_4X4 as i32 as usize] = Some(aom_dc_left_predictor_4x4_c);
    dc_pred[1][0][TX_8X8 as i32 as usize] = Some(aom_dc_left_predictor_8x8_c);
    dc_pred[1][0][TX_16X16 as i32 as usize] = Some(aom_dc_left_predictor_16x16_c);
    dc_pred[1][0][TX_32X32 as i32 as usize] = aom_dc_left_predictor_32x32 as intra_pred_fn;
    dc_pred[1][0][TX_64X64 as i32 as usize] = aom_dc_left_predictor_64x64 as intra_pred_fn;
    dc_pred[1][0][TX_4X8 as i32 as usize] = aom_dc_left_predictor_4x8 as intra_pred_fn;
    dc_pred[1][0][TX_8X4 as i32 as usize] = aom_dc_left_predictor_8x4 as intra_pred_fn;
    dc_pred[1][0][TX_8X16 as i32 as usize] = aom_dc_left_predictor_8x16 as intra_pred_fn;
    dc_pred[1][0][TX_16X8 as i32 as usize] = aom_dc_left_predictor_16x8 as intra_pred_fn;
    dc_pred[1][0][TX_16X32 as i32 as usize] = aom_dc_left_predictor_16x32 as intra_pred_fn;
    dc_pred[1][0][TX_32X16 as i32 as usize] = aom_dc_left_predictor_32x16 as intra_pred_fn;
    dc_pred[1][0][TX_32X64 as i32 as usize] = aom_dc_left_predictor_32x64 as intra_pred_fn;
    dc_pred[1][0][TX_64X32 as i32 as usize] = aom_dc_left_predictor_64x32 as intra_pred_fn;
    dc_pred[1][0][TX_4X16 as i32 as usize] = aom_dc_left_predictor_4x16 as intra_pred_fn;
    dc_pred[1][0][TX_16X4 as i32 as usize] = aom_dc_left_predictor_16x4 as intra_pred_fn;
    dc_pred[1][0][TX_8X32 as i32 as usize] = aom_dc_left_predictor_8x32 as intra_pred_fn;
    dc_pred[1][0][TX_32X8 as i32 as usize] = aom_dc_left_predictor_32x8 as intra_pred_fn;
    dc_pred[1][0][TX_16X64 as i32 as usize] = aom_dc_left_predictor_16x64 as intra_pred_fn;
    dc_pred[1][0][TX_64X16 as i32 as usize] = aom_dc_left_predictor_64x16 as intra_pred_fn;
    dc_pred[1][1][TX_4X4 as i32 as usize] = Some(aom_dc_predictor_4x4_c);
    dc_pred[1][1][TX_8X8 as i32 as usize] = Some(aom_dc_predictor_8x8_c);
    dc_pred[1][1][TX_16X16 as i32 as usize] = Some(aom_dc_predictor_16x16_c);
    dc_pred[1][1][TX_32X32 as i32 as usize] = aom_dc_predictor_32x32 as intra_pred_fn;
    dc_pred[1][1][TX_64X64 as i32 as usize] = aom_dc_predictor_64x64 as intra_pred_fn;
    dc_pred[1][1][TX_4X8 as i32 as usize] = aom_dc_predictor_4x8 as intra_pred_fn;
    dc_pred[1][1][TX_8X4 as i32 as usize] = aom_dc_predictor_8x4 as intra_pred_fn;
    dc_pred[1][1][TX_8X16 as i32 as usize] = aom_dc_predictor_8x16 as intra_pred_fn;
    dc_pred[1][1][TX_16X8 as i32 as usize] = aom_dc_predictor_16x8 as intra_pred_fn;
    dc_pred[1][1][TX_16X32 as i32 as usize] = aom_dc_predictor_16x32 as intra_pred_fn;
    dc_pred[1][1][TX_32X16 as i32 as usize] = aom_dc_predictor_32x16 as intra_pred_fn;
    dc_pred[1][1][TX_32X64 as i32 as usize] = aom_dc_predictor_32x64 as intra_pred_fn;
    dc_pred[1][1][TX_64X32 as i32 as usize] = aom_dc_predictor_64x32 as intra_pred_fn;
    dc_pred[1][1][TX_4X16 as i32 as usize] = aom_dc_predictor_4x16 as intra_pred_fn;
    dc_pred[1][1][TX_16X4 as i32 as usize] = aom_dc_predictor_16x4 as intra_pred_fn;
    dc_pred[1][1][TX_8X32 as i32 as usize] = aom_dc_predictor_8x32 as intra_pred_fn;
    dc_pred[1][1][TX_32X8 as i32 as usize] = aom_dc_predictor_32x8 as intra_pred_fn;
    dc_pred[1][1][TX_16X64 as i32 as usize] = aom_dc_predictor_16x64 as intra_pred_fn;
    dc_pred[1][1][TX_64X16 as i32 as usize] = aom_dc_predictor_64x16 as intra_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_4X4 as i32 as usize] = Some(aom_highbd_v_predictor_4x4_c);
    pred_high[V_PRED as i32 as usize][TX_8X8 as i32 as usize] = Some(aom_highbd_v_predictor_8x8_c);
    pred_high[V_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        Some(aom_highbd_v_predictor_16x16_c);
    pred_high[V_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        Some(aom_highbd_v_predictor_32x32_c);
    pred_high[V_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        Some(aom_highbd_v_predictor_64x64_c);
    pred_high[V_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_highbd_v_predictor_4x8 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_highbd_v_predictor_8x4 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_highbd_v_predictor_8x16 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_highbd_v_predictor_16x8 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_highbd_v_predictor_16x32 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_highbd_v_predictor_32x16 as intra_high_pred_fn;
    pred_high[V_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        Some(aom_highbd_v_predictor_32x64_c);
    pred_high[V_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        Some(aom_highbd_v_predictor_64x32_c);
    pred_high[V_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        Some(aom_highbd_v_predictor_4x16_c);
    pred_high[V_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        Some(aom_highbd_v_predictor_16x4_c);
    pred_high[V_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        Some(aom_highbd_v_predictor_8x32_c);
    pred_high[V_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        Some(aom_highbd_v_predictor_32x8_c);
    pred_high[V_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        Some(aom_highbd_v_predictor_16x64_c);
    pred_high[V_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        Some(aom_highbd_v_predictor_64x16_c);
    pred_high[H_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        aom_highbd_h_predictor_4x4 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        aom_highbd_h_predictor_8x8 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        aom_highbd_h_predictor_16x16 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        aom_highbd_h_predictor_32x32 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        Some(aom_highbd_h_predictor_64x64_c);
    pred_high[H_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        aom_highbd_h_predictor_4x8 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        aom_highbd_h_predictor_8x4 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        aom_highbd_h_predictor_8x16 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        aom_highbd_h_predictor_16x8 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        aom_highbd_h_predictor_16x32 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        aom_highbd_h_predictor_32x16 as intra_high_pred_fn;
    pred_high[H_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        Some(aom_highbd_h_predictor_32x64_c);
    pred_high[H_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        Some(aom_highbd_h_predictor_64x32_c);
    pred_high[H_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        Some(aom_highbd_h_predictor_4x16_c);
    pred_high[H_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        Some(aom_highbd_h_predictor_16x4_c);
    pred_high[H_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        Some(aom_highbd_h_predictor_8x32_c);
    pred_high[H_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        Some(aom_highbd_h_predictor_32x8_c);
    pred_high[H_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        Some(aom_highbd_h_predictor_16x64_c);
    pred_high[H_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        Some(aom_highbd_h_predictor_64x16_c);
    pred_high[PAETH_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_4x4_c);
    pred_high[PAETH_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_8x8_c);
    pred_high[PAETH_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_16x16_c);
    pred_high[PAETH_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_32x32_c);
    pred_high[PAETH_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_64x64_c);
    pred_high[PAETH_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_4x8_c);
    pred_high[PAETH_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_8x4_c);
    pred_high[PAETH_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_8x16_c);
    pred_high[PAETH_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_16x8_c);
    pred_high[PAETH_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_16x32_c);
    pred_high[PAETH_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_32x16_c);
    pred_high[PAETH_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_32x64_c);
    pred_high[PAETH_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_64x32_c);
    pred_high[PAETH_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_4x16_c);
    pred_high[PAETH_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_16x4_c);
    pred_high[PAETH_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_8x32_c);
    pred_high[PAETH_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_32x8_c);
    pred_high[PAETH_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_16x64_c);
    pred_high[PAETH_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        Some(aom_highbd_paeth_predictor_64x16_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_4x4_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_8x8_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_16x16_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_32x32_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_64x64_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_4x8_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_8x4_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_8x16_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_16x8_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_16x32_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_32x16_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_32x64_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_64x32_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_4x16_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_16x4_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_8x32_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_32x8_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_16x64_c);
    pred_high[SMOOTH_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        Some(aom_highbd_smooth_predictor_64x16_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_4x4_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_8x8_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_16x16_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_32x32_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_64x64_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_4x8_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_8x4_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_8x16_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_16x8_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_16x32_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_32x16_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_32x64_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_64x32_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_4x16_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_16x4_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_8x32_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_32x8_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_16x64_c);
    pred_high[SMOOTH_V_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        Some(aom_highbd_smooth_v_predictor_64x16_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_4X4 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_4x4_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_8X8 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_8x8_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_16X16 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_16x16_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_32X32 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_32x32_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_64X64 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_64x64_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_4X8 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_4x8_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_8X4 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_8x4_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_8X16 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_8x16_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_16X8 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_16x8_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_16X32 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_16x32_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_32X16 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_32x16_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_32X64 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_32x64_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_64X32 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_64x32_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_4X16 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_4x16_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_16X4 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_16x4_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_8X32 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_8x32_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_32X8 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_32x8_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_16X64 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_16x64_c);
    pred_high[SMOOTH_H_PRED as i32 as usize][TX_64X16 as i32 as usize] =
        Some(aom_highbd_smooth_h_predictor_64x16_c);
    dc_pred_high[0][0][TX_4X4 as i32 as usize] =
        aom_highbd_dc_128_predictor_4x4 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_8X8 as i32 as usize] =
        aom_highbd_dc_128_predictor_8x8 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_16X16 as i32 as usize] =
        aom_highbd_dc_128_predictor_16x16 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_32X32 as i32 as usize] =
        aom_highbd_dc_128_predictor_32x32 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_64X64 as i32 as usize] = Some(aom_highbd_dc_128_predictor_64x64_c);
    dc_pred_high[0][0][TX_4X8 as i32 as usize] =
        aom_highbd_dc_128_predictor_4x8 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_8X4 as i32 as usize] =
        aom_highbd_dc_128_predictor_8x4 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_8X16 as i32 as usize] =
        aom_highbd_dc_128_predictor_8x16 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_16X8 as i32 as usize] =
        aom_highbd_dc_128_predictor_16x8 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_16X32 as i32 as usize] =
        aom_highbd_dc_128_predictor_16x32 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_32X16 as i32 as usize] =
        aom_highbd_dc_128_predictor_32x16 as intra_high_pred_fn;
    dc_pred_high[0][0][TX_32X64 as i32 as usize] = Some(aom_highbd_dc_128_predictor_32x64_c);
    dc_pred_high[0][0][TX_64X32 as i32 as usize] = Some(aom_highbd_dc_128_predictor_64x32_c);
    dc_pred_high[0][0][TX_4X16 as i32 as usize] = Some(aom_highbd_dc_128_predictor_4x16_c);
    dc_pred_high[0][0][TX_16X4 as i32 as usize] = Some(aom_highbd_dc_128_predictor_16x4_c);
    dc_pred_high[0][0][TX_8X32 as i32 as usize] = Some(aom_highbd_dc_128_predictor_8x32_c);
    dc_pred_high[0][0][TX_32X8 as i32 as usize] = Some(aom_highbd_dc_128_predictor_32x8_c);
    dc_pred_high[0][0][TX_16X64 as i32 as usize] = Some(aom_highbd_dc_128_predictor_16x64_c);
    dc_pred_high[0][0][TX_64X16 as i32 as usize] = Some(aom_highbd_dc_128_predictor_64x16_c);
    dc_pred_high[0][1][TX_4X4 as i32 as usize] =
        aom_highbd_dc_top_predictor_4x4 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_8X8 as i32 as usize] =
        aom_highbd_dc_top_predictor_8x8 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_16X16 as i32 as usize] =
        aom_highbd_dc_top_predictor_16x16 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_32X32 as i32 as usize] =
        aom_highbd_dc_top_predictor_32x32 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_64X64 as i32 as usize] = Some(aom_highbd_dc_top_predictor_64x64_c);
    dc_pred_high[0][1][TX_4X8 as i32 as usize] =
        aom_highbd_dc_top_predictor_4x8 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_8X4 as i32 as usize] =
        aom_highbd_dc_top_predictor_8x4 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_8X16 as i32 as usize] =
        aom_highbd_dc_top_predictor_8x16 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_16X8 as i32 as usize] =
        aom_highbd_dc_top_predictor_16x8 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_16X32 as i32 as usize] =
        aom_highbd_dc_top_predictor_16x32 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_32X16 as i32 as usize] =
        aom_highbd_dc_top_predictor_32x16 as intra_high_pred_fn;
    dc_pred_high[0][1][TX_32X64 as i32 as usize] = Some(aom_highbd_dc_top_predictor_32x64_c);
    dc_pred_high[0][1][TX_64X32 as i32 as usize] = Some(aom_highbd_dc_top_predictor_64x32_c);
    dc_pred_high[0][1][TX_4X16 as i32 as usize] = Some(aom_highbd_dc_top_predictor_4x16_c);
    dc_pred_high[0][1][TX_16X4 as i32 as usize] = Some(aom_highbd_dc_top_predictor_16x4_c);
    dc_pred_high[0][1][TX_8X32 as i32 as usize] = Some(aom_highbd_dc_top_predictor_8x32_c);
    dc_pred_high[0][1][TX_32X8 as i32 as usize] = Some(aom_highbd_dc_top_predictor_32x8_c);
    dc_pred_high[0][1][TX_16X64 as i32 as usize] = Some(aom_highbd_dc_top_predictor_16x64_c);
    dc_pred_high[0][1][TX_64X16 as i32 as usize] = Some(aom_highbd_dc_top_predictor_64x16_c);
    dc_pred_high[1][0][TX_4X4 as i32 as usize] =
        aom_highbd_dc_left_predictor_4x4 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_8X8 as i32 as usize] =
        aom_highbd_dc_left_predictor_8x8 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_16X16 as i32 as usize] =
        aom_highbd_dc_left_predictor_16x16 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_32X32 as i32 as usize] =
        aom_highbd_dc_left_predictor_32x32 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_64X64 as i32 as usize] = Some(aom_highbd_dc_left_predictor_64x64_c);
    dc_pred_high[1][0][TX_4X8 as i32 as usize] =
        aom_highbd_dc_left_predictor_4x8 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_8X4 as i32 as usize] =
        aom_highbd_dc_left_predictor_8x4 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_8X16 as i32 as usize] =
        aom_highbd_dc_left_predictor_8x16 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_16X8 as i32 as usize] =
        aom_highbd_dc_left_predictor_16x8 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_16X32 as i32 as usize] =
        aom_highbd_dc_left_predictor_16x32 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_32X16 as i32 as usize] =
        aom_highbd_dc_left_predictor_32x16 as intra_high_pred_fn;
    dc_pred_high[1][0][TX_32X64 as i32 as usize] = Some(aom_highbd_dc_left_predictor_32x64_c);
    dc_pred_high[1][0][TX_64X32 as i32 as usize] = Some(aom_highbd_dc_left_predictor_64x32_c);
    dc_pred_high[1][0][TX_4X16 as i32 as usize] = Some(aom_highbd_dc_left_predictor_4x16_c);
    dc_pred_high[1][0][TX_16X4 as i32 as usize] = Some(aom_highbd_dc_left_predictor_16x4_c);
    dc_pred_high[1][0][TX_8X32 as i32 as usize] = Some(aom_highbd_dc_left_predictor_8x32_c);
    dc_pred_high[1][0][TX_32X8 as i32 as usize] = Some(aom_highbd_dc_left_predictor_32x8_c);
    dc_pred_high[1][0][TX_16X64 as i32 as usize] = Some(aom_highbd_dc_left_predictor_16x64_c);
    dc_pred_high[1][0][TX_64X16 as i32 as usize] = Some(aom_highbd_dc_left_predictor_64x16_c);
    dc_pred_high[1][1][TX_4X4 as i32 as usize] = Some(aom_highbd_dc_predictor_4x4_c);
    dc_pred_high[1][1][TX_8X8 as i32 as usize] = Some(aom_highbd_dc_predictor_8x8_c);
    dc_pred_high[1][1][TX_16X16 as i32 as usize] = Some(aom_highbd_dc_predictor_16x16_c);
    dc_pred_high[1][1][TX_32X32 as i32 as usize] = Some(aom_highbd_dc_predictor_32x32_c);
    dc_pred_high[1][1][TX_64X64 as i32 as usize] = Some(aom_highbd_dc_predictor_64x64_c);
    dc_pred_high[1][1][TX_4X8 as i32 as usize] = aom_highbd_dc_predictor_4x8 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_8X4 as i32 as usize] = aom_highbd_dc_predictor_8x4 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_8X16 as i32 as usize] =
        aom_highbd_dc_predictor_8x16 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_16X8 as i32 as usize] =
        aom_highbd_dc_predictor_16x8 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_16X32 as i32 as usize] =
        aom_highbd_dc_predictor_16x32 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_32X16 as i32 as usize] =
        aom_highbd_dc_predictor_32x16 as intra_high_pred_fn;
    dc_pred_high[1][1][TX_32X64 as i32 as usize] = Some(aom_highbd_dc_predictor_32x64_c);
    dc_pred_high[1][1][TX_64X32 as i32 as usize] = Some(aom_highbd_dc_predictor_64x32_c);
    dc_pred_high[1][1][TX_4X16 as i32 as usize] = Some(aom_highbd_dc_predictor_4x16_c);
    dc_pred_high[1][1][TX_16X4 as i32 as usize] = Some(aom_highbd_dc_predictor_16x4_c);
    dc_pred_high[1][1][TX_8X32 as i32 as usize] = Some(aom_highbd_dc_predictor_8x32_c);
    dc_pred_high[1][1][TX_32X8 as i32 as usize] = Some(aom_highbd_dc_predictor_32x8_c);
    dc_pred_high[1][1][TX_16X64 as i32 as usize] = Some(aom_highbd_dc_predictor_16x64_c);
    dc_pred_high[1][1][TX_64X16 as i32 as usize] = Some(aom_highbd_dc_predictor_64x16_c);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_dr_prediction_z1_c"
)]
pub unsafe extern "C-unwind" fn av1_dr_prediction_z1_c(
    mut dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
    upsample_above: i32,
    dx: i32,
    dy: i32,
) {
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let mut x: i32 = 0;
    let mut base: i32 = 0;
    let mut shift: i32 = 0;
    let mut val: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(dy == 1) {
        crate::platform::ferrisma_assert_fail(
            b"dy == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            539 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_dr_prediction_z1_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(dx > 0) {
        crate::platform::ferrisma_assert_fail(
            b"dx > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            540 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_dr_prediction_z1_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let max_base_x: i32 = (bw + bh - 1) << upsample_above;
    let frac_bits: i32 = 6 - upsample_above;
    let base_inc: i32 = 1 << upsample_above;
    x = dx;
    r = 0;
    while r < bh {
        base = x >> frac_bits;
        shift = (x << upsample_above & 0x3f) >> 1;
        if base >= max_base_x {
            let mut i: i32 = r;
            while i < bh {
                memset(
                    dst as *mut core::ffi::c_void,
                    *above.offset(max_base_x as isize) as i32,
                    (bw as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
                );
                dst = dst.offset(stride as isize);
                i += 1;
            }
            return;
        }
        c = 0;
        while c < bw {
            if base < max_base_x {
                val = *above.offset(base as isize) as i32 * (32 - shift)
                    + *above.offset((base + 1) as isize) as i32 * shift;
                *dst.offset(c as isize) = (val + (1 << 5 >> 1) >> 5) as u8;
            } else {
                *dst.offset(c as isize) = *above.offset(max_base_x as isize);
            }
            c += 1;
            base += base_inc;
        }
        r += 1;
        dst = dst.offset(stride as isize);
        x += dx;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_dr_prediction_z2_c"
)]
pub unsafe extern "C-unwind" fn av1_dr_prediction_z2_c(
    mut dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(dx > 0) {
        crate::platform::ferrisma_assert_fail(
            b"dx > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            574 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_dr_prediction_z2_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(dy > 0) {
        crate::platform::ferrisma_assert_fail(
            b"dy > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            575 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_dr_prediction_z2_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let min_base_x: i32 = -(1 << upsample_above);
    let min_base_y: i32 = -(1 << upsample_left);
    let frac_bits_x: i32 = 6 - upsample_above;
    let frac_bits_y: i32 = 6 - upsample_left;
    let mut r: i32 = 0;
    while r < bh {
        let mut c: i32 = 0;
        while c < bw {
            let mut val: i32 = 0;
            let mut y: i32 = r + 1;
            let mut x: i32 = (c << 6) - y * dx;
            let base_x: i32 = x >> frac_bits_x;
            if base_x >= min_base_x {
                let shift: i32 = (x * (1 << upsample_above) & 0x3f) >> 1;
                val = *above.offset(base_x as isize) as i32 * (32 - shift)
                    + *above.offset((base_x + 1) as isize) as i32 * shift;
                val = val + (1 << 5 >> 1) >> 5;
            } else {
                x = c + 1;
                y = (r << 6) - x * dy;
                let base_y: i32 = y >> frac_bits_y;
                if cfg!(debug_assertions) as i32 != 0 && !(base_y >= min_base_y) {
                    crate::platform::ferrisma_assert_fail(
                        b"base_y >= min_base_y\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                            as *const core::ffi::c_char,
                        597 as u32,
                        (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                            *b"av1_dr_prediction_z2_c\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                let shift_0: i32 = (y * (1 << upsample_left) & 0x3f) >> 1;
                val = *left.offset(base_y as isize) as i32 * (32 - shift_0)
                    + *left.offset((base_y + 1) as isize) as i32 * shift_0;
                val = val + (1 << 5 >> 1) >> 5;
            }
            *dst.offset(c as isize) = val as u8;
            c += 1;
        }
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_dr_prediction_z3_c"
)]
pub unsafe extern "C-unwind" fn av1_dr_prediction_z3_c(
    dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let mut y: i32 = 0;
    let mut base: i32 = 0;
    let mut shift: i32 = 0;
    let mut val: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(dx == 1) {
        crate::platform::ferrisma_assert_fail(
            b"dx == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            617 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_dr_prediction_z3_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(dy > 0) {
        crate::platform::ferrisma_assert_fail(
            b"dy > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            618 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_dr_prediction_z3_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let max_base_y: i32 = (bw + bh - 1) << upsample_left;
    let frac_bits: i32 = 6 - upsample_left;
    let base_inc: i32 = 1 << upsample_left;
    y = dy;
    c = 0;
    while c < bw {
        base = y >> frac_bits;
        shift = (y << upsample_left & 0x3f) >> 1;
        r = 0;
        while r < bh {
            if base < max_base_y {
                val = *left.offset(base as isize) as i32 * (32 - shift)
                    + *left.offset((base + 1) as isize) as i32 * shift;
                *dst.offset((r as isize * stride + c as isize) as isize) =
                    (val + (1 << 5 >> 1) >> 5) as u8;
                r += 1;
                base += base_inc;
            } else {
                while r < bh {
                    *dst.offset((r as isize * stride + c as isize) as isize) =
                        *left.offset(max_base_y as isize);
                    r += 1;
                }
                break;
            }
        }
        c += 1;
        y += dy;
    }
}
unsafe extern "C-unwind" fn dr_predictor(
    dst: *mut u8,
    stride: isize,
    tx_size: TX_SIZE,
    above: *const u8,
    left: *const u8,
    upsample_above: i32,
    upsample_left: i32,
    angle: i32,
) {
    let dx: i32 = av1_get_dx(angle) as i32;
    let dy: i32 = av1_get_dy(angle) as i32;
    let bw: i32 = tx_size_wide[tx_size as usize];
    let bh: i32 = tx_size_high[tx_size as usize];
    if cfg!(debug_assertions) as i32 != 0 && !(angle > 0 && angle < 270) {
        crate::platform::ferrisma_assert_fail(
            b"angle > 0 && angle < 270\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            647 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"dr_predictor\0"))
                .as_ptr(),
        );
    } else {
    };
    if angle > 0 && angle < 90 {
        av1_dr_prediction_z1.expect("non-null function pointer")(
            dst,
            stride,
            bw,
            bh,
            above,
            left,
            upsample_above,
            dx,
            dy,
        );
    } else if angle > 90 && angle < 180 {
        av1_dr_prediction_z2.expect("non-null function pointer")(
            dst,
            stride,
            bw,
            bh,
            above,
            left,
            upsample_above,
            upsample_left,
            dx,
            dy,
        );
    } else if angle > 180 && angle < 270 {
        av1_dr_prediction_z3.expect("non-null function pointer")(
            dst,
            stride,
            bw,
            bh,
            above,
            left,
            upsample_left,
            dx,
            dy,
        );
    } else if angle == 90 {
        (pred[V_PRED as i32 as usize][tx_size as usize]).expect("non-null function pointer")(
            dst, stride, above, left,
        );
    } else if angle == 180 {
        (pred[H_PRED as i32 as usize][tx_size as usize]).expect("non-null function pointer")(
            dst, stride, above, left,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_dr_prediction_z1_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z1_c(
    mut dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    upsample_above: i32,
    dx: i32,
    dy: i32,
    bd: i32,
) {
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let mut x: i32 = 0;
    let mut base: i32 = 0;
    let mut shift: i32 = 0;
    let mut val: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(dy == 1) {
        crate::platform::ferrisma_assert_fail(
            b"dy == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            676 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_highbd_dr_prediction_z1_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(dx > 0) {
        crate::platform::ferrisma_assert_fail(
            b"dx > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            677 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_highbd_dr_prediction_z1_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let max_base_x: i32 = (bw + bh - 1) << upsample_above;
    let frac_bits: i32 = 6 - upsample_above;
    let base_inc: i32 = 1 << upsample_above;
    x = dx;
    r = 0;
    while r < bh {
        base = x >> frac_bits;
        shift = (x << upsample_above & 0x3f) >> 1;
        if base >= max_base_x {
            let mut i: i32 = r;
            while i < bh {
                aom_memset16(
                    dst as *mut core::ffi::c_void,
                    *above.offset(max_base_x as isize) as i32,
                    bw as usize,
                );
                dst = dst.offset(stride as isize);
                i += 1;
            }
            return;
        }
        c = 0;
        while c < bw {
            if base < max_base_x {
                val = *above.offset(base as isize) as i32 * (32 - shift)
                    + *above.offset((base + 1) as isize) as i32 * shift;
                *dst.offset(c as isize) = (val + (1 << 5 >> 1) >> 5) as u16;
            } else {
                *dst.offset(c as isize) = *above.offset(max_base_x as isize);
            }
            c += 1;
            base += base_inc;
        }
        r += 1;
        dst = dst.offset(stride as isize);
        x += dx;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_dr_prediction_z2_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z2_c(
    mut dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    bd: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(dx > 0) {
        crate::platform::ferrisma_assert_fail(
            b"dx > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            712 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_highbd_dr_prediction_z2_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(dy > 0) {
        crate::platform::ferrisma_assert_fail(
            b"dy > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            713 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_highbd_dr_prediction_z2_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let min_base_x: i32 = -(1 << upsample_above);
    let min_base_y: i32 = -(1 << upsample_left);
    let frac_bits_x: i32 = 6 - upsample_above;
    let frac_bits_y: i32 = 6 - upsample_left;
    let mut r: i32 = 0;
    while r < bh {
        let mut c: i32 = 0;
        while c < bw {
            let mut val: i32 = 0;
            let mut y: i32 = r + 1;
            let mut x: i32 = (c << 6) - y * dx;
            let base_x: i32 = x >> frac_bits_x;
            if base_x >= min_base_x {
                let shift: i32 = (x * (1 << upsample_above) & 0x3f) >> 1;
                val = *above.offset(base_x as isize) as i32 * (32 - shift)
                    + *above.offset((base_x + 1) as isize) as i32 * shift;
                val = val + (1 << 5 >> 1) >> 5;
            } else {
                x = c + 1;
                y = (r << 6) - x * dy;
                let base_y: i32 = y >> frac_bits_y;
                if cfg!(debug_assertions) as i32 != 0 && !(base_y >= min_base_y) {
                    crate::platform::ferrisma_assert_fail(
                        b"base_y >= min_base_y\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                            as *const core::ffi::c_char,
                        735 as u32,
                        (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                            *b"av1_highbd_dr_prediction_z2_c\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                let shift_0: i32 = (y * (1 << upsample_left) & 0x3f) >> 1;
                val = *left.offset(base_y as isize) as i32 * (32 - shift_0)
                    + *left.offset((base_y + 1) as isize) as i32 * shift_0;
                val = val + (1 << 5 >> 1) >> 5;
            }
            *dst.offset(c as isize) = val as u16;
            c += 1;
        }
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_dr_prediction_z3_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z3_c(
    dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    bd: i32,
) {
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let mut y: i32 = 0;
    let mut base: i32 = 0;
    let mut shift: i32 = 0;
    let mut val: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(dx == 1) {
        crate::platform::ferrisma_assert_fail(
            b"dx == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            756 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_highbd_dr_prediction_z3_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(dy > 0) {
        crate::platform::ferrisma_assert_fail(
            b"dy > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            757 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_highbd_dr_prediction_z3_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let max_base_y: i32 = (bw + bh - 1) << upsample_left;
    let frac_bits: i32 = 6 - upsample_left;
    let base_inc: i32 = 1 << upsample_left;
    y = dy;
    c = 0;
    while c < bw {
        base = y >> frac_bits;
        shift = (y << upsample_left & 0x3f) >> 1;
        r = 0;
        while r < bh {
            if base < max_base_y {
                val = *left.offset(base as isize) as i32 * (32 - shift)
                    + *left.offset((base + 1) as isize) as i32 * shift;
                *dst.offset((r as isize * stride + c as isize) as isize) =
                    (val + (1 << 5 >> 1) >> 5) as u16;
                r += 1;
                base += base_inc;
            } else {
                while r < bh {
                    *dst.offset((r as isize * stride + c as isize) as isize) =
                        *left.offset(max_base_y as isize);
                    r += 1;
                }
                break;
            }
        }
        c += 1;
        y += dy;
    }
}
unsafe extern "C-unwind" fn highbd_dr_predictor(
    dst: *mut u16,
    stride: isize,
    tx_size: TX_SIZE,
    above: *const u16,
    left: *const u16,
    upsample_above: i32,
    upsample_left: i32,
    angle: i32,
    bd: i32,
) {
    let dx: i32 = av1_get_dx(angle) as i32;
    let dy: i32 = av1_get_dy(angle) as i32;
    let bw: i32 = tx_size_wide[tx_size as usize];
    let bh: i32 = tx_size_high[tx_size as usize];
    if cfg!(debug_assertions) as i32 != 0 && !(angle > 0 && angle < 270) {
        crate::platform::ferrisma_assert_fail(
            b"angle > 0 && angle < 270\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            787 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"highbd_dr_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if angle > 0 && angle < 90 {
        av1_highbd_dr_prediction_z1.expect("non-null function pointer")(
            dst,
            stride,
            bw,
            bh,
            above,
            left,
            upsample_above,
            dx,
            dy,
            bd,
        );
    } else if angle > 90 && angle < 180 {
        av1_highbd_dr_prediction_z2.expect("non-null function pointer")(
            dst,
            stride,
            bw,
            bh,
            above,
            left,
            upsample_above,
            upsample_left,
            dx,
            dy,
            bd,
        );
    } else if angle > 180 && angle < 270 {
        av1_highbd_dr_prediction_z3.expect("non-null function pointer")(
            dst,
            stride,
            bw,
            bh,
            above,
            left,
            upsample_left,
            dx,
            dy,
            bd,
        );
    } else if angle == 90 {
        (pred_high[V_PRED as i32 as usize][tx_size as usize]).expect("non-null function pointer")(
            dst, stride, above, left, bd,
        );
    } else if angle == 180 {
        (pred_high[H_PRED as i32 as usize][tx_size as usize]).expect("non-null function pointer")(
            dst, stride, above, left, bd,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_filter_intra_taps")]
pub static av1_filter_intra_taps: crate::platform::Aligned16<[[[i8; 8]; 8]; 5]> =
    crate::platform::Aligned16([
        [
            [-6, 10, 0, 0, 0, 12, 0, 0],
            [-5, 2, 10, 0, 0, 9, 0, 0],
            [-3, 1, 1, 10, 0, 7, 0, 0],
            [-3, 1, 1, 2, 10, 5, 0, 0],
            [-4, 6, 0, 0, 0, 2, 12, 0],
            [-3, 2, 6, 0, 0, 2, 9, 0],
            [-3, 2, 2, 6, 0, 2, 7, 0],
            [-3, 1, 2, 2, 6, 3, 5, 0],
        ],
        [
            [-10, 16, 0, 0, 0, 10, 0, 0],
            [-6, 0, 16, 0, 0, 6, 0, 0],
            [-4, 0, 0, 16, 0, 4, 0, 0],
            [-2, 0, 0, 0, 16, 2, 0, 0],
            [-10, 16, 0, 0, 0, 0, 10, 0],
            [-6, 0, 16, 0, 0, 0, 6, 0],
            [-4, 0, 0, 16, 0, 0, 4, 0],
            [-2, 0, 0, 0, 16, 0, 2, 0],
        ],
        [
            [-8, 8, 0, 0, 0, 16, 0, 0],
            [-8, 0, 8, 0, 0, 16, 0, 0],
            [-8, 0, 0, 8, 0, 16, 0, 0],
            [-8, 0, 0, 0, 8, 16, 0, 0],
            [-4, 4, 0, 0, 0, 0, 16, 0],
            [-4, 0, 4, 0, 0, 0, 16, 0],
            [-4, 0, 0, 4, 0, 0, 16, 0],
            [-4, 0, 0, 0, 4, 0, 16, 0],
        ],
        [
            [-2, 8, 0, 0, 0, 10, 0, 0],
            [-1, 3, 8, 0, 0, 6, 0, 0],
            [-1, 2, 3, 8, 0, 4, 0, 0],
            [0, 1, 2, 3, 8, 2, 0, 0],
            [-1, 4, 0, 0, 0, 3, 10, 0],
            [-1, 3, 4, 0, 0, 4, 6, 0],
            [-1, 2, 3, 4, 0, 4, 4, 0],
            [-1, 2, 2, 3, 4, 3, 3, 0],
        ],
        [
            [-12, 14, 0, 0, 0, 14, 0, 0],
            [-10, 0, 14, 0, 0, 12, 0, 0],
            [-9, 0, 0, 14, 0, 11, 0, 0],
            [-8, 0, 0, 0, 14, 10, 0, 0],
            [-10, 12, 0, 0, 0, 0, 14, 0],
            [-9, 1, 12, 0, 0, 0, 12, 0],
            [-8, 0, 0, 12, 0, 1, 11, 0],
            [-7, 0, 0, 1, 12, 1, 9, 0],
        ],
    ]);
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_filter_intra_predictor_c"
)]
pub unsafe extern "C-unwind" fn av1_filter_intra_predictor_c(
    mut dst: *mut u8,
    stride: isize,
    tx_size: TX_SIZE,
    above: *const u8,
    left: *const u8,
    mode: i32,
) {
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let mut buffer: [[u8; 33]; 33] = [[0; 33]; 33];
    let bw: i32 = tx_size_wide[tx_size as usize];
    let bh: i32 = tx_size_high[tx_size as usize];
    if cfg!(debug_assertions) as i32 != 0 && !(bw <= 32 && bh <= 32) {
        crate::platform::ferrisma_assert_fail(
            b"bw <= 32 && bh <= 32\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            868 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"av1_filter_intra_predictor_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    r = 0;
    while r < bh {
        buffer[(r + 1) as usize][0] = *left.offset(r as isize);
        r += 1;
    }
    memcpy(
        (buffer[0]).as_mut_ptr() as *mut core::ffi::c_void,
        &*above.offset(-1 as isize) as *const u8 as *const core::ffi::c_void,
        ((bw + 1) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    r = 1;
    while r < bh + 1 {
        c = 1;
        while c < bw + 1 {
            let p0: u8 = buffer[(r - 1) as usize][(c - 1) as usize];
            let p1: u8 = buffer[(r - 1) as usize][c as usize];
            let p2: u8 = buffer[(r - 1) as usize][(c + 1) as usize];
            let p3: u8 = buffer[(r - 1) as usize][(c + 2) as usize];
            let p4: u8 = buffer[(r - 1) as usize][(c + 3) as usize];
            let p5: u8 = buffer[r as usize][(c - 1) as usize];
            let p6: u8 = buffer[(r + 1) as usize][(c - 1) as usize];
            let mut k: i32 = 0;
            while k < 8 {
                let r_offset: i32 = k >> 2;
                let c_offset: i32 = k & 0x3;
                let pr: i32 = av1_filter_intra_taps.0[mode as usize][k as usize][0] as i32
                    * p0 as i32
                    + av1_filter_intra_taps.0[mode as usize][k as usize][1] as i32 * p1 as i32
                    + av1_filter_intra_taps.0[mode as usize][k as usize][2] as i32 * p2 as i32
                    + av1_filter_intra_taps.0[mode as usize][k as usize][3] as i32 * p3 as i32
                    + av1_filter_intra_taps.0[mode as usize][k as usize][4] as i32 * p4 as i32
                    + av1_filter_intra_taps.0[mode as usize][k as usize][5] as i32 * p5 as i32
                    + av1_filter_intra_taps.0[mode as usize][k as usize][6] as i32 * p6 as i32;
                buffer[(r + r_offset) as usize][(c + c_offset) as usize] =
                    clip_pixel(pr + (1 << 4 >> 1) >> 4);
                k += 1;
            }
            c += 4;
        }
        r += 2;
    }
    r = 0;
    while r < bh {
        memcpy(
            dst as *mut core::ffi::c_void,
            &raw mut *(*buffer.as_mut_ptr().offset((r + 1) as isize))
                .as_mut_ptr()
                .offset(1) as *mut u8 as *const core::ffi::c_void,
            (bw as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
unsafe extern "C-unwind" fn highbd_filter_intra_predictor(
    mut dst: *mut u16,
    stride: isize,
    tx_size: TX_SIZE,
    above: *const u16,
    left: *const u16,
    mode: i32,
    bd: i32,
) {
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let mut buffer: [[u16; 33]; 33] = [[0; 33]; 33];
    let bw: i32 = tx_size_wide[tx_size as usize];
    let bh: i32 = tx_size_high[tx_size as usize];
    if cfg!(debug_assertions) as i32 != 0 && !(bw <= 32 && bh <= 32) {
        crate::platform::ferrisma_assert_fail(
            b"bw <= 32 && bh <= 32\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            918 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"highbd_filter_intra_predictor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    r = 0;
    while r < bh {
        buffer[(r + 1) as usize][0] = *left.offset(r as isize);
        r += 1;
    }
    memcpy(
        (buffer[0]).as_mut_ptr() as *mut core::ffi::c_void,
        &*above.offset(-1 as isize) as *const u16 as *const core::ffi::c_void,
        ((bw + 1) as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
    );
    r = 1;
    while r < bh + 1 {
        c = 1;
        while c < bw + 1 {
            let p0: u16 = buffer[(r - 1) as usize][(c - 1) as usize];
            let p1: u16 = buffer[(r - 1) as usize][c as usize];
            let p2: u16 = buffer[(r - 1) as usize][(c + 1) as usize];
            let p3: u16 = buffer[(r - 1) as usize][(c + 2) as usize];
            let p4: u16 = buffer[(r - 1) as usize][(c + 3) as usize];
            let p5: u16 = buffer[r as usize][(c - 1) as usize];
            let p6: u16 = buffer[(r + 1) as usize][(c - 1) as usize];
            let mut k: i32 = 0;
            while k < 8 {
                let r_offset: i32 = k >> 2;
                let c_offset: i32 = k & 0x3;
                let pr: i32 = av1_filter_intra_taps.0[mode as usize][k as usize][0] as i32
                    * p0 as i32
                    + av1_filter_intra_taps.0[mode as usize][k as usize][1] as i32 * p1 as i32
                    + av1_filter_intra_taps.0[mode as usize][k as usize][2] as i32 * p2 as i32
                    + av1_filter_intra_taps.0[mode as usize][k as usize][3] as i32 * p3 as i32
                    + av1_filter_intra_taps.0[mode as usize][k as usize][4] as i32 * p4 as i32
                    + av1_filter_intra_taps.0[mode as usize][k as usize][5] as i32 * p5 as i32
                    + av1_filter_intra_taps.0[mode as usize][k as usize][6] as i32 * p6 as i32;
                buffer[(r + r_offset) as usize][(c + c_offset) as usize] =
                    clip_pixel_highbd(pr + (1 << 4 >> 1) >> 4, bd);
                k += 1;
            }
            c += 4;
        }
        r += 2;
    }
    r = 0;
    while r < bh {
        memcpy(
            dst as *mut core::ffi::c_void,
            &raw mut *(*buffer.as_mut_ptr().offset((r + 1) as isize))
                .as_mut_ptr()
                .offset(1) as *mut u16 as *const core::ffi::c_void,
            (bw as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
        dst = dst.offset(stride as isize);
        r += 1;
    }
}
unsafe extern "C-unwind" fn is_smooth(mbmi: *const MB_MODE_INFO, plane: i32) -> i32 {
    if plane == 0 {
        let mode: PREDICTION_MODE = (*mbmi).mode;
        return (mode as i32 == SMOOTH_PRED as i32
            || mode as i32 == SMOOTH_V_PRED as i32
            || mode as i32 == SMOOTH_H_PRED as i32) as i32;
    } else {
        if is_inter_block(mbmi) != 0 {
            return 0;
        }
        let uv_mode: UV_PREDICTION_MODE = (*mbmi).uv_mode;
        return (uv_mode as i32 == UV_SMOOTH_PRED as i32
            || uv_mode as i32 == UV_SMOOTH_V_PRED as i32
            || uv_mode as i32 == UV_SMOOTH_H_PRED as i32) as i32;
    };
}
unsafe extern "C-unwind" fn get_intra_edge_filter_type(xd: *const MACROBLOCKD, plane: i32) -> i32 {
    let mut above: *const MB_MODE_INFO = 0 as *const MB_MODE_INFO;
    let mut left: *const MB_MODE_INFO = 0 as *const MB_MODE_INFO;
    if plane == 0 {
        above = (*xd).above_mbmi;
        left = (*xd).left_mbmi;
    } else {
        above = (*xd).chroma_above_mbmi;
        left = (*xd).chroma_left_mbmi;
    }
    return (!above.is_null() && is_smooth(above, plane) != 0
        || !left.is_null() && is_smooth(left, plane) != 0) as i32;
}
unsafe extern "C-unwind" fn intra_edge_filter_strength(
    bs0: i32,
    bs1: i32,
    delta: i32,
    type_0: i32,
) -> i32 {
    let d: i32 = abs(delta) as i32;
    let mut strength: i32 = 0;
    let blk_wh: i32 = bs0 + bs1;
    if type_0 == 0 {
        if blk_wh <= 8 {
            if d >= 56 {
                strength = 1;
            }
        } else if blk_wh <= 12 {
            if d >= 40 {
                strength = 1;
            }
        } else if blk_wh <= 16 {
            if d >= 40 {
                strength = 1;
            }
        } else if blk_wh <= 24 {
            if d >= 8 {
                strength = 1;
            }
            if d >= 16 {
                strength = 2;
            }
            if d >= 32 {
                strength = 3;
            }
        } else if blk_wh <= 32 {
            if d >= 1 {
                strength = 1;
            }
            if d >= 4 {
                strength = 2;
            }
            if d >= 32 {
                strength = 3;
            }
        } else if d >= 1 {
            strength = 3;
        }
    } else if blk_wh <= 8 {
        if d >= 40 {
            strength = 1;
        }
        if d >= 64 {
            strength = 2;
        }
    } else if blk_wh <= 16 {
        if d >= 20 {
            strength = 1;
        }
        if d >= 48 {
            strength = 2;
        }
    } else if blk_wh <= 24 {
        if d >= 4 {
            strength = 3;
        }
    } else if d >= 1 {
        strength = 3;
    }
    return strength;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_filter_intra_edge_c"
)]
pub unsafe extern "C-unwind" fn av1_filter_intra_edge_c(p: *mut u8, sz: i32, strength: i32) {
    if strength == 0 {
        return;
    }
    let kernel: [[i32; 5]; 3] = [[0, 4, 8, 4, 0], [0, 5, 6, 5, 0], [2, 4, 4, 4, 2]];
    let filt: i32 = strength - 1;
    let mut edge: [u8; 129] = [0; 129];
    memcpy(
        edge.as_mut_ptr() as *mut core::ffi::c_void,
        p as *const core::ffi::c_void,
        (sz as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    let mut i: i32 = 1;
    while i < sz {
        let mut s: i32 = 0;
        let mut j: i32 = 0;
        while j < INTRA_EDGE_TAPS {
            let mut k: i32 = i - 2 + j;
            k = if k < 0 { 0 } else { k };
            k = if k > sz - 1 { sz - 1 } else { k };
            s += edge[k as usize] as i32 * kernel[filt as usize][j as usize];
            j += 1;
        }
        s = s + 8 >> 4;
        *p.offset(i as isize) = s as u8;
        i += 1;
    }
}
unsafe extern "C-unwind" fn filter_intra_edge_corner(p_above: *mut u8, p_left: *mut u8) {
    let kernel: [i32; 3] = [5, 6, 5];
    let mut s: i32 = *p_left.offset(0) as i32 * kernel[0]
        + *p_above.offset(-1 as isize) as i32 * kernel[1]
        + *p_above.offset(0) as i32 * kernel[2];
    s = s + 8 >> 4;
    *p_above.offset(-1 as isize) = s as u8;
    *p_left.offset(-1 as isize) = s as u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_upsample_intra_edge_c"
)]
pub unsafe extern "C-unwind" fn av1_upsample_intra_edge_c(p: *mut u8, sz: i32) {
    if cfg!(debug_assertions) as i32 != 0 && !(sz <= 16) {
        crate::platform::ferrisma_assert_fail(
            b"sz <= MAX_UPSAMPLE_SZ\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1063 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_upsample_intra_edge_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut in_0: [u8; 19] = [0; 19];
    in_0[0] = *p.offset(-1 as isize);
    in_0[1] = *p.offset(-1 as isize);
    let mut i: i32 = 0;
    while i < sz {
        in_0[(i + 2) as usize] = *p.offset(i as isize);
        i += 1;
    }
    in_0[(sz + 2) as usize] = *p.offset((sz - 1) as isize);
    *p.offset(-2 as isize) = in_0[0];
    let mut i_0: i32 = 0;
    while i_0 < sz {
        let mut s: i32 = -(in_0[i_0 as usize] as i32)
            + 9 * in_0[(i_0 + 1) as usize] as i32
            + 9 * in_0[(i_0 + 2) as usize] as i32
            - in_0[(i_0 + 3) as usize] as i32;
        s = clip_pixel(s + 8 >> 4) as i32;
        *p.offset((2 * i_0 - 1) as isize) = s as u8;
        *p.offset((2 * i_0) as isize) = in_0[(i_0 + 2) as usize];
        i_0 += 1;
    }
}
unsafe extern "C-unwind" fn build_directional_and_filter_intra_predictors(
    ref_0: *const u8,
    ref_stride: i32,
    mut dst: *mut u8,
    dst_stride: i32,
    mode: PREDICTION_MODE,
    p_angle: i32,
    filter_intra_mode: FILTER_INTRA_MODE,
    tx_size: TX_SIZE,
    disable_edge_filter: i32,
    n_top_px: i32,
    n_topright_px: i32,
    n_left_px: i32,
    n_bottomleft_px: i32,
    intra_edge_filter_type: i32,
) {
    let mut i: i32 = 0;
    let above_ref: *const u8 = ref_0.offset(-(ref_stride as isize));
    let left_ref: *const u8 = ref_0.offset(-(1 as isize));
    let mut left_data: crate::platform::Aligned16<[u8; 160]> = crate::platform::Aligned16([0; 160]);
    let mut above_data: crate::platform::Aligned16<[u8; 160]> =
        crate::platform::Aligned16([0; 160]);
    let above_row: *mut u8 = above_data.0.as_mut_ptr().offset(16);
    let left_col: *mut u8 = left_data.0.as_mut_ptr().offset(16);
    let txwpx: i32 = tx_size_wide[tx_size as usize];
    let txhpx: i32 = tx_size_high[tx_size as usize];
    let mut need_left: i32 = extend_modes[mode as usize] as i32 & NEED_LEFT as i32;
    let mut need_above: i32 = extend_modes[mode as usize] as i32 & NEED_ABOVE as i32;
    let mut need_above_left: i32 = extend_modes[mode as usize] as i32 & NEED_ABOVELEFT as i32;
    let is_dr_mode: i32 = av1_is_directional_mode(mode) as i32;
    let use_filter_intra: i32 = (filter_intra_mode as i32 != FILTER_INTRA_MODES as i32) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(use_filter_intra != 0 || is_dr_mode != 0) {
        crate::platform::ferrisma_assert_fail(
            b"use_filter_intra || is_dr_mode\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1103 as u32,
            (::core::mem::transmute::<[u8; 46], [core::ffi::c_char; 46]>(
                *b"build_directional_and_filter_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    memset(
        left_data.0.as_mut_ptr() as *mut core::ffi::c_void,
        129,
        NUM_INTRA_NEIGHBOUR_PIXELS as usize,
    );
    memset(
        above_data.0.as_mut_ptr() as *mut core::ffi::c_void,
        127,
        NUM_INTRA_NEIGHBOUR_PIXELS as usize,
    );
    if is_dr_mode != 0 {
        if p_angle <= 90 {
            need_above = 1;
            need_left = 0;
            need_above_left = 1;
        } else if p_angle < 180 {
            need_above = 1;
            need_left = 1;
            need_above_left = 1;
        } else {
            need_above = 0;
            need_left = 1;
            need_above_left = 1;
        }
    }
    if use_filter_intra != 0 {
        need_above_left = 1;
        need_above = need_above_left;
        need_left = need_above;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(n_top_px >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"n_top_px >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1129 as u32,
            (::core::mem::transmute::<[u8; 46], [core::ffi::c_char; 46]>(
                *b"build_directional_and_filter_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(n_topright_px >= -1) {
        crate::platform::ferrisma_assert_fail(
            b"n_topright_px >= -1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1130 as u32,
            (::core::mem::transmute::<[u8; 46], [core::ffi::c_char; 46]>(
                *b"build_directional_and_filter_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(n_left_px >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"n_left_px >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1131 as u32,
            (::core::mem::transmute::<[u8; 46], [core::ffi::c_char; 46]>(
                *b"build_directional_and_filter_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(n_bottomleft_px >= -1) {
        crate::platform::ferrisma_assert_fail(
            b"n_bottomleft_px >= -1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1132 as u32,
            (::core::mem::transmute::<[u8; 46], [core::ffi::c_char; 46]>(
                *b"build_directional_and_filter_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if need_above == 0 && n_left_px == 0 || need_left == 0 && n_top_px == 0 {
        let mut val: i32 = 0;
        if need_left != 0 {
            val = if n_top_px > 0 {
                *above_ref.offset(0) as i32
            } else {
                129
            };
        } else {
            val = if n_left_px > 0 {
                *left_ref.offset(0) as i32
            } else {
                127
            };
        }
        i = 0;
        while i < txhpx {
            memset(dst as *mut core::ffi::c_void, val, txwpx as usize);
            dst = dst.offset(dst_stride as isize);
            i += 1;
        }
        return;
    }
    if need_left != 0 {
        let num_left_pixels_needed: i32 = txhpx + (if n_bottomleft_px >= 0 { txwpx } else { 0 });
        i = 0;
        if n_left_px > 0 {
            while i < n_left_px {
                *left_col.offset(i as isize) = *left_ref.offset((i * ref_stride) as isize);
                i += 1;
            }
            if n_bottomleft_px > 0 {
                if cfg!(debug_assertions) as i32 != 0 && !(i == txhpx) {
                    crate::platform::ferrisma_assert_fail(
                        b"i == txhpx\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1156 as u32,
                        (::core::mem::transmute::<[u8; 46], [core::ffi::c_char; 46]>(
                            *b"build_directional_and_filter_intra_predictors\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                while i < txhpx + n_bottomleft_px {
                    *left_col.offset(i as isize) = *left_ref.offset((i * ref_stride) as isize);
                    i += 1;
                }
            }
            if i < num_left_pixels_needed {
                memset(
                    &raw mut *left_col.offset(i as isize) as *mut u8 as *mut core::ffi::c_void,
                    *left_col.offset((i - 1) as isize) as i32,
                    (num_left_pixels_needed - i) as usize,
                );
            }
        } else if n_top_px > 0 {
            memset(
                left_col as *mut core::ffi::c_void,
                *above_ref.offset(0) as i32,
                num_left_pixels_needed as usize,
            );
        }
    }
    if need_above != 0 {
        let num_top_pixels_needed: i32 = txwpx + (if n_topright_px >= 0 { txhpx } else { 0 });
        if n_top_px > 0 {
            memcpy(
                above_row as *mut core::ffi::c_void,
                above_ref as *const core::ffi::c_void,
                n_top_px as usize,
            );
            i = n_top_px;
            if n_topright_px > 0 {
                if cfg!(debug_assertions) as i32 != 0 && !(n_top_px == txwpx) {
                    crate::platform::ferrisma_assert_fail(
                        b"n_top_px == txwpx\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1174 as u32,
                        (::core::mem::transmute::<[u8; 46], [core::ffi::c_char; 46]>(
                            *b"build_directional_and_filter_intra_predictors\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                memcpy(
                    above_row.offset(txwpx as isize) as *mut core::ffi::c_void,
                    above_ref.offset(txwpx as isize) as *const core::ffi::c_void,
                    n_topright_px as usize,
                );
                i += n_topright_px;
            }
            if i < num_top_pixels_needed {
                memset(
                    &raw mut *above_row.offset(i as isize) as *mut u8 as *mut core::ffi::c_void,
                    *above_row.offset((i - 1) as isize) as i32,
                    (num_top_pixels_needed - i) as usize,
                );
            }
        } else if n_left_px > 0 {
            memset(
                above_row as *mut core::ffi::c_void,
                *left_ref.offset(0) as i32,
                num_top_pixels_needed as usize,
            );
        }
    }
    if need_above_left != 0 {
        if n_top_px > 0 && n_left_px > 0 {
            *above_row.offset(-1 as isize) = *above_ref.offset(-1 as isize);
        } else if n_top_px > 0 {
            *above_row.offset(-1 as isize) = *above_ref.offset(0);
        } else if n_left_px > 0 {
            *above_row.offset(-1 as isize) = *left_ref.offset(0);
        } else {
            *above_row.offset(-1 as isize) = 128 as u8;
        }
        *left_col.offset(-1 as isize) = *above_row.offset(-1 as isize);
    }
    if use_filter_intra != 0 {
        av1_filter_intra_predictor.expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            tx_size,
            above_row,
            left_col,
            filter_intra_mode as i32,
        );
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && is_dr_mode == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_dr_mode\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1204 as u32,
            (::core::mem::transmute::<[u8; 46], [core::ffi::c_char; 46]>(
                *b"build_directional_and_filter_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut upsample_above: i32 = 0;
    let mut upsample_left: i32 = 0;
    if disable_edge_filter == 0 {
        let need_right: i32 = (p_angle < 90) as i32;
        let need_bottom: i32 = (p_angle > 180) as i32;
        if p_angle != 90 && p_angle != 180 {
            if cfg!(debug_assertions) as i32 != 0 && need_above_left == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"need_above_left\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1211 as u32,
                    (::core::mem::transmute::<[u8; 46], [core::ffi::c_char; 46]>(
                        *b"build_directional_and_filter_intra_predictors\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let ab_le: i32 = 1;
            if need_above != 0 && need_left != 0 && txwpx + txhpx >= 24 {
                filter_intra_edge_corner(above_row, left_col);
            }
            if need_above != 0 && n_top_px > 0 {
                let strength: i32 =
                    intra_edge_filter_strength(txwpx, txhpx, p_angle - 90, intra_edge_filter_type)
                        as i32;
                let n_px: i32 = n_top_px + ab_le + (if need_right != 0 { txhpx } else { 0 });
                av1_filter_intra_edge.expect("non-null function pointer")(
                    above_row.offset(-(ab_le as isize)),
                    n_px,
                    strength,
                );
            }
            if need_left != 0 && n_left_px > 0 {
                let strength_0: i32 =
                    intra_edge_filter_strength(txhpx, txwpx, p_angle - 180, intra_edge_filter_type)
                        as i32;
                let n_px_0: i32 = n_left_px + ab_le + (if need_bottom != 0 { txwpx } else { 0 });
                av1_filter_intra_edge.expect("non-null function pointer")(
                    left_col.offset(-(ab_le as isize)),
                    n_px_0,
                    strength_0,
                );
            }
        }
        upsample_above =
            av1_use_intra_edge_upsample(txwpx, txhpx, p_angle - 90, intra_edge_filter_type);
        if need_above != 0 && upsample_above != 0 {
            let n_px_1: i32 = txwpx + (if need_right != 0 { txhpx } else { 0 });
            av1_upsample_intra_edge.expect("non-null function pointer")(above_row, n_px_1);
        }
        upsample_left =
            av1_use_intra_edge_upsample(txhpx, txwpx, p_angle - 180, intra_edge_filter_type);
        if need_left != 0 && upsample_left != 0 {
            let n_px_2: i32 = txhpx + (if need_bottom != 0 { txwpx } else { 0 });
            av1_upsample_intra_edge.expect("non-null function pointer")(left_col, n_px_2);
        }
    }
    dr_predictor(
        dst,
        dst_stride as isize,
        tx_size,
        above_row,
        left_col,
        upsample_above,
        upsample_left,
        p_angle,
    );
}
unsafe extern "C-unwind" fn build_non_directional_intra_predictors(
    ref_0: *const u8,
    ref_stride: i32,
    mut dst: *mut u8,
    dst_stride: i32,
    mode: PREDICTION_MODE,
    tx_size: TX_SIZE,
    n_top_px: i32,
    n_left_px: i32,
) {
    let above_ref: *const u8 = ref_0.offset(-(ref_stride as isize));
    let left_ref: *const u8 = ref_0.offset(-(1 as isize));
    let txwpx: i32 = tx_size_wide[tx_size as usize];
    let txhpx: i32 = tx_size_high[tx_size as usize];
    let need_left: i32 = extend_modes[mode as usize] as i32 & NEED_LEFT as i32 as i32;
    let need_above: i32 = extend_modes[mode as usize] as i32 & NEED_ABOVE as i32 as i32;
    let need_above_left: i32 = extend_modes[mode as usize] as i32 & NEED_ABOVELEFT as i32 as i32;
    let mut i: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(n_top_px >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"n_top_px >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1259 as u32,
            (::core::mem::transmute::<[u8; 39], [core::ffi::c_char; 39]>(
                *b"build_non_directional_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(n_left_px >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"n_left_px >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1260 as u32,
            (::core::mem::transmute::<[u8; 39], [core::ffi::c_char; 39]>(
                *b"build_non_directional_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(mode as i32 == DC_PRED as i32
            || mode as i32 == SMOOTH_PRED as i32
            || mode as i32 == SMOOTH_V_PRED as i32
            || mode as i32 == SMOOTH_H_PRED as i32
            || mode as i32 == PAETH_PRED as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mode == DC_PRED || mode == SMOOTH_PRED || mode == SMOOTH_V_PRED || mode == SMOOTH_H_PRED || mode == PAETH_PRED\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                as *const core::ffi::c_char,
            1262 as u32,
            (::core::mem::transmute::<
                [u8; 39],
                [core::ffi::c_char; 39],
            >(*b"build_non_directional_intra_predictors\0"))
                .as_ptr(),
        );
    } else {
    };
    if need_above == 0 && n_left_px == 0 || need_left == 0 && n_top_px == 0 {
        let mut val: i32 = 0;
        if need_left != 0 {
            val = if n_top_px > 0 {
                *above_ref.offset(0) as i32
            } else {
                129
            };
        } else {
            val = if n_left_px > 0 {
                *left_ref.offset(0) as i32
            } else {
                127
            };
        }
        i = 0;
        while i < txhpx {
            memset(dst as *mut core::ffi::c_void, val, txwpx as usize);
            dst = dst.offset(dst_stride as isize);
            i += 1;
        }
        return;
    }
    let mut left_data: crate::platform::Aligned16<[u8; 160]> = crate::platform::Aligned16([0; 160]);
    let mut above_data: crate::platform::Aligned16<[u8; 160]> =
        crate::platform::Aligned16([0; 160]);
    let above_row: *mut u8 = above_data.0.as_mut_ptr().offset(16);
    let left_col: *mut u8 = left_data.0.as_mut_ptr().offset(16);
    if need_left != 0 {
        memset(
            left_data.0.as_mut_ptr() as *mut core::ffi::c_void,
            129,
            NUM_INTRA_NEIGHBOUR_PIXELS as usize,
        );
        if n_left_px > 0 {
            i = 0;
            while i < n_left_px {
                *left_col.offset(i as isize) = *left_ref.offset((i * ref_stride) as isize);
                i += 1;
            }
            if i < txhpx {
                memset(
                    &raw mut *left_col.offset(i as isize) as *mut u8 as *mut core::ffi::c_void,
                    *left_col.offset((i - 1) as isize) as i32,
                    (txhpx - i) as usize,
                );
            }
        } else if n_top_px > 0 {
            memset(
                left_col as *mut core::ffi::c_void,
                *above_ref.offset(0) as i32,
                txhpx as usize,
            );
        }
    }
    if need_above != 0 {
        memset(
            above_data.0.as_mut_ptr() as *mut core::ffi::c_void,
            127,
            NUM_INTRA_NEIGHBOUR_PIXELS as usize,
        );
        if n_top_px > 0 {
            memcpy(
                above_row as *mut core::ffi::c_void,
                above_ref as *const core::ffi::c_void,
                n_top_px as usize,
            );
            i = n_top_px;
            if i < txwpx {
                memset(
                    &raw mut *above_row.offset(i as isize) as *mut u8 as *mut core::ffi::c_void,
                    *above_row.offset((i - 1) as isize) as i32,
                    (txwpx - i) as usize,
                );
            }
        } else if n_left_px > 0 {
            memset(
                above_row as *mut core::ffi::c_void,
                *left_ref.offset(0) as i32,
                txwpx as usize,
            );
        }
    }
    if need_above_left != 0 {
        if n_top_px > 0 && n_left_px > 0 {
            *above_row.offset(-1 as isize) = *above_ref.offset(-1 as isize);
        } else if n_top_px > 0 {
            *above_row.offset(-1 as isize) = *above_ref.offset(0);
        } else if n_left_px > 0 {
            *above_row.offset(-1 as isize) = *left_ref.offset(0);
        } else {
            *above_row.offset(-1 as isize) = 128 as u8;
        }
        *left_col.offset(-1 as isize) = *above_row.offset(-1 as isize);
    }
    if mode as i32 == DC_PRED as i32 {
        (dc_pred[(n_left_px > 0) as i32 as usize][(n_top_px > 0) as i32 as usize]
            [tx_size as usize])
            .expect("non-null function pointer")(
            dst, dst_stride as isize, above_row, left_col
        );
    } else {
        (pred[mode as usize][tx_size as usize]).expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            above_row,
            left_col,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_filter_intra_edge_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_filter_intra_edge_c(
    p: *mut u16,
    sz: i32,
    strength: i32,
) {
    if strength == 0 {
        return;
    }
    let kernel: [[i32; 5]; 3] = [[0, 4, 8, 4, 0], [0, 5, 6, 5, 0], [2, 4, 4, 4, 2]];
    let filt: i32 = strength - 1;
    let mut edge: [u16; 129] = [0; 129];
    memcpy(
        edge.as_mut_ptr() as *mut core::ffi::c_void,
        p as *const core::ffi::c_void,
        (sz as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
    );
    let mut i: i32 = 1;
    while i < sz {
        let mut s: i32 = 0;
        let mut j: i32 = 0;
        while j < INTRA_EDGE_TAPS {
            let mut k: i32 = i - 2 + j;
            k = if k < 0 { 0 } else { k };
            k = if k > sz - 1 { sz - 1 } else { k };
            s += edge[k as usize] as i32 * kernel[filt as usize][j as usize];
            j += 1;
        }
        s = s + 8 >> 4;
        *p.offset(i as isize) = s as u16;
        i += 1;
    }
}
unsafe extern "C-unwind" fn highbd_filter_intra_edge_corner(p_above: *mut u16, p_left: *mut u16) {
    let kernel: [i32; 3] = [5, 6, 5];
    let mut s: i32 = *p_left.offset(0) as i32 * kernel[0]
        + *p_above.offset(-1 as isize) as i32 * kernel[1]
        + *p_above.offset(0) as i32 * kernel[2];
    s = s + 8 >> 4;
    *p_above.offset(-1 as isize) = s as u16;
    *p_left.offset(-1 as isize) = s as u16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_upsample_intra_edge_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_upsample_intra_edge_c(p: *mut u16, sz: i32, bd: i32) {
    if cfg!(debug_assertions) as i32 != 0 && !(sz <= 16) {
        crate::platform::ferrisma_assert_fail(
            b"sz <= MAX_UPSAMPLE_SZ\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1362 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"av1_highbd_upsample_intra_edge_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut in_0: [u16; 19] = [0; 19];
    in_0[0] = *p.offset(-1 as isize);
    in_0[1] = *p.offset(-1 as isize);
    let mut i: i32 = 0;
    while i < sz {
        in_0[(i + 2) as usize] = *p.offset(i as isize);
        i += 1;
    }
    in_0[(sz + 2) as usize] = *p.offset((sz - 1) as isize);
    *p.offset(-2 as isize) = in_0[0];
    let mut i_0: i32 = 0;
    while i_0 < sz {
        let mut s: i32 = -(in_0[i_0 as usize] as i32)
            + 9 * in_0[(i_0 + 1) as usize] as i32
            + 9 * in_0[(i_0 + 2) as usize] as i32
            - in_0[(i_0 + 3) as usize] as i32;
        s = s + 8 >> 4;
        s = clip_pixel_highbd(s, bd) as i32;
        *p.offset((2 * i_0 - 1) as isize) = s as u16;
        *p.offset((2 * i_0) as isize) = in_0[(i_0 + 2) as usize];
        i_0 += 1;
    }
}
unsafe extern "C-unwind" fn highbd_build_directional_and_filter_intra_predictors(
    ref8: *const u8,
    ref_stride: i32,
    dst8: *mut u8,
    dst_stride: i32,
    mode: PREDICTION_MODE,
    p_angle: i32,
    filter_intra_mode: FILTER_INTRA_MODE,
    tx_size: TX_SIZE,
    disable_edge_filter: i32,
    n_top_px: i32,
    n_topright_px: i32,
    n_left_px: i32,
    n_bottomleft_px: i32,
    intra_edge_filter_type: i32,
    bit_depth: i32,
) {
    let mut i: i32 = 0;
    let mut dst: *mut u16 = ((dst8 as usize) << 1) as *mut u16;
    let ref_0: *const u16 = ((ref8 as usize) << 1) as *mut u16;
    let mut left_data: crate::platform::Aligned16<[u16; 160]> =
        crate::platform::Aligned16([0; 160]);
    let mut above_data: crate::platform::Aligned16<[u16; 160]> =
        crate::platform::Aligned16([0; 160]);
    let above_row: *mut u16 = above_data.0.as_mut_ptr().offset(16);
    let left_col: *mut u16 = left_data.0.as_mut_ptr().offset(16);
    let txwpx: i32 = tx_size_wide[tx_size as usize];
    let txhpx: i32 = tx_size_high[tx_size as usize];
    let mut need_left: i32 = extend_modes[mode as usize] as i32 & NEED_LEFT as i32;
    let mut need_above: i32 = extend_modes[mode as usize] as i32 & NEED_ABOVE as i32;
    let mut need_above_left: i32 = extend_modes[mode as usize] as i32 & NEED_ABOVELEFT as i32;
    let above_ref: *const u16 = ref_0.offset(-(ref_stride as isize));
    let left_ref: *const u16 = ref_0.offset(-(1 as isize));
    let is_dr_mode: i32 = av1_is_directional_mode(mode) as i32;
    let use_filter_intra: i32 = (filter_intra_mode as i32 != FILTER_INTRA_MODES as i32) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(use_filter_intra != 0 || is_dr_mode != 0) {
        crate::platform::ferrisma_assert_fail(
            b"use_filter_intra || is_dr_mode\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1406 as u32,
            (::core::mem::transmute::<[u8; 53], [core::ffi::c_char; 53]>(
                *b"highbd_build_directional_and_filter_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let base: i32 = 128 << bit_depth - 8;
    aom_memset16(
        left_data.0.as_mut_ptr() as *mut core::ffi::c_void,
        base + 1,
        NUM_INTRA_NEIGHBOUR_PIXELS as usize,
    );
    aom_memset16(
        above_data.0.as_mut_ptr() as *mut core::ffi::c_void,
        base - 1,
        NUM_INTRA_NEIGHBOUR_PIXELS as usize,
    );
    if is_dr_mode != 0 {
        if p_angle <= 90 {
            need_above = 1;
            need_left = 0;
            need_above_left = 1;
        } else if p_angle < 180 {
            need_above = 1;
            need_left = 1;
            need_above_left = 1;
        } else {
            need_above = 0;
            need_left = 1;
            need_above_left = 1;
        }
    }
    if use_filter_intra != 0 {
        need_above_left = 1;
        need_above = need_above_left;
        need_left = need_above;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(n_top_px >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"n_top_px >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1432 as u32,
            (::core::mem::transmute::<[u8; 53], [core::ffi::c_char; 53]>(
                *b"highbd_build_directional_and_filter_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(n_topright_px >= -1) {
        crate::platform::ferrisma_assert_fail(
            b"n_topright_px >= -1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1433 as u32,
            (::core::mem::transmute::<[u8; 53], [core::ffi::c_char; 53]>(
                *b"highbd_build_directional_and_filter_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(n_left_px >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"n_left_px >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1434 as u32,
            (::core::mem::transmute::<[u8; 53], [core::ffi::c_char; 53]>(
                *b"highbd_build_directional_and_filter_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(n_bottomleft_px >= -1) {
        crate::platform::ferrisma_assert_fail(
            b"n_bottomleft_px >= -1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1435 as u32,
            (::core::mem::transmute::<[u8; 53], [core::ffi::c_char; 53]>(
                *b"highbd_build_directional_and_filter_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if need_above == 0 && n_left_px == 0 || need_left == 0 && n_top_px == 0 {
        let mut val: i32 = 0;
        if need_left != 0 {
            val = if n_top_px > 0 {
                *above_ref.offset(0) as i32
            } else {
                base + 1
            };
        } else {
            val = if n_left_px > 0 {
                *left_ref.offset(0) as i32
            } else {
                base - 1
            };
        }
        i = 0;
        while i < txhpx {
            aom_memset16(dst as *mut core::ffi::c_void, val, txwpx as usize);
            dst = dst.offset(dst_stride as isize);
            i += 1;
        }
        return;
    }
    if need_left != 0 {
        let num_left_pixels_needed: i32 = txhpx + (if n_bottomleft_px >= 0 { txwpx } else { 0 });
        i = 0;
        if n_left_px > 0 {
            while i < n_left_px {
                *left_col.offset(i as isize) = *left_ref.offset((i * ref_stride) as isize);
                i += 1;
            }
            if n_bottomleft_px > 0 {
                if cfg!(debug_assertions) as i32 != 0 && !(i == txhpx) {
                    crate::platform::ferrisma_assert_fail(
                        b"i == txhpx\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1459 as u32,
                        (::core::mem::transmute::<[u8; 53], [core::ffi::c_char; 53]>(
                            *b"highbd_build_directional_and_filter_intra_predictors\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                while i < txhpx + n_bottomleft_px {
                    *left_col.offset(i as isize) = *left_ref.offset((i * ref_stride) as isize);
                    i += 1;
                }
            }
            if i < num_left_pixels_needed {
                aom_memset16(
                    &raw mut *left_col.offset(i as isize) as *mut u16 as *mut core::ffi::c_void,
                    *left_col.offset((i - 1) as isize) as i32,
                    (num_left_pixels_needed - i) as usize,
                );
            }
        } else if n_top_px > 0 {
            aom_memset16(
                left_col as *mut core::ffi::c_void,
                *above_ref.offset(0) as i32,
                num_left_pixels_needed as usize,
            );
        }
    }
    if need_above != 0 {
        let num_top_pixels_needed: i32 = txwpx + (if n_topright_px >= 0 { txhpx } else { 0 });
        if n_top_px > 0 {
            memcpy(
                above_row as *mut core::ffi::c_void,
                above_ref as *const core::ffi::c_void,
                (n_top_px as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
            );
            i = n_top_px;
            if n_topright_px > 0 {
                if cfg!(debug_assertions) as i32 != 0 && !(n_top_px == txwpx) {
                    crate::platform::ferrisma_assert_fail(
                        b"n_top_px == txwpx\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1477 as u32,
                        (::core::mem::transmute::<[u8; 53], [core::ffi::c_char; 53]>(
                            *b"highbd_build_directional_and_filter_intra_predictors\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                memcpy(
                    above_row.offset(txwpx as isize) as *mut core::ffi::c_void,
                    above_ref.offset(txwpx as isize) as *const core::ffi::c_void,
                    (n_topright_px as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
                );
                i += n_topright_px;
            }
            if i < num_top_pixels_needed {
                aom_memset16(
                    &raw mut *above_row.offset(i as isize) as *mut u16 as *mut core::ffi::c_void,
                    *above_row.offset((i - 1) as isize) as i32,
                    (num_top_pixels_needed - i) as usize,
                );
            }
        } else if n_left_px > 0 {
            aom_memset16(
                above_row as *mut core::ffi::c_void,
                *left_ref.offset(0) as i32,
                num_top_pixels_needed as usize,
            );
        }
    }
    if need_above_left != 0 {
        if n_top_px > 0 && n_left_px > 0 {
            *above_row.offset(-1 as isize) = *above_ref.offset(-1 as isize);
        } else if n_top_px > 0 {
            *above_row.offset(-1 as isize) = *above_ref.offset(0);
        } else if n_left_px > 0 {
            *above_row.offset(-1 as isize) = *left_ref.offset(0);
        } else {
            *above_row.offset(-1 as isize) = base as u16;
        }
        *left_col.offset(-1 as isize) = *above_row.offset(-1 as isize);
    }
    if use_filter_intra != 0 {
        highbd_filter_intra_predictor(
            dst,
            dst_stride as isize,
            tx_size,
            above_row,
            left_col,
            filter_intra_mode as i32,
            bit_depth,
        );
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && is_dr_mode == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_dr_mode\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1509 as u32,
            (::core::mem::transmute::<[u8; 53], [core::ffi::c_char; 53]>(
                *b"highbd_build_directional_and_filter_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut upsample_above: i32 = 0;
    let mut upsample_left: i32 = 0;
    if disable_edge_filter == 0 {
        let need_right: i32 = (p_angle < 90) as i32;
        let need_bottom: i32 = (p_angle > 180) as i32;
        if p_angle != 90 && p_angle != 180 {
            if cfg!(debug_assertions) as i32 != 0 && need_above_left == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"need_above_left\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1516 as u32,
                    (::core::mem::transmute::<[u8; 53], [core::ffi::c_char; 53]>(
                        *b"highbd_build_directional_and_filter_intra_predictors\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let ab_le: i32 = 1;
            if need_above != 0 && need_left != 0 && txwpx + txhpx >= 24 {
                highbd_filter_intra_edge_corner(above_row, left_col);
            }
            if need_above != 0 && n_top_px > 0 {
                let strength: i32 =
                    intra_edge_filter_strength(txwpx, txhpx, p_angle - 90, intra_edge_filter_type)
                        as i32;
                let n_px: i32 = n_top_px + ab_le + (if need_right != 0 { txhpx } else { 0 });
                av1_highbd_filter_intra_edge.expect("non-null function pointer")(
                    above_row.offset(-(ab_le as isize)),
                    n_px,
                    strength,
                );
            }
            if need_left != 0 && n_left_px > 0 {
                let strength_0: i32 =
                    intra_edge_filter_strength(txhpx, txwpx, p_angle - 180, intra_edge_filter_type)
                        as i32;
                let n_px_0: i32 = n_left_px + ab_le + (if need_bottom != 0 { txwpx } else { 0 });
                av1_highbd_filter_intra_edge.expect("non-null function pointer")(
                    left_col.offset(-(ab_le as isize)),
                    n_px_0,
                    strength_0,
                );
            }
        }
        upsample_above =
            av1_use_intra_edge_upsample(txwpx, txhpx, p_angle - 90, intra_edge_filter_type);
        if need_above != 0 && upsample_above != 0 {
            let n_px_1: i32 = txwpx + (if need_right != 0 { txhpx } else { 0 });
            av1_highbd_upsample_intra_edge.expect("non-null function pointer")(
                above_row, n_px_1, bit_depth,
            );
        }
        upsample_left =
            av1_use_intra_edge_upsample(txhpx, txwpx, p_angle - 180, intra_edge_filter_type);
        if need_left != 0 && upsample_left != 0 {
            let n_px_2: i32 = txhpx + (if need_bottom != 0 { txwpx } else { 0 });
            av1_highbd_upsample_intra_edge.expect("non-null function pointer")(
                left_col, n_px_2, bit_depth,
            );
        }
    }
    highbd_dr_predictor(
        dst,
        dst_stride as isize,
        tx_size,
        above_row,
        left_col,
        upsample_above,
        upsample_left,
        p_angle,
        bit_depth,
    );
}
unsafe extern "C-unwind" fn highbd_build_non_directional_intra_predictors(
    ref8: *const u8,
    ref_stride: i32,
    dst8: *mut u8,
    dst_stride: i32,
    mode: PREDICTION_MODE,
    tx_size: TX_SIZE,
    n_top_px: i32,
    n_left_px: i32,
    bit_depth: i32,
) {
    let mut i: i32 = 0;
    let mut dst: *mut u16 = ((dst8 as usize) << 1) as *mut u16;
    let ref_0: *const u16 = ((ref8 as usize) << 1) as *mut u16;
    let txwpx: i32 = tx_size_wide[tx_size as usize];
    let txhpx: i32 = tx_size_high[tx_size as usize];
    let need_left: i32 = extend_modes[mode as usize] as i32 & NEED_LEFT as i32;
    let need_above: i32 = extend_modes[mode as usize] as i32 & NEED_ABOVE as i32;
    let need_above_left: i32 = extend_modes[mode as usize] as i32 & NEED_ABOVELEFT as i32;
    let above_ref: *const u16 = ref_0.offset(-(ref_stride as isize));
    let left_ref: *const u16 = ref_0.offset(-(1 as isize));
    let base: i32 = 128 << bit_depth - 8;
    if cfg!(debug_assertions) as i32 != 0 && !(n_top_px >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"n_top_px >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1570 as u32,
            (::core::mem::transmute::<[u8; 46], [core::ffi::c_char; 46]>(
                *b"highbd_build_non_directional_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(n_left_px >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"n_left_px >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1571 as u32,
            (::core::mem::transmute::<[u8; 46], [core::ffi::c_char; 46]>(
                *b"highbd_build_non_directional_intra_predictors\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(mode as i32 == DC_PRED as i32
            || mode as i32 == SMOOTH_PRED as i32
            || mode as i32 == SMOOTH_V_PRED as i32
            || mode as i32 == SMOOTH_H_PRED as i32
            || mode as i32 == PAETH_PRED as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mode == DC_PRED || mode == SMOOTH_PRED || mode == SMOOTH_V_PRED || mode == SMOOTH_H_PRED || mode == PAETH_PRED\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                as *const core::ffi::c_char,
            1573 as u32,
            (::core::mem::transmute::<
                [u8; 46],
                [core::ffi::c_char; 46],
            >(*b"highbd_build_non_directional_intra_predictors\0"))
                .as_ptr(),
        );
    } else {
    };
    if need_above == 0 && n_left_px == 0 || need_left == 0 && n_top_px == 0 {
        let mut val: i32 = 0;
        if need_left != 0 {
            val = if n_top_px > 0 {
                *above_ref.offset(0) as i32
            } else {
                base + 1
            };
        } else {
            val = if n_left_px > 0 {
                *left_ref.offset(0) as i32
            } else {
                base - 1
            };
        }
        i = 0;
        while i < txhpx {
            aom_memset16(dst as *mut core::ffi::c_void, val, txwpx as usize);
            dst = dst.offset(dst_stride as isize);
            i += 1;
        }
        return;
    }
    let mut left_data: crate::platform::Aligned16<[u16; 160]> =
        crate::platform::Aligned16([0; 160]);
    let mut above_data: crate::platform::Aligned16<[u16; 160]> =
        crate::platform::Aligned16([0; 160]);
    let above_row: *mut u16 = above_data.0.as_mut_ptr().offset(16);
    let left_col: *mut u16 = left_data.0.as_mut_ptr().offset(16);
    if need_left != 0 {
        aom_memset16(
            left_data.0.as_mut_ptr() as *mut core::ffi::c_void,
            base + 1,
            NUM_INTRA_NEIGHBOUR_PIXELS as usize,
        );
        if n_left_px > 0 {
            i = 0;
            while i < n_left_px {
                *left_col.offset(i as isize) = *left_ref.offset((i * ref_stride) as isize);
                i += 1;
            }
            if i < txhpx {
                aom_memset16(
                    &raw mut *left_col.offset(i as isize) as *mut u16 as *mut core::ffi::c_void,
                    *left_col.offset((i - 1) as isize) as i32,
                    (txhpx - i) as usize,
                );
            }
        } else if n_top_px > 0 {
            aom_memset16(
                left_col as *mut core::ffi::c_void,
                *above_ref.offset(0) as i32,
                txhpx as usize,
            );
        }
    }
    if need_above != 0 {
        aom_memset16(
            above_data.0.as_mut_ptr() as *mut core::ffi::c_void,
            base - 1,
            NUM_INTRA_NEIGHBOUR_PIXELS as usize,
        );
        if n_top_px > 0 {
            memcpy(
                above_row as *mut core::ffi::c_void,
                above_ref as *const core::ffi::c_void,
                (n_top_px as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
            );
            i = n_top_px;
            if i < txwpx {
                aom_memset16(
                    &raw mut *above_row.offset(i as isize) as *mut u16 as *mut core::ffi::c_void,
                    *above_row.offset((i - 1) as isize) as i32,
                    (txwpx - i) as usize,
                );
            }
        } else if n_left_px > 0 {
            aom_memset16(
                above_row as *mut core::ffi::c_void,
                *left_ref.offset(0) as i32,
                txwpx as usize,
            );
        }
    }
    if need_above_left != 0 {
        if n_top_px > 0 && n_left_px > 0 {
            *above_row.offset(-1 as isize) = *above_ref.offset(-1 as isize);
        } else if n_top_px > 0 {
            *above_row.offset(-1 as isize) = *above_ref.offset(0);
        } else if n_left_px > 0 {
            *above_row.offset(-1 as isize) = *left_ref.offset(0);
        } else {
            *above_row.offset(-1 as isize) = base as u16;
        }
        *left_col.offset(-1 as isize) = *above_row.offset(-1 as isize);
    }
    if mode as i32 == DC_PRED as i32 {
        (dc_pred_high[(n_left_px > 0) as i32 as usize][(n_top_px > 0) as i32 as usize]
            [tx_size as usize])
            .expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            above_row,
            left_col,
            bit_depth,
        );
    } else {
        (pred_high[mode as usize][tx_size as usize]).expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            above_row,
            left_col,
            bit_depth,
        );
    };
}
#[inline]
unsafe extern "C-unwind" fn scale_chroma_bsize(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> BLOCK_SIZE {
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_x >= 0 && subsampling_x < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_x >= 0 && subsampling_x < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1639 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"scale_chroma_bsize\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_y >= 0 && subsampling_y < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_y >= 0 && subsampling_y < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1640 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"scale_chroma_bsize\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut bs: BLOCK_SIZE = bsize;
    match bsize as i32 {
        0 => {
            if subsampling_x == 1 && subsampling_y == 1 {
                bs = BLOCK_8X8;
            } else if subsampling_x == 1 {
                bs = BLOCK_8X4;
            } else if subsampling_y == 1 {
                bs = BLOCK_4X8;
            }
        }
        1 => {
            if subsampling_x == 1 && subsampling_y == 1 {
                bs = BLOCK_8X8;
            } else if subsampling_x == 1 {
                bs = BLOCK_8X8;
            } else if subsampling_y == 1 {
                bs = BLOCK_4X8;
            }
        }
        2 => {
            if subsampling_x == 1 && subsampling_y == 1 {
                bs = BLOCK_8X8;
            } else if subsampling_x == 1 {
                bs = BLOCK_8X4;
            } else if subsampling_y == 1 {
                bs = BLOCK_8X8;
            }
        }
        16 => {
            if subsampling_x == 1 && subsampling_y == 1 {
                bs = BLOCK_8X16;
            } else if subsampling_x == 1 {
                bs = BLOCK_8X16;
            } else if subsampling_y == 1 {
                bs = BLOCK_4X16;
            }
        }
        17 => {
            if subsampling_x == 1 && subsampling_y == 1 {
                bs = BLOCK_16X8;
            } else if subsampling_x == 1 {
                bs = BLOCK_16X4;
            } else if subsampling_y == 1 {
                bs = BLOCK_16X8;
            }
        }
        _ => {}
    }
    return bs;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_predict_intra_block"
)]
pub unsafe extern "C-unwind" fn av1_predict_intra_block(
    xd: *const MACROBLOCKD,
    sb_size: BLOCK_SIZE,
    enable_intra_edge_filter: i32,
    wpx: i32,
    hpx: i32,
    tx_size: TX_SIZE,
    mode: PREDICTION_MODE,
    angle_delta: i32,
    use_palette: i32,
    filter_intra_mode: FILTER_INTRA_MODE,
    ref_0: *const u8,
    ref_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    col_off: i32,
    row_off: i32,
    plane: i32,
) {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let txwpx: i32 = tx_size_wide[tx_size as usize];
    let txhpx: i32 = tx_size_high[tx_size as usize];
    let x: i32 = col_off << MI_SIZE_LOG2;
    let y: i32 = row_off << MI_SIZE_LOG2;
    let is_hbd: i32 = is_cur_buf_hbd(xd) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !((mode as i32) < INTRA_MODES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mode < INTRA_MODES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconintra.c\0" as *const u8 as *const core::ffi::c_char,
            1703 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_predict_intra_block\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if use_palette != 0 {
        let mut r: i32 = 0;
        let mut c: i32 = 0;
        let map: *const u8 = ((*xd).plane[(plane != 0) as i32 as usize].color_index_map)
            .offset((*xd).color_index_map_offset[(plane != 0) as i32 as usize] as i32 as isize);
        let palette: *const u16 = ((*mbmi).palette_mode_info.palette_colors)
            .as_ptr()
            .offset((plane * PALETTE_MAX_SIZE) as isize);
        if is_hbd != 0 {
            let dst16: *mut u16 = ((dst as usize) << 1) as *mut u16;
            r = 0;
            while r < txhpx {
                c = 0;
                while c < txwpx {
                    *dst16.offset((r * dst_stride + c) as isize) =
                        *palette.offset(*map.offset(((r + y) * wpx + c + x) as isize) as isize);
                    c += 1;
                }
                r += 1;
            }
        } else {
            r = 0;
            while r < txhpx {
                c = 0;
                while c < txwpx {
                    *dst.offset((r * dst_stride + c) as isize) = *palette
                        .offset(*map.offset(((r + y) * wpx + c + x) as isize) as isize)
                        as u8;
                    c += 1;
                }
                r += 1;
            }
        }
        return;
    }
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    let ss_x: i32 = (*pd).subsampling_x;
    let ss_y: i32 = (*pd).subsampling_y;
    let have_top: i32 = (row_off != 0
        || (if ss_y != 0 {
            (*xd).chroma_up_available as i32
        } else {
            (*xd).up_available as i32
        }) != 0) as i32;
    let have_left: i32 = (col_off != 0
        || (if ss_x != 0 {
            (*xd).chroma_left_available as i32
        } else {
            (*xd).left_available as i32
        }) != 0) as i32;
    let xr: i32 = ((*xd).mb_to_right_edge >> 3 + ss_x) + wpx - x - txwpx;
    let yd: i32 = ((*xd).mb_to_bottom_edge >> 3 + ss_y) + hpx - y - txhpx;
    let use_filter_intra: i32 = (filter_intra_mode as i32 != FILTER_INTRA_MODES as i32) as i32;
    let is_dr_mode: i32 = av1_is_directional_mode(mode) as i32;
    let n_top_px: i32 = if have_top != 0 {
        if txwpx < xr + txwpx {
            txwpx
        } else {
            xr + txwpx
        }
    } else {
        0
    };
    let n_left_px: i32 = if have_left != 0 {
        if txhpx < yd + txhpx {
            txhpx
        } else {
            yd + txhpx
        }
    } else {
        0
    };
    if use_filter_intra == 0 && is_dr_mode == 0 {
        if is_hbd != 0 {
            highbd_build_non_directional_intra_predictors(
                ref_0,
                ref_stride,
                dst,
                dst_stride,
                mode,
                tx_size,
                n_top_px,
                n_left_px,
                (*xd).bd,
            );
            return;
        }
        build_non_directional_intra_predictors(
            ref_0, ref_stride, dst, dst_stride, mode, tx_size, n_top_px, n_left_px,
        );
        return;
    }
    let txw: i32 = tx_size_wide_unit[tx_size as usize];
    let txh: i32 = tx_size_high_unit[tx_size as usize];
    let mi_row: i32 = -(*xd).mb_to_top_edge >> 3 + MI_SIZE_LOG2;
    let mi_col: i32 = -(*xd).mb_to_left_edge >> 3 + MI_SIZE_LOG2;
    let right_available: i32 = (mi_col + (col_off + txw << ss_x) < (*xd).tile.mi_col_end) as i32;
    let bottom_available: i32 =
        (yd > 0 && mi_row + (row_off + txh << ss_y) < (*xd).tile.mi_row_end) as i32;
    let partition: PARTITION_TYPE = (*mbmi).partition;
    let mut bsize: BLOCK_SIZE = (*mbmi).bsize;
    if ss_x != 0 || ss_y != 0 {
        bsize = scale_chroma_bsize(bsize, ss_x, ss_y);
    }
    let mut p_angle: i32 = 0;
    let mut need_top_right: i32 = extend_modes[mode as usize] as i32 & NEED_ABOVERIGHT as i32;
    let mut need_bottom_left: i32 = extend_modes[mode as usize] as i32 & NEED_BOTTOMLEFT as i32;
    if use_filter_intra != 0 {
        need_top_right = 0;
        need_bottom_left = 0;
    }
    if is_dr_mode != 0 {
        p_angle = mode_to_angle_map[mode as usize] as i32 + angle_delta;
        need_top_right = (p_angle < 90) as i32;
        need_bottom_left = (p_angle > 180) as i32;
    }
    let have_top_right: i32 = if need_top_right != 0 {
        has_top_right(
            sb_size,
            bsize,
            mi_row,
            mi_col,
            have_top,
            right_available,
            partition,
            tx_size,
            row_off,
            col_off,
            ss_x,
            ss_y,
        ) as i32
    } else {
        -1
    };
    let have_bottom_left: i32 = if need_bottom_left != 0 {
        has_bottom_left(
            sb_size,
            bsize,
            mi_row,
            mi_col,
            bottom_available,
            have_left,
            partition,
            tx_size,
            row_off,
            col_off,
            ss_x,
            ss_y,
        ) as i32
    } else {
        -1
    };
    let disable_edge_filter: i32 = (enable_intra_edge_filter == 0) as i32;
    let intra_edge_filter_type: i32 = get_intra_edge_filter_type(xd, plane) as i32;
    let n_topright_px: i32 = if have_top_right > 0 {
        if txwpx < xr {
            txwpx
        } else {
            xr
        }
    } else {
        have_top_right
    };
    let n_bottomleft_px: i32 = if have_bottom_left > 0 {
        if txhpx < yd {
            txhpx
        } else {
            yd
        }
    } else {
        have_bottom_left
    };
    if is_hbd != 0 {
        highbd_build_directional_and_filter_intra_predictors(
            ref_0,
            ref_stride,
            dst,
            dst_stride,
            mode,
            p_angle,
            filter_intra_mode,
            tx_size,
            disable_edge_filter,
            n_top_px,
            n_topright_px,
            n_left_px,
            n_bottomleft_px,
            intra_edge_filter_type,
            (*xd).bd,
        );
        return;
    }
    build_directional_and_filter_intra_predictors(
        ref_0,
        ref_stride,
        dst,
        dst_stride,
        mode,
        p_angle,
        filter_intra_mode,
        tx_size,
        disable_edge_filter,
        n_top_px,
        n_topright_px,
        n_left_px,
        n_bottomleft_px,
        intra_edge_filter_type,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_predict_intra_block_facade"
)]
pub unsafe extern "C-unwind" fn av1_predict_intra_block_facade(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    plane: i32,
    blk_col: i32,
    blk_row: i32,
    tx_size: TX_SIZE,
) {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let dst_stride: i32 = (*pd).dst.stride;
    let dst: *mut u8 = &raw mut *((*pd).dst.buf)
        .offset((blk_row * dst_stride + blk_col << MI_SIZE_LOG2) as isize)
        as *mut u8;
    let mode: PREDICTION_MODE = (if plane == AOM_PLANE_Y {
        (*mbmi).mode as i32
    } else {
        get_uv_mode((*mbmi).uv_mode) as i32
    }) as PREDICTION_MODE;
    let use_palette: i32 =
        ((*mbmi).palette_mode_info.palette_size[(plane != 0) as i32 as usize] as i32 > 0) as i32;
    let filter_intra_mode: FILTER_INTRA_MODE =
        (if plane == AOM_PLANE_Y && (*mbmi).filter_intra_mode_info.use_filter_intra as i32 != 0 {
            (*mbmi).filter_intra_mode_info.filter_intra_mode as i32
        } else {
            FILTER_INTRA_MODES as i32
        }) as FILTER_INTRA_MODE;
    let angle_delta: i32 =
        (*mbmi).angle_delta[(plane != AOM_PLANE_Y) as i32 as usize] as i32 * ANGLE_STEP;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    if plane != AOM_PLANE_Y && (*mbmi).uv_mode as i32 == UV_CFL_PRED as i32 {
        #[cfg(debug_assertions)]
        {
            if cfg!(debug_assertions) as i32 != 0 && is_cfl_allowed(xd) == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"is_cfl_allowed(xd)\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1856 as u32,
                    (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                        *b"av1_predict_intra_block_facade\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let plane_bsize: BLOCK_SIZE =
                get_plane_block_size((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y)
                    as BLOCK_SIZE;
            if cfg!(debug_assertions) as i32 != 0
                && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1860 as u32,
                    (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                        *b"av1_predict_intra_block_facade\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if (*xd).lossless[(*mbmi).segment_id() as usize] == 0 {
                if cfg!(debug_assertions) as i32 != 0 && !(blk_col == 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"blk_col == 0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1862 as u32,
                        (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                            *b"av1_predict_intra_block_facade\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if cfg!(debug_assertions) as i32 != 0 && !(blk_row == 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"blk_row == 0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1863 as u32,
                        (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                            *b"av1_predict_intra_block_facade\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if cfg!(debug_assertions) as i32 != 0
                    && !(block_size_wide[plane_bsize as usize] as i32
                        == tx_size_wide[tx_size as usize])
                {
                    crate::platform::ferrisma_assert_fail(
                        b"block_size_wide[plane_bsize] == tx_size_wide[tx_size]\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1864 as u32,
                        (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                            *b"av1_predict_intra_block_facade\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if cfg!(debug_assertions) as i32 != 0
                    && !(block_size_high[plane_bsize as usize] as i32
                        == tx_size_high[tx_size as usize])
                {
                    crate::platform::ferrisma_assert_fail(
                        b"block_size_high[plane_bsize] == tx_size_high[tx_size]\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/reconintra.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1865 as u32,
                        (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                            *b"av1_predict_intra_block_facade\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
        let cfl: *mut CFL_CTX = &raw mut (*xd).cfl;
        let pred_plane: CFL_PRED_TYPE = get_cfl_pred_type(plane);
        if !(*cfl).dc_pred_is_cached[pred_plane as usize] {
            av1_predict_intra_block(
                xd,
                (*seq_params).sb_size,
                (*seq_params).enable_intra_edge_filter as i32,
                (*pd).width as i32,
                (*pd).height as i32,
                tx_size,
                mode,
                angle_delta,
                use_palette,
                filter_intra_mode,
                dst,
                dst_stride,
                dst,
                dst_stride,
                blk_col,
                blk_row,
                plane,
            );
            if (*cfl).use_dc_pred_cache {
                cfl_store_dc_pred(xd, dst, pred_plane, tx_size_wide[tx_size as usize]);
                (*cfl).dc_pred_is_cached[pred_plane as usize] = 1 != 0;
            }
        } else {
            cfl_load_dc_pred(xd, dst, dst_stride, tx_size, pred_plane);
        }
        av1_cfl_predict_block(xd, dst, dst_stride, tx_size, plane);
        return;
    }
    av1_predict_intra_block(
        xd,
        (*seq_params).sb_size,
        (*seq_params).enable_intra_edge_filter as i32,
        (*pd).width as i32,
        (*pd).height as i32,
        tx_size,
        mode,
        angle_delta,
        use_palette,
        filter_intra_mode,
        dst,
        dst_stride,
        dst,
        dst_stride,
        blk_col,
        blk_row,
        plane,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_init_intra_predictors"
)]
pub unsafe extern "C-unwind" fn av1_init_intra_predictors() {
    aom_once(Some(init_intra_predictors_internal));
}
