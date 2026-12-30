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

// Ported from upstream/aom/av1/common/reconintra.c and reconintra.h.

use ::core::mem::MaybeUninit;
use std::sync::OnceLock;

use crate::aom_dsp::aom_dsp_rtcd::aom_dsp_rtcd;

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
#[cfg(debug_assertions)]
use crate::av1::common::blockd::get_plane_block_size;
use crate::av1::common::blockd::{get_uv_mode, is_cur_buf_hbd};
#[cfg(debug_assertions)]
use crate::av1::common::cfl::is_cfl_allowed;
use crate::av1::common::cfl::{
    av1_cfl_predict_block, cfl_load_dc_pred, cfl_store_dc_pred, get_cfl_pred_type,
};
use crate::av1::common::common_data::tx_size_wide;
#[cfg(debug_assertions)]
use crate::av1::common::common_data::{block_size_high, block_size_wide, tx_size_high};
use crate::platform::{c_assert, Aligned16};
use crate::types::*;

pub type intra_high_pred_fn =
    Option<unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32) -> ()>;
pub type intra_pred_fn =
    Option<unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8) -> ()>;

pub const NEED_BOTTOMLEFT: u32 = 32;
pub const NEED_ABOVELEFT: u32 = 16;
pub const NEED_ABOVE: u32 = 4;
pub const NEED_LEFT: u32 = 2;
pub const NEED_ABOVERIGHT: u32 = 8;
pub const INTRA_EDGE_TAPS: i32 = 5;
pub const NUM_INTRA_NEIGHBOUR_PIXELS: i32 = MAX_TX_SIZE * 2 + 32;

pub static av1_filter_intra_taps: Aligned16<[[[i8; 8]; 8]; 5]> = Aligned16([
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

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::aom_dsp::aom_dsp_common::{clip_pixel, clip_pixel_highbd};
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high, mi_size_high_log2, mi_size_wide,
        mi_size_wide_log2, tx_size_high, tx_size_high_unit, tx_size_wide, tx_size_wide_unit,
    };
    use crate::platform::c_assert;
    use crate::types::*;

    use super::{
        av1_filter_intra_taps, INTRA_EDGE_TAPS, NEED_ABOVE, NEED_ABOVELEFT, NEED_ABOVERIGHT,
        NEED_BOTTOMLEFT, NEED_LEFT,
    };

    pub(super) const EDGE_OFFSET: usize = 16;
    pub(super) const NEIGHBOR_BUF_LEN: usize = 160;

    pub(super) trait ReconPixel: Copy + Default {
        fn to_i32(self) -> i32;
        fn from_i32(v: i32) -> Self;
        fn from_u16(v: u16) -> Self;
        fn clip(v: i32, bd: i32) -> Self;
        fn default_corner(bd: i32) -> Self;
    }

    impl ReconPixel for u8 {
        #[inline]
        fn to_i32(self) -> i32 {
            i32::from(self)
        }

        #[inline]
        fn from_i32(v: i32) -> Self {
            v as u8
        }

        #[inline]
        fn from_u16(v: u16) -> Self {
            v as u8
        }

        #[inline]
        fn clip(v: i32, _bd: i32) -> Self {
            clip_pixel(v)
        }

        #[inline]
        fn default_corner(_bd: i32) -> Self {
            128
        }
    }

    impl ReconPixel for u16 {
        #[inline]
        fn to_i32(self) -> i32 {
            i32::from(self)
        }

        #[inline]
        fn from_i32(v: i32) -> Self {
            v as u16
        }

        #[inline]
        fn from_u16(v: u16) -> Self {
            v
        }

        #[inline]
        fn clip(v: i32, bd: i32) -> Self {
            clip_pixel_highbd(v, bd)
        }

        #[inline]
        fn default_corner(bd: i32) -> Self {
            (128 << (bd - 8)) as u16
        }
    }

    pub(super) static MODE_TO_ANGLE_MAP: [u8; 13] =
        [0, 90, 180, 45, 135, 113, 157, 203, 67, 0, 0, 0, 0];

    static DR_INTRA_DERIVATIVE: [i16; 90] = [
        0, 0, 0, 1023, 0, 0, 547, 0, 0, 372, 0, 0, 0, 0, 273, 0, 0, 215, 0, 0, 178, 0, 0, 151, 0,
        0, 132, 0, 0, 116, 0, 0, 102, 0, 0, 0, 90, 0, 0, 80, 0, 0, 71, 0, 0, 64, 0, 0, 57, 0, 0,
        51, 0, 0, 45, 0, 0, 0, 40, 0, 0, 35, 0, 0, 31, 0, 0, 27, 0, 0, 23, 0, 0, 19, 0, 0, 15, 0,
        0, 0, 0, 11, 0, 0, 7, 0, 0, 3, 0, 0,
    ];

    pub(super) static EXTEND_MODES: [u8; 13] = [
        (NEED_ABOVE | NEED_LEFT) as u8,
        NEED_ABOVE as u8,
        NEED_LEFT as u8,
        (NEED_ABOVE | NEED_ABOVERIGHT) as u8,
        (NEED_LEFT | NEED_ABOVE | NEED_ABOVELEFT) as u8,
        (NEED_LEFT | NEED_ABOVE | NEED_ABOVELEFT) as u8,
        (NEED_LEFT | NEED_ABOVE | NEED_ABOVELEFT) as u8,
        (NEED_LEFT | NEED_BOTTOMLEFT) as u8,
        (NEED_ABOVE | NEED_ABOVERIGHT) as u8,
        (NEED_LEFT | NEED_ABOVE) as u8,
        (NEED_LEFT | NEED_ABOVE) as u8,
        (NEED_LEFT | NEED_ABOVE) as u8,
        (NEED_LEFT | NEED_ABOVE | NEED_ABOVELEFT) as u8,
    ];

    static has_tr_4x4: [u8; 128] = [
        255, 255, 255, 255, 85, 85, 85, 85, 119, 119, 119, 119, 85, 85, 85, 85, 127, 127, 127, 127,
        85, 85, 85, 85, 119, 119, 119, 119, 85, 85, 85, 85, 255, 127, 255, 127, 85, 85, 85, 85,
        119, 119, 119, 119, 85, 85, 85, 85, 127, 127, 127, 127, 85, 85, 85, 85, 119, 119, 119, 119,
        85, 85, 85, 85, 255, 255, 255, 127, 85, 85, 85, 85, 119, 119, 119, 119, 85, 85, 85, 85,
        127, 127, 127, 127, 85, 85, 85, 85, 119, 119, 119, 119, 85, 85, 85, 85, 255, 127, 255, 127,
        85, 85, 85, 85, 119, 119, 119, 119, 85, 85, 85, 85, 127, 127, 127, 127, 85, 85, 85, 85,
        119, 119, 119, 119, 85, 85, 85, 85,
    ];
    static has_tr_4x8: [u8; 64] = [
        255, 255, 255, 255, 119, 119, 119, 119, 127, 127, 127, 127, 119, 119, 119, 119, 255, 127,
        255, 127, 119, 119, 119, 119, 127, 127, 127, 127, 119, 119, 119, 119, 255, 255, 255, 127,
        119, 119, 119, 119, 127, 127, 127, 127, 119, 119, 119, 119, 255, 127, 255, 127, 119, 119,
        119, 119, 127, 127, 127, 127, 119, 119, 119, 119,
    ];
    static has_tr_8x4: [u8; 64] = [
        255, 255, 0, 0, 85, 85, 0, 0, 119, 119, 0, 0, 85, 85, 0, 0, 127, 127, 0, 0, 85, 85, 0, 0,
        119, 119, 0, 0, 85, 85, 0, 0, 255, 127, 0, 0, 85, 85, 0, 0, 119, 119, 0, 0, 85, 85, 0, 0,
        127, 127, 0, 0, 85, 85, 0, 0, 119, 119, 0, 0, 85, 85, 0, 0,
    ];
    static has_tr_8x8: [u8; 32] = [
        255, 255, 85, 85, 119, 119, 85, 85, 127, 127, 85, 85, 119, 119, 85, 85, 255, 127, 85, 85,
        119, 119, 85, 85, 127, 127, 85, 85, 119, 119, 85, 85,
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
        255, 255, 255, 255, 127, 127, 127, 127, 255, 127, 255, 127, 127, 127, 127, 127, 255, 255,
        255, 127, 127, 127, 127, 127, 255, 127, 255, 127, 127, 127, 127, 127,
    ];
    static has_tr_16x4: [u8; 32] = [
        255, 0, 0, 0, 85, 0, 0, 0, 119, 0, 0, 0, 85, 0, 0, 0, 127, 0, 0, 0, 85, 0, 0, 0, 119, 0, 0,
        0, 85, 0, 0, 0,
    ];
    static has_tr_8x32: [u8; 8] = [255, 255, 127, 127, 255, 127, 127, 127];
    static has_tr_32x8: [u8; 8] = [15, 0, 5, 0, 7, 0, 5, 0];
    static has_tr_16x64: [u8; 2] = [255, 127];
    static has_tr_64x16: [u8; 2] = [3, 1];
    static has_tr_tables: [&[u8]; 22] = [
        &has_tr_4x4,
        &has_tr_4x8,
        &has_tr_8x4,
        &has_tr_8x8,
        &has_tr_8x16,
        &has_tr_16x8,
        &has_tr_16x16,
        &has_tr_16x32,
        &has_tr_32x16,
        &has_tr_32x32,
        &has_tr_32x64,
        &has_tr_64x32,
        &has_tr_64x64,
        &has_tr_64x128,
        &has_tr_128x64,
        &has_tr_128x128,
        &has_tr_4x16,
        &has_tr_16x4,
        &has_tr_8x32,
        &has_tr_32x8,
        &has_tr_16x64,
        &has_tr_64x16,
    ];

    static has_tr_vert_8x8: [u8; 32] = [
        255, 255, 0, 0, 119, 119, 0, 0, 127, 127, 0, 0, 119, 119, 0, 0, 255, 127, 0, 0, 119, 119,
        0, 0, 127, 127, 0, 0, 119, 119, 0, 0,
    ];
    static has_tr_vert_16x16: [u8; 8] = [255, 0, 119, 0, 127, 0, 119, 0];
    static has_tr_vert_32x32: [u8; 2] = [15, 7];
    static has_tr_vert_64x64: [u8; 1] = [3];
    static has_tr_vert_tables: [Option<&[u8]>; 16] = [
        None,
        Some(&has_tr_4x8),
        None,
        Some(&has_tr_vert_8x8),
        Some(&has_tr_8x16),
        None,
        Some(&has_tr_vert_16x16),
        Some(&has_tr_16x32),
        None,
        Some(&has_tr_vert_32x32),
        Some(&has_tr_32x64),
        None,
        Some(&has_tr_vert_64x64),
        Some(&has_tr_64x128),
        None,
        Some(&has_tr_128x128),
    ];

    static has_bl_4x4: [u8; 128] = [
        84, 85, 85, 85, 16, 17, 17, 17, 84, 85, 85, 85, 0, 1, 1, 1, 84, 85, 85, 85, 16, 17, 17, 17,
        84, 85, 85, 85, 0, 0, 1, 0, 84, 85, 85, 85, 16, 17, 17, 17, 84, 85, 85, 85, 0, 1, 1, 1, 84,
        85, 85, 85, 16, 17, 17, 17, 84, 85, 85, 85, 0, 0, 0, 0, 84, 85, 85, 85, 16, 17, 17, 17, 84,
        85, 85, 85, 0, 1, 1, 1, 84, 85, 85, 85, 16, 17, 17, 17, 84, 85, 85, 85, 0, 0, 1, 0, 84, 85,
        85, 85, 16, 17, 17, 17, 84, 85, 85, 85, 0, 1, 1, 1, 84, 85, 85, 85, 16, 17, 17, 17, 84, 85,
        85, 85, 0, 0, 0, 0,
    ];
    static has_bl_4x8: [u8; 64] = [
        16, 17, 17, 17, 0, 1, 1, 1, 16, 17, 17, 17, 0, 0, 1, 0, 16, 17, 17, 17, 0, 1, 1, 1, 16, 17,
        17, 17, 0, 0, 0, 0, 16, 17, 17, 17, 0, 1, 1, 1, 16, 17, 17, 17, 0, 0, 1, 0, 16, 17, 17, 17,
        0, 1, 1, 1, 16, 17, 17, 17, 0, 0, 0, 0,
    ];
    static has_bl_8x4: [u8; 64] = [
        254, 255, 84, 85, 254, 255, 16, 17, 254, 255, 84, 85, 254, 255, 0, 1, 254, 255, 84, 85,
        254, 255, 16, 17, 254, 255, 84, 85, 254, 255, 0, 0, 254, 255, 84, 85, 254, 255, 16, 17,
        254, 255, 84, 85, 254, 255, 0, 1, 254, 255, 84, 85, 254, 255, 16, 17, 254, 255, 84, 85,
        254, 255, 0, 0,
    ];
    static has_bl_8x8: [u8; 32] = [
        84, 85, 16, 17, 84, 85, 0, 1, 84, 85, 16, 17, 84, 85, 0, 0, 84, 85, 16, 17, 84, 85, 0, 1,
        84, 85, 16, 17, 84, 85, 0, 0,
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
        0, 1, 1, 1, 0, 0, 1, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 1, 0, 0, 1, 1, 1, 0, 0,
        0, 0,
    ];
    static has_bl_16x4: [u8; 32] = [
        254, 254, 254, 84, 254, 254, 254, 16, 254, 254, 254, 84, 254, 254, 254, 0, 254, 254, 254,
        84, 254, 254, 254, 16, 254, 254, 254, 84, 254, 254, 254, 0,
    ];
    static has_bl_8x32: [u8; 8] = [0, 1, 0, 0, 0, 1, 0, 0];
    static has_bl_32x8: [u8; 8] = [238, 78, 238, 14, 238, 78, 238, 14];
    static has_bl_16x64: [u8; 2] = [0, 0];
    static has_bl_64x16: [u8; 2] = [42, 42];
    static has_bl_tables: [&[u8]; 22] = [
        &has_bl_4x4,
        &has_bl_4x8,
        &has_bl_8x4,
        &has_bl_8x8,
        &has_bl_8x16,
        &has_bl_16x8,
        &has_bl_16x16,
        &has_bl_16x32,
        &has_bl_32x16,
        &has_bl_32x32,
        &has_bl_32x64,
        &has_bl_64x32,
        &has_bl_64x64,
        &has_bl_64x128,
        &has_bl_128x64,
        &has_bl_128x128,
        &has_bl_4x16,
        &has_bl_16x4,
        &has_bl_8x32,
        &has_bl_32x8,
        &has_bl_16x64,
        &has_bl_64x16,
    ];

    static has_bl_vert_8x8: [u8; 32] = [
        254, 255, 16, 17, 254, 255, 0, 1, 254, 255, 16, 17, 254, 255, 0, 0, 254, 255, 16, 17, 254,
        255, 0, 1, 254, 255, 16, 17, 254, 255, 0, 0,
    ];
    static has_bl_vert_16x16: [u8; 8] = [254, 16, 254, 0, 254, 16, 254, 0];
    static has_bl_vert_32x32: [u8; 2] = [14, 14];
    static has_bl_vert_64x64: [u8; 1] = [2];
    static has_bl_vert_tables: [Option<&[u8]>; 16] = [
        None,
        Some(&has_bl_4x8),
        None,
        Some(&has_bl_vert_8x8),
        Some(&has_bl_8x16),
        None,
        Some(&has_bl_vert_16x16),
        Some(&has_bl_16x32),
        None,
        Some(&has_bl_vert_32x32),
        Some(&has_bl_32x64),
        None,
        Some(&has_bl_vert_64x64),
        Some(&has_bl_64x128),
        None,
        Some(&has_bl_128x128),
    ];

    #[inline]
    pub(super) fn is_directional_mode(mode: PREDICTION_MODE) -> bool {
        (V_PRED..=D67_PRED).contains(&u32::from(mode))
    }

    #[inline]
    pub(super) fn get_dx(angle: i32) -> i32 {
        if angle > 0 && angle < 90 {
            i32::from(DR_INTRA_DERIVATIVE[angle as usize])
        } else if angle > 90 && angle < 180 {
            i32::from(DR_INTRA_DERIVATIVE[(180 - angle) as usize])
        } else {
            1
        }
    }

    #[inline]
    pub(super) fn get_dy(angle: i32) -> i32 {
        if angle > 90 && angle < 180 {
            i32::from(DR_INTRA_DERIVATIVE[(angle - 90) as usize])
        } else if angle > 180 && angle < 270 {
            i32::from(DR_INTRA_DERIVATIVE[(270 - angle) as usize])
        } else {
            1
        }
    }

    #[inline]
    pub(super) fn use_intra_edge_upsample(bs0: i32, bs1: i32, delta: i32, filter_type: i32) -> i32 {
        let d = delta.wrapping_abs();
        let blk_wh = bs0 + bs1;
        if d == 0 || d >= 40 {
            return 0;
        }
        i32::from(if filter_type != 0 {
            blk_wh <= 8
        } else {
            blk_wh <= 16
        })
    }

    fn get_has_tr_table(partition: PARTITION_TYPE, bsize: BLOCK_SIZE) -> &'static [u8] {
        if u32::from(partition) == PARTITION_VERT_A || u32::from(partition) == PARTITION_VERT_B {
            c_assert!(
                (bsize as i32) < BLOCK_SIZES as i32,
                c"bsize < BLOCK_SIZES",
                c"upstream/aom/av1/common/reconintra.c",
                187,
                c"get_has_tr_table"
            );
            has_tr_vert_tables[bsize as usize].expect("non-null has_tr_vert_table")
        } else {
            has_tr_tables[bsize as usize]
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn has_top_right(
        sb_size: BLOCK_SIZE,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        top_available: bool,
        right_available: bool,
        partition: PARTITION_TYPE,
        txsz: TX_SIZE,
        row_off: i32,
        col_off: i32,
        ss_x: i32,
        ss_y: i32,
    ) -> i32 {
        if !top_available || !right_available {
            return 0;
        }
        let bw_unit = i32::from(mi_size_wide[bsize as usize]);
        let plane_bw_unit = (bw_unit >> ss_x).max(1);
        let top_right_count_unit = tx_size_wide_unit[txsz as usize];
        if row_off > 0 {
            if block_size_wide[bsize as usize] > block_size_wide[BLOCK_64X64 as usize] {
                if row_off == (i32::from(mi_size_high[BLOCK_64X64 as usize]) >> ss_y)
                    && col_off + top_right_count_unit
                        == (i32::from(mi_size_wide[BLOCK_64X64 as usize]) >> ss_x)
                {
                    return 1;
                }
                let plane_bw_unit_64 = i32::from(mi_size_wide[BLOCK_64X64 as usize]) >> ss_x;
                let col_off_64 = col_off % plane_bw_unit_64;
                return i32::from(col_off_64 + top_right_count_unit < plane_bw_unit_64);
            }
            return i32::from(col_off + top_right_count_unit < plane_bw_unit);
        }
        if col_off + top_right_count_unit < plane_bw_unit {
            return 1;
        }
        let bw_in_mi_log2 = i32::from(mi_size_wide_log2[bsize as usize]);
        let bh_in_mi_log2 = i32::from(mi_size_high_log2[bsize as usize]);
        let sb_mi_size = i32::from(mi_size_high[sb_size as usize]);
        let blk_row_in_sb = (mi_row & (sb_mi_size - 1)) >> bh_in_mi_log2;
        let blk_col_in_sb = (mi_col & (sb_mi_size - 1)) >> bw_in_mi_log2;
        if blk_row_in_sb == 0 {
            return 1;
        }
        if ((blk_col_in_sb + 1) << bw_in_mi_log2) >= sb_mi_size {
            return 0;
        }
        let this_blk_index = (blk_row_in_sb << (MAX_MIB_SIZE_LOG2 - bw_in_mi_log2)) + blk_col_in_sb;
        let idx1 = (this_blk_index / 8) as usize;
        let idx2 = this_blk_index % 8;
        let has_tr_table = get_has_tr_table(partition, bsize);
        (i32::from(has_tr_table[idx1]) >> idx2) & 1
    }

    fn get_has_bl_table(partition: PARTITION_TYPE, bsize: BLOCK_SIZE) -> &'static [u8] {
        if u32::from(partition) == PARTITION_VERT_A || u32::from(partition) == PARTITION_VERT_B {
            c_assert!(
                (bsize as i32) < BLOCK_SIZES as i32,
                c"bsize < BLOCK_SIZES",
                c"upstream/aom/av1/common/reconintra.c",
                372,
                c"get_has_bl_table"
            );
            has_bl_vert_tables[bsize as usize].expect("non-null has_bl_vert_table")
        } else {
            has_bl_tables[bsize as usize]
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn has_bottom_left(
        sb_size: BLOCK_SIZE,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        bottom_available: bool,
        left_available: bool,
        partition: PARTITION_TYPE,
        txsz: TX_SIZE,
        row_off: i32,
        col_off: i32,
        ss_x: i32,
        ss_y: i32,
    ) -> i32 {
        if !bottom_available || !left_available {
            return 0;
        }
        if block_size_wide[bsize as usize] > block_size_wide[BLOCK_64X64 as usize] && col_off > 0 {
            let plane_bw_unit_64 = i32::from(mi_size_wide[BLOCK_64X64 as usize]) >> ss_x;
            let col_off_64 = col_off % plane_bw_unit_64;
            if col_off_64 == 0 {
                let plane_bh_unit_64 = i32::from(mi_size_high[BLOCK_64X64 as usize]) >> ss_y;
                let row_off_64 = row_off % plane_bh_unit_64;
                let plane_bh_unit =
                    (i32::from(mi_size_high[bsize as usize]) >> ss_y).min(plane_bh_unit_64);
                return i32::from(row_off_64 + tx_size_high_unit[txsz as usize] < plane_bh_unit);
            }
        }
        if col_off > 0 {
            return 0;
        }
        let bh_unit = i32::from(mi_size_high[bsize as usize]);
        let plane_bh_unit = (bh_unit >> ss_y).max(1);
        let bottom_left_count_unit = tx_size_high_unit[txsz as usize];
        if row_off + bottom_left_count_unit < plane_bh_unit {
            return 1;
        }
        let bw_in_mi_log2 = i32::from(mi_size_wide_log2[bsize as usize]);
        let bh_in_mi_log2 = i32::from(mi_size_high_log2[bsize as usize]);
        let sb_mi_size = i32::from(mi_size_high[sb_size as usize]);
        let blk_row_in_sb = (mi_row & (sb_mi_size - 1)) >> bh_in_mi_log2;
        let blk_col_in_sb = (mi_col & (sb_mi_size - 1)) >> bw_in_mi_log2;
        if blk_col_in_sb == 0 {
            let blk_start_row_off = (blk_row_in_sb << bh_in_mi_log2) >> ss_y;
            let row_off_in_sb = blk_start_row_off + row_off;
            let sb_height_unit = sb_mi_size >> ss_y;
            return i32::from(row_off_in_sb + bottom_left_count_unit < sb_height_unit);
        }
        if ((blk_row_in_sb + 1) << bh_in_mi_log2) >= sb_mi_size {
            return 0;
        }
        let this_blk_index = (blk_row_in_sb << (MAX_MIB_SIZE_LOG2 - bw_in_mi_log2)) + blk_col_in_sb;
        let idx1 = (this_blk_index / 8) as usize;
        let idx2 = this_blk_index % 8;
        let has_bl_table = get_has_bl_table(partition, bsize);
        (i32::from(has_bl_table[idx1]) >> idx2) & 1
    }

    #[inline]
    pub(super) fn dr_prediction_z1_row<T: ReconPixel>(
        dst_row: &mut [MaybeUninit<T>],
        above: &[T],
        x: i32,
        max_base_x: i32,
        frac_bits: i32,
        base_inc: i32,
        upsample_above: i32,
    ) -> bool {
        let mut base = x >> frac_bits;
        if base >= max_base_x {
            dst_row.fill(MaybeUninit::new(above[max_base_x as usize]));
            return true;
        }
        let shift = ((x << upsample_above) & 0x3f) >> 1;
        let max_val = above[max_base_x as usize];
        for d in dst_row.iter_mut() {
            if base < max_base_x {
                let b = base as usize;
                let val = above[b].to_i32() * (32 - shift) + above[b + 1].to_i32() * shift;
                d.write(T::from_i32((val + 16) >> 5));
            } else {
                d.write(max_val);
            }
            base += base_inc;
        }
        false
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn dr_prediction_z2_row<T: ReconPixel>(
        dst_row: &mut [MaybeUninit<T>],
        r: i32,
        above_ext: &[T],
        left_ext: &[T],
        upsample_above: i32,
        upsample_left: i32,
        dx: i32,
        dy: i32,
    ) {
        let min_base_x = -(1 << upsample_above);
        let min_base_y = -(1 << upsample_left);
        let frac_bits_x = 6 - upsample_above;
        let frac_bits_y = 6 - upsample_left;
        let y_row = r + 1;
        let x_offset = y_row * dx;
        for (c, d) in dst_row.iter_mut().enumerate() {
            let c_i32 = c as i32;
            let x = (c_i32 << 6) - x_offset;
            let base_x = x >> frac_bits_x;
            let val = if base_x >= min_base_x {
                let shift = ((x << upsample_above) & 0x3f) >> 1;
                let idx = (base_x - min_base_x) as usize;
                let v =
                    above_ext[idx].to_i32() * (32 - shift) + above_ext[idx + 1].to_i32() * shift;
                (v + 16) >> 5
            } else {
                let y = (r << 6) - (c_i32 + 1) * dy;
                let base_y = y >> frac_bits_y;
                c_assert!(
                    base_y >= min_base_y,
                    c"base_y >= min_base_y",
                    c"upstream/aom/av1/common/reconintra.c",
                    597,
                    c"av1_dr_prediction_z2_c"
                );
                let shift = ((y << upsample_left) & 0x3f) >> 1;
                let idx = (base_y - min_base_y) as usize;
                let v = left_ext[idx].to_i32() * (32 - shift) + left_ext[idx + 1].to_i32() * shift;
                (v + 16) >> 5
            };
            d.write(T::from_i32(val));
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn dr_prediction_z3_row<T: ReconPixel>(
        dst_row: &mut [MaybeUninit<T>],
        r: i32,
        left: &[T],
        max_base_y: i32,
        frac_bits: i32,
        base_inc: i32,
        upsample_left: i32,
        dy: i32,
    ) {
        let r_base_off = r * base_inc;
        let max_val = left[max_base_y as usize];
        let mut y = dy;
        for d in dst_row.iter_mut() {
            let base = (y >> frac_bits) + r_base_off;
            if base < max_base_y {
                let shift = ((y << upsample_left) & 0x3f) >> 1;
                let b = base as usize;
                let val = left[b].to_i32() * (32 - shift) + left[b + 1].to_i32() * shift;
                d.write(T::from_i32((val + 16) >> 5));
            } else {
                d.write(max_val);
            }
            y += dy;
        }
    }

    pub(super) fn filter_intra_compute<T: ReconPixel>(
        bw: usize,
        bh: usize,
        above_ext: &[T],
        left: &[T],
        mode: usize,
        bd: i32,
    ) -> [[T; 33]; 33] {
        c_assert!(
            bw <= 32 && bh <= 32,
            c"bw <= 32 && bh <= 32",
            c"upstream/aom/av1/common/reconintra.c",
            868,
            c"av1_filter_intra_predictor_c"
        );
        let mut buffer = [[T::default(); 33]; 33];
        for r in 0..bh {
            buffer[r + 1][0] = left[r];
        }
        buffer[0][..=bw].copy_from_slice(&above_ext[..=bw]);
        let taps = &av1_filter_intra_taps.0[mode];
        let mut r = 1usize;
        while r < bh + 1 {
            let mut c = 1usize;
            while c < bw + 1 {
                let p0 = buffer[r - 1][c - 1].to_i32();
                let p1 = buffer[r - 1][c].to_i32();
                let p2 = buffer[r - 1][c + 1].to_i32();
                let p3 = buffer[r - 1][c + 2].to_i32();
                let p4 = buffer[r - 1][c + 3].to_i32();
                let p5 = buffer[r][c - 1].to_i32();
                let p6 = buffer[r + 1][c - 1].to_i32();
                for (k, tap) in taps.iter().enumerate() {
                    let r_offset = k >> 2;
                    let c_offset = k & 0x3;
                    let pr = i32::from(tap[0]) * p0
                        + i32::from(tap[1]) * p1
                        + i32::from(tap[2]) * p2
                        + i32::from(tap[3]) * p3
                        + i32::from(tap[4]) * p4
                        + i32::from(tap[5]) * p5
                        + i32::from(tap[6]) * p6;
                    buffer[r + r_offset][c + c_offset] = T::clip((pr + 8) >> 4, bd);
                }
                c += 4;
            }
            r += 2;
        }
        buffer
    }

    #[inline]
    pub(super) fn is_smooth(mbmi: &MB_MODE_INFO, plane: i32) -> bool {
        if plane == 0 {
            matches!(
                u32::from(mbmi.mode),
                SMOOTH_PRED | SMOOTH_V_PRED | SMOOTH_H_PRED
            )
        } else {
            let is_inter = mbmi.use_intrabc() != 0 || i32::from(mbmi.ref_frame[0]) > INTRA_FRAME;
            if is_inter {
                return false;
            }
            matches!(
                u32::from(mbmi.uv_mode),
                UV_SMOOTH_PRED | UV_SMOOTH_V_PRED | UV_SMOOTH_H_PRED
            )
        }
    }

    #[inline]
    pub(super) fn get_intra_edge_filter_type(
        above: Option<&MB_MODE_INFO>,
        left: Option<&MB_MODE_INFO>,
        plane: i32,
    ) -> i32 {
        i32::from(
            above.is_some_and(|m| is_smooth(m, plane)) || left.is_some_and(|m| is_smooth(m, plane)),
        )
    }

    pub(super) fn intra_edge_filter_strength(
        bs0: i32,
        bs1: i32,
        delta: i32,
        filter_type: i32,
    ) -> i32 {
        let d = delta.wrapping_abs();
        let mut strength = 0;
        let blk_wh = bs0 + bs1;
        if filter_type == 0 {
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
        strength
    }

    pub(super) fn filter_intra_edge<T: ReconPixel>(p: &mut [T], strength: i32) {
        if strength == 0 {
            return;
        }
        const KERNEL: [[i32; 5]; 3] = [[0, 4, 8, 4, 0], [0, 5, 6, 5, 0], [2, 4, 4, 4, 2]];
        let filt = (strength - 1) as usize;
        let sz = p.len();
        let mut edge = [T::default(); 129];
        edge[..sz].copy_from_slice(p);
        let max_idx = (sz as i32) - 1;
        for (i, dst) in p.iter_mut().enumerate().skip(1) {
            let mut s = 0;
            for j in 0..INTRA_EDGE_TAPS {
                let k = (i as i32 - 2 + j).clamp(0, max_idx) as usize;
                s += edge[k].to_i32() * KERNEL[filt][j as usize];
            }
            *dst = T::from_i32((s + 8) >> 4);
        }
    }

    #[inline]
    pub(super) fn filter_intra_edge_corner<T: ReconPixel>(
        above_data: &mut [T; NEIGHBOR_BUF_LEN],
        left_data: &mut [T; NEIGHBOR_BUF_LEN],
    ) {
        let s = (left_data[EDGE_OFFSET].to_i32() * 5
            + above_data[EDGE_OFFSET - 1].to_i32() * 6
            + above_data[EDGE_OFFSET].to_i32() * 5
            + 8)
            >> 4;
        let v = T::from_i32(s);
        above_data[EDGE_OFFSET - 1] = v;
        left_data[EDGE_OFFSET - 1] = v;
    }

    pub(super) fn upsample_intra_edge_from_buf<T: ReconPixel>(
        in_buf: &[T; 19],
        out: &mut [MaybeUninit<T>],
        sz: usize,
        bd: i32,
    ) {
        // `out[0]` corresponds to `p[-2]`; `out[2 * i + 1]` to `p[2 * i - 1]`; `out[2 * i + 2]` to `p[2 * i]`.
        out[0].write(in_buf[0]);
        for i in 0..sz {
            let s = -in_buf[i].to_i32() + 9 * in_buf[i + 1].to_i32() + 9 * in_buf[i + 2].to_i32()
                - in_buf[i + 3].to_i32();
            out[2 * i + 1].write(T::clip((s + 8) >> 4, bd));
            out[2 * i + 2].write(in_buf[i + 2]);
        }
    }

    #[inline]
    pub(super) fn fill_neighbor_needs(
        mode: PREDICTION_MODE,
        is_dr_mode: bool,
        p_angle: i32,
        use_filter_intra: bool,
    ) -> (bool, bool, bool) {
        let ext = u32::from(EXTEND_MODES[mode as usize]);
        let mut need_left = (ext & NEED_LEFT) != 0;
        let mut need_above = (ext & NEED_ABOVE) != 0;
        let mut need_above_left = (ext & NEED_ABOVELEFT) != 0;
        if is_dr_mode {
            if p_angle <= 90 {
                need_above = true;
                need_left = false;
                need_above_left = true;
            } else if p_angle < 180 {
                need_above = true;
                need_left = true;
                need_above_left = true;
            } else {
                need_above = false;
                need_left = true;
                need_above_left = true;
            }
        }
        if use_filter_intra {
            need_above = true;
            need_left = true;
            need_above_left = true;
        }
        (need_above, need_left, need_above_left)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn finalize_neighbor_buffers<T: ReconPixel>(
        above_data: &mut [T; NEIGHBOR_BUF_LEN],
        left_data: &mut [T; NEIGHBOR_BUF_LEN],
        above_src: &[T],
        above_first: Option<T>,
        left_first: Option<T>,
        above_left: Option<T>,
        txwpx: i32,
        txhpx: i32,
        n_top_px: i32,
        n_topright_px: i32,
        n_left_px: i32,
        n_bottomleft_px: i32,
        need_above: bool,
        need_left: bool,
        need_above_left: bool,
        bd: i32,
    ) {
        if need_left {
            let num_left_needed = (txhpx + if n_bottomleft_px >= 0 { txwpx } else { 0 }) as usize;
            if n_left_px > 0 {
                let filled = (n_left_px + n_bottomleft_px.max(0)) as usize;
                if filled < num_left_needed {
                    let last = left_data[EDGE_OFFSET + filled - 1];
                    left_data[EDGE_OFFSET + filled..EDGE_OFFSET + num_left_needed].fill(last);
                }
            } else if let Some(top0) = above_first {
                left_data[EDGE_OFFSET..EDGE_OFFSET + num_left_needed].fill(top0);
            }
        }
        if need_above {
            let num_top_needed = (txwpx + if n_topright_px >= 0 { txhpx } else { 0 }) as usize;
            if n_top_px > 0 {
                let top_len = n_top_px as usize;
                above_data[EDGE_OFFSET..EDGE_OFFSET + top_len]
                    .copy_from_slice(&above_src[..top_len]);
                let mut filled = top_len;
                if n_topright_px > 0 {
                    c_assert!(
                        n_top_px == txwpx,
                        c"n_top_px == txwpx",
                        c"upstream/aom/av1/common/reconintra.c",
                        1174,
                        c"build_directional_and_filter_intra_predictors"
                    );
                    let tr_len = n_topright_px as usize;
                    let txw = txwpx as usize;
                    above_data[EDGE_OFFSET + txw..EDGE_OFFSET + txw + tr_len]
                        .copy_from_slice(&above_src[txw..txw + tr_len]);
                    filled += tr_len;
                }
                if filled < num_top_needed {
                    let last = above_data[EDGE_OFFSET + filled - 1];
                    above_data[EDGE_OFFSET + filled..EDGE_OFFSET + num_top_needed].fill(last);
                }
            } else if let Some(left0) = left_first {
                above_data[EDGE_OFFSET..EDGE_OFFSET + num_top_needed].fill(left0);
            }
        }
        if need_above_left {
            let corner = if n_top_px > 0 && n_left_px > 0 {
                above_left.unwrap_or_else(|| T::default_corner(bd))
            } else if let Some(top0) = above_first {
                top0
            } else if let Some(left0) = left_first {
                left0
            } else {
                T::default_corner(bd)
            };
            above_data[EDGE_OFFSET - 1] = corner;
            left_data[EDGE_OFFSET - 1] = corner;
        }
    }

    #[inline]
    pub(super) fn scale_chroma_bsize(
        bsize: BLOCK_SIZE,
        subsampling_x: i32,
        subsampling_y: i32,
    ) -> BLOCK_SIZE {
        c_assert!(
            (0..2).contains(&subsampling_x),
            c"subsampling_x >= 0 && subsampling_x < 2",
            c"upstream/aom/av1/common/reconintra.c",
            1639,
            c"scale_chroma_bsize"
        );
        c_assert!(
            (0..2).contains(&subsampling_y),
            c"subsampling_y >= 0 && subsampling_y < 2",
            c"upstream/aom/av1/common/reconintra.c",
            1640,
            c"scale_chroma_bsize"
        );
        match bsize {
            BLOCK_4X4 => match (subsampling_x, subsampling_y) {
                (1, 1) => BLOCK_8X8,
                (1, _) => BLOCK_8X4,
                (_, 1) => BLOCK_4X8,
                _ => bsize,
            },
            BLOCK_4X8 => match (subsampling_x, subsampling_y) {
                (1, _) => BLOCK_8X8,
                (_, 1) => BLOCK_4X8,
                _ => bsize,
            },
            BLOCK_8X4 => match (subsampling_x, subsampling_y) {
                (1, 1) => BLOCK_8X8,
                (1, _) => BLOCK_8X4,
                (_, 1) => BLOCK_8X8,
                _ => bsize,
            },
            BLOCK_4X16 => match (subsampling_x, subsampling_y) {
                (1, _) => BLOCK_8X16,
                (_, 1) => BLOCK_4X16,
                _ => bsize,
            },
            BLOCK_16X4 => match (subsampling_x, subsampling_y) {
                (1, 1) => BLOCK_16X8,
                (1, _) => BLOCK_16X4,
                (_, 1) => BLOCK_16X8,
                _ => bsize,
            },
            _ => bsize,
        }
    }

    #[inline]
    pub(super) fn predict_palette_row<T: ReconPixel>(
        dst_row: &mut [MaybeUninit<T>],
        map_row: &[u8],
        palette: &[u16],
    ) {
        for (d, &idx) in dst_row.iter_mut().zip(map_row) {
            d.write(T::from_u16(palette[usize::from(idx)]));
        }
    }

    #[inline]
    pub(super) fn allow_intrabc(
        frame_type: FRAME_TYPE,
        allow_screen_content_tools: bool,
        allow_intrabc: bool,
    ) -> i32 {
        let intra_only =
            u32::from(frame_type) == KEY_FRAME || u32::from(frame_type) == INTRA_ONLY_FRAME;
        i32::from(intra_only && allow_screen_content_tools && allow_intrabc)
    }

    #[inline]
    pub(super) fn filter_intra_allowed_bsize(enable_filter_intra: u8, bs: BLOCK_SIZE) -> i32 {
        if enable_filter_intra == 0 || bs == BLOCK_INVALID {
            return 0;
        }
        i32::from(
            i32::from(block_size_wide[bs as usize]) <= 32
                && i32::from(block_size_high[bs as usize]) <= 32,
        )
    }

    #[inline]
    pub(super) fn filter_intra_allowed(enable_filter_intra: u8, mbmi: &MB_MODE_INFO) -> i32 {
        i32::from(
            u32::from(mbmi.mode) == DC_PRED
                && mbmi.palette_mode_info.palette_size[0] == 0
                && filter_intra_allowed_bsize(enable_filter_intra, mbmi.bsize) != 0,
        )
    }

    #[inline]
    pub(super) fn use_angle_delta(bsize: BLOCK_SIZE) -> i32 {
        i32::from((bsize as i32) >= (BLOCK_8X8 as i32))
    }

    #[inline]
    pub(super) fn tx_dims(tx_size: TX_SIZE) -> (i32, i32) {
        (
            tx_size_wide[tx_size as usize],
            tx_size_high[tx_size as usize],
        )
    }

    pub(super) struct EdgeFilterPlan {
        pub filter_corner: bool,
        pub above_filter: Option<(i32, i32)>,
        pub left_filter: Option<(i32, i32)>,
        pub upsample_above_n_px: Option<i32>,
        pub upsample_left_n_px: Option<i32>,
        pub upsample_above: i32,
        pub upsample_left: i32,
        pub dx: i32,
        pub dy: i32,
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_edge_filter_plan(
        txwpx: i32,
        txhpx: i32,
        p_angle: i32,
        disable_edge_filter: i32,
        n_top_px: i32,
        n_left_px: i32,
        need_above: bool,
        need_left: bool,
        need_above_left: bool,
        intra_edge_filter_type: i32,
    ) -> EdgeFilterPlan {
        c_assert!(
            p_angle > 0 && p_angle < 270,
            c"angle > 0 && angle < 270",
            c"upstream/aom/av1/common/reconintra.c",
            647,
            c"dr_predictor"
        );
        let mut filter_corner = false;
        let mut above_filter = None;
        let mut left_filter = None;
        let mut upsample_above_n_px = None;
        let mut upsample_left_n_px = None;
        let mut upsample_above = 0;
        let mut upsample_left = 0;
        if disable_edge_filter == 0 {
            let need_right = p_angle < 90;
            let need_bottom = p_angle > 180;
            if p_angle != 90 && p_angle != 180 {
                c_assert!(
                    need_above_left,
                    c"need_above_left",
                    c"upstream/aom/av1/common/reconintra.c",
                    1211,
                    c"build_directional_and_filter_intra_predictors"
                );
                let ab_le = 1;
                if need_above && need_left && txwpx + txhpx >= 24 {
                    filter_corner = true;
                }
                if need_above && n_top_px > 0 {
                    let strength = intra_edge_filter_strength(
                        txwpx,
                        txhpx,
                        p_angle - 90,
                        intra_edge_filter_type,
                    );
                    let n_px = n_top_px + ab_le + if need_right { txhpx } else { 0 };
                    above_filter = Some((n_px, strength));
                }
                if need_left && n_left_px > 0 {
                    let strength = intra_edge_filter_strength(
                        txhpx,
                        txwpx,
                        p_angle - 180,
                        intra_edge_filter_type,
                    );
                    let n_px = n_left_px + ab_le + if need_bottom { txwpx } else { 0 };
                    left_filter = Some((n_px, strength));
                }
            }
            upsample_above =
                use_intra_edge_upsample(txwpx, txhpx, p_angle - 90, intra_edge_filter_type);
            if need_above && upsample_above != 0 {
                upsample_above_n_px = Some(txwpx + if need_right { txhpx } else { 0 });
            }
            upsample_left =
                use_intra_edge_upsample(txhpx, txwpx, p_angle - 180, intra_edge_filter_type);
            if need_left && upsample_left != 0 {
                upsample_left_n_px = Some(txhpx + if need_bottom { txwpx } else { 0 });
            }
        }
        EdgeFilterPlan {
            filter_corner,
            above_filter,
            left_filter,
            upsample_above_n_px,
            upsample_left_n_px,
            upsample_above,
            upsample_left,
            dx: get_dx(p_angle),
            dy: get_dy(p_angle),
        }
    }

    pub(super) enum IntraBlockPlan {
        NonDirectional {
            n_top_px: i32,
            n_left_px: i32,
        },
        DirectionalOrFilter {
            p_angle: i32,
            disable_edge_filter: i32,
            n_top_px: i32,
            n_topright_px: i32,
            n_left_px: i32,
            n_bottomleft_px: i32,
            intra_edge_filter_type: i32,
        },
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn plan_intra_block(
        xd: &MACROBLOCKD,
        mbmi: &MB_MODE_INFO,
        above_mbmi: Option<&MB_MODE_INFO>,
        left_mbmi: Option<&MB_MODE_INFO>,
        sb_size: BLOCK_SIZE,
        enable_intra_edge_filter: i32,
        wpx: i32,
        hpx: i32,
        tx_size: TX_SIZE,
        mode: PREDICTION_MODE,
        angle_delta: i32,
        filter_intra_mode: FILTER_INTRA_MODE,
        col_off: i32,
        row_off: i32,
        plane: i32,
    ) -> IntraBlockPlan {
        let (txwpx, txhpx) = tx_dims(tx_size);
        let x = col_off << MI_SIZE_LOG2;
        let y = row_off << MI_SIZE_LOG2;
        let pd = &xd.plane[plane as usize];
        let ss_x = pd.subsampling_x;
        let ss_y = pd.subsampling_y;
        let have_top = row_off != 0
            || if ss_y != 0 {
                xd.chroma_up_available
            } else {
                xd.up_available
            };
        let have_left = col_off != 0
            || if ss_x != 0 {
                xd.chroma_left_available
            } else {
                xd.left_available
            };
        let xr = (xd.mb_to_right_edge >> (3 + ss_x)) + wpx - x - txwpx;
        let yd = (xd.mb_to_bottom_edge >> (3 + ss_y)) + hpx - y - txhpx;
        let use_filter_intra = u32::from(filter_intra_mode) != FILTER_INTRA_MODES;
        let is_dr_mode = is_directional_mode(mode);
        let n_top_px = if have_top { txwpx.min(xr + txwpx) } else { 0 };
        let n_left_px = if have_left { txhpx.min(yd + txhpx) } else { 0 };
        if !use_filter_intra && !is_dr_mode {
            return IntraBlockPlan::NonDirectional {
                n_top_px,
                n_left_px,
            };
        }
        let txw = tx_size_wide_unit[tx_size as usize];
        let txh = tx_size_high_unit[tx_size as usize];
        let mi_row = -xd.mb_to_top_edge >> (3 + MI_SIZE_LOG2);
        let mi_col = -xd.mb_to_left_edge >> (3 + MI_SIZE_LOG2);
        let right_available = mi_col + ((col_off + txw) << ss_x) < xd.tile.mi_col_end;
        let bottom_available = yd > 0 && mi_row + ((row_off + txh) << ss_y) < xd.tile.mi_row_end;
        let partition = mbmi.partition;
        let mut bsize = mbmi.bsize;
        if ss_x != 0 || ss_y != 0 {
            bsize = scale_chroma_bsize(bsize, ss_x, ss_y);
        }
        let ext = u32::from(EXTEND_MODES[mode as usize]);
        let mut p_angle = 0;
        let mut need_top_right = (ext & NEED_ABOVERIGHT) != 0;
        let mut need_bottom_left = (ext & NEED_BOTTOMLEFT) != 0;
        if use_filter_intra {
            need_top_right = false;
            need_bottom_left = false;
        }
        if is_dr_mode {
            p_angle = i32::from(MODE_TO_ANGLE_MAP[mode as usize]) + angle_delta;
            need_top_right = p_angle < 90;
            need_bottom_left = p_angle > 180;
        }
        let have_top_right = if need_top_right {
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
            )
        } else {
            -1
        };
        let have_bottom_left = if need_bottom_left {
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
            )
        } else {
            -1
        };
        let disable_edge_filter = i32::from(enable_intra_edge_filter == 0);
        let intra_edge_filter_type = get_intra_edge_filter_type(above_mbmi, left_mbmi, plane);
        let n_topright_px = if have_top_right > 0 {
            txwpx.min(xr)
        } else {
            have_top_right
        };
        let n_bottomleft_px = if have_bottom_left > 0 {
            txhpx.min(yd)
        } else {
            have_bottom_left
        };
        IntraBlockPlan::DirectionalOrFilter {
            p_angle,
            disable_edge_filter,
            n_top_px,
            n_topright_px,
            n_left_px,
            n_bottomleft_px,
            intra_edge_filter_type,
        }
    }

    pub(super) fn validate_directional_inputs(
        mode: PREDICTION_MODE,
        p_angle: i32,
        filter_intra_mode: FILTER_INTRA_MODE,
        n_top_px: i32,
        n_topright_px: i32,
        n_left_px: i32,
        n_bottomleft_px: i32,
    ) -> (bool, bool, bool, bool) {
        let is_dr_mode = is_directional_mode(mode);
        let use_filter_intra = u32::from(filter_intra_mode) != FILTER_INTRA_MODES;
        c_assert!(
            use_filter_intra || is_dr_mode,
            c"use_filter_intra || is_dr_mode",
            c"upstream/aom/av1/common/reconintra.c",
            1103,
            c"build_directional_and_filter_intra_predictors"
        );
        c_assert!(
            n_top_px >= 0,
            c"n_top_px >= 0",
            c"upstream/aom/av1/common/reconintra.c",
            1129,
            c"build_directional_and_filter_intra_predictors"
        );
        c_assert!(
            n_topright_px >= -1,
            c"n_topright_px >= -1",
            c"upstream/aom/av1/common/reconintra.c",
            1130,
            c"build_directional_and_filter_intra_predictors"
        );
        c_assert!(
            n_left_px >= 0,
            c"n_left_px >= 0",
            c"upstream/aom/av1/common/reconintra.c",
            1131,
            c"build_directional_and_filter_intra_predictors"
        );
        c_assert!(
            n_bottomleft_px >= -1,
            c"n_bottomleft_px >= -1",
            c"upstream/aom/av1/common/reconintra.c",
            1132,
            c"build_directional_and_filter_intra_predictors"
        );
        let (need_above, need_left, need_above_left) =
            fill_neighbor_needs(mode, is_dr_mode, p_angle, use_filter_intra);
        (use_filter_intra, need_above, need_left, need_above_left)
    }

    pub(super) fn validate_non_directional_inputs(
        mode: PREDICTION_MODE,
        n_top_px: i32,
        n_left_px: i32,
    ) -> (bool, bool, bool) {
        c_assert!(
            n_top_px >= 0,
            c"n_top_px >= 0",
            c"upstream/aom/av1/common/reconintra.c",
            1259,
            c"build_non_directional_intra_predictors"
        );
        c_assert!(
            n_left_px >= 0,
            c"n_left_px >= 0",
            c"upstream/aom/av1/common/reconintra.c",
            1260,
            c"build_non_directional_intra_predictors"
        );
        c_assert!(
            matches!(
                u32::from(mode),
                DC_PRED | SMOOTH_PRED | SMOOTH_V_PRED | SMOOTH_H_PRED | PAETH_PRED
            ),
            c"mode == DC_PRED || mode == SMOOTH_PRED || mode == SMOOTH_V_PRED || mode == SMOOTH_H_PRED || mode == PAETH_PRED",
            c"upstream/aom/av1/common/reconintra.c",
            1262,
            c"build_non_directional_intra_predictors"
        );
        fill_neighbor_needs(mode, false, 0, false)
    }
}

#[derive(Clone, Copy)]
enum PredEntry<F: Copy> {
    None,
    Rtcd(*const F),
    #[cfg(target_arch = "x86_64")]
    Direct(F),
}

struct IntraPredictorSpecs {
    pred: [[PredEntry<intra_pred_fn>; 19]; 13],
    dc_pred: [[[PredEntry<intra_pred_fn>; 19]; 2]; 2],
    pred_high: [[PredEntry<intra_high_pred_fn>; 19]; 13],
    dc_pred_high: [[[PredEntry<intra_high_pred_fn>; 19]; 2]; 2],
}

struct IntraPredictors {
    pred: [[intra_pred_fn; 19]; 13],
    dc_pred: [[[intra_pred_fn; 19]; 2]; 2],
    pred_high: [[intra_high_pred_fn; 19]; 13],
    dc_pred_high: [[[intra_high_pred_fn; 19]; 2]; 2],
}

static INTRA_PREDICTORS: OnceLock<IntraPredictors> = OnceLock::new();

#[cfg(target_arch = "aarch64")]
fn build_intra_predictor_specs() -> IntraPredictorSpecs {
    c_assert!(
        core::MODE_TO_ANGLE_MAP.len() as i32 == INTRA_MODES as i32,
        c"NELEMENTS(mode_to_angle_map) == INTRA_MODES",
        c"upstream/aom/av1/common/reconintra.c",
        465,
        c"init_intra_predictors_internal"
    );
    let mut specs = IntraPredictorSpecs {
        pred: [[PredEntry::None; 19]; 13],
        dc_pred: [[[PredEntry::None; 19]; 2]; 2],
        pred_high: [[PredEntry::None; 19]; 13],
        dc_pred_high: [[[PredEntry::None; 19]; 2]; 2],
    };
    specs.pred[V_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_v_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_v_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_v_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_v_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_v_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_v_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_v_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_v_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_v_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_v_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_v_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_v_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_v_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_v_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_v_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_v_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_v_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_v_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_v_predictor_64x16),
    ];
    specs.pred[H_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_h_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_h_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_h_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_h_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_h_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_h_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_h_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_h_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_h_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_h_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_h_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_h_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_h_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_h_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_h_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_h_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_h_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_h_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_h_predictor_64x16),
    ];
    specs.pred[PAETH_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_paeth_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_64x16),
    ];
    specs.pred[SMOOTH_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_smooth_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_64x16),
    ];
    specs.pred[SMOOTH_V_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_64x16),
    ];
    specs.pred[SMOOTH_H_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_64x16),
    ];
    specs.dc_pred[0][0] = [
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_64x16),
    ];
    specs.dc_pred[0][1] = [
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_64x16),
    ];
    specs.dc_pred[1][0] = [
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_64x16),
    ];
    specs.dc_pred[1][1] = [
        PredEntry::Rtcd(&raw const aom_dc_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_dc_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_dc_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_dc_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_dc_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_dc_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_dc_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_dc_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_dc_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_dc_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_dc_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_dc_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_dc_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_dc_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_dc_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_dc_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_dc_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_dc_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_dc_predictor_64x16),
    ];
    specs.pred_high[V_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_64x16),
    ];
    specs.pred_high[H_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_64x16),
    ];
    specs.pred_high[PAETH_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_highbd_paeth_predictor_64x16),
    ];
    specs.pred_high[SMOOTH_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_predictor_64x16),
    ];
    specs.pred_high[SMOOTH_V_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_v_predictor_64x16),
    ];
    specs.pred_high[SMOOTH_H_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_highbd_smooth_h_predictor_64x16),
    ];
    specs.dc_pred_high[0][0] = [
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_64x16),
    ];
    specs.dc_pred_high[0][1] = [
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_64x16),
    ];
    specs.dc_pred_high[1][0] = [
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_64x16),
    ];
    specs.dc_pred_high[1][1] = [
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_64x16),
    ];
    specs
}

#[cfg(target_arch = "x86_64")]
fn build_intra_predictor_specs() -> IntraPredictorSpecs {
    c_assert!(
        core::MODE_TO_ANGLE_MAP.len() as i32 == INTRA_MODES as i32,
        c"NELEMENTS(mode_to_angle_map) == INTRA_MODES",
        c"upstream/aom/av1/common/reconintra.c",
        465,
        c"init_intra_predictors_internal"
    );
    let mut specs = IntraPredictorSpecs {
        pred: [[PredEntry::None; 19]; 13],
        dc_pred: [[[PredEntry::None; 19]; 2]; 2],
        pred_high: [[PredEntry::None; 19]; 13],
        dc_pred_high: [[[PredEntry::None; 19]; 2]; 2],
    };
    specs.pred[V_PRED as usize] = [
        PredEntry::Direct(Some(aom_v_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_v_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_v_predictor_16x16_c)),
        PredEntry::Rtcd(&raw const aom_v_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_v_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_v_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_v_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_v_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_v_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_v_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_v_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_v_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_v_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_v_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_v_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_v_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_v_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_v_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_v_predictor_64x16),
    ];
    specs.pred[H_PRED as usize] = [
        PredEntry::Direct(Some(aom_h_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_h_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_h_predictor_16x16_c)),
        PredEntry::Rtcd(&raw const aom_h_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_h_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_h_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_h_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_h_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_h_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_h_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_h_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_h_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_h_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_h_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_h_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_h_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_h_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_h_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_h_predictor_64x16),
    ];
    specs.pred[PAETH_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_paeth_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_paeth_predictor_64x16),
    ];
    specs.pred[SMOOTH_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_smooth_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_smooth_predictor_64x16),
    ];
    specs.pred[SMOOTH_V_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_smooth_v_predictor_64x16),
    ];
    specs.pred[SMOOTH_H_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_smooth_h_predictor_64x16),
    ];
    specs.dc_pred[0][0] = [
        PredEntry::Direct(Some(aom_dc_128_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_dc_128_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_dc_128_predictor_16x16_c)),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_dc_128_predictor_64x16),
    ];
    specs.dc_pred[0][1] = [
        PredEntry::Direct(Some(aom_dc_top_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_dc_top_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_dc_top_predictor_16x16_c)),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_dc_top_predictor_64x16),
    ];
    specs.dc_pred[1][0] = [
        PredEntry::Direct(Some(aom_dc_left_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_dc_left_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_dc_left_predictor_16x16_c)),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_dc_left_predictor_64x16),
    ];
    specs.dc_pred[1][1] = [
        PredEntry::Direct(Some(aom_dc_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_dc_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_dc_predictor_16x16_c)),
        PredEntry::Rtcd(&raw const aom_dc_predictor_32x32),
        PredEntry::Rtcd(&raw const aom_dc_predictor_64x64),
        PredEntry::Rtcd(&raw const aom_dc_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_dc_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_dc_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_dc_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_dc_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_dc_predictor_32x16),
        PredEntry::Rtcd(&raw const aom_dc_predictor_32x64),
        PredEntry::Rtcd(&raw const aom_dc_predictor_64x32),
        PredEntry::Rtcd(&raw const aom_dc_predictor_4x16),
        PredEntry::Rtcd(&raw const aom_dc_predictor_16x4),
        PredEntry::Rtcd(&raw const aom_dc_predictor_8x32),
        PredEntry::Rtcd(&raw const aom_dc_predictor_32x8),
        PredEntry::Rtcd(&raw const aom_dc_predictor_16x64),
        PredEntry::Rtcd(&raw const aom_dc_predictor_64x16),
    ];
    specs.pred_high[V_PRED as usize] = [
        PredEntry::Direct(Some(aom_highbd_v_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_16x16_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_32x32_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_64x64_c)),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_v_predictor_32x16),
        PredEntry::Direct(Some(aom_highbd_v_predictor_32x64_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_64x32_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_4x16_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_16x4_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_8x32_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_32x8_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_16x64_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_64x16_c)),
    ];
    specs.pred_high[H_PRED as usize] = [
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_32x32),
        PredEntry::Direct(Some(aom_highbd_h_predictor_64x64_c)),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_h_predictor_32x16),
        PredEntry::Direct(Some(aom_highbd_h_predictor_32x64_c)),
        PredEntry::Direct(Some(aom_highbd_h_predictor_64x32_c)),
        PredEntry::Direct(Some(aom_highbd_h_predictor_4x16_c)),
        PredEntry::Direct(Some(aom_highbd_h_predictor_16x4_c)),
        PredEntry::Direct(Some(aom_highbd_h_predictor_8x32_c)),
        PredEntry::Direct(Some(aom_highbd_h_predictor_32x8_c)),
        PredEntry::Direct(Some(aom_highbd_h_predictor_16x64_c)),
        PredEntry::Direct(Some(aom_highbd_h_predictor_64x16_c)),
    ];
    specs.pred_high[PAETH_PRED as usize] = [
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_16x16_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_32x32_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_64x64_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_4x8_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_8x4_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_8x16_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_16x8_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_16x32_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_32x16_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_32x64_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_64x32_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_4x16_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_16x4_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_8x32_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_32x8_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_16x64_c)),
        PredEntry::Direct(Some(aom_highbd_paeth_predictor_64x16_c)),
    ];
    specs.pred_high[SMOOTH_PRED as usize] = [
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_16x16_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_32x32_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_64x64_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_4x8_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_8x4_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_8x16_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_16x8_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_16x32_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_32x16_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_32x64_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_64x32_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_4x16_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_16x4_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_8x32_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_32x8_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_16x64_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_predictor_64x16_c)),
    ];
    specs.pred_high[SMOOTH_V_PRED as usize] = [
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_16x16_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_32x32_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_64x64_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_4x8_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_8x4_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_8x16_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_16x8_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_16x32_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_32x16_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_32x64_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_64x32_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_4x16_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_16x4_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_8x32_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_32x8_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_16x64_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_v_predictor_64x16_c)),
    ];
    specs.pred_high[SMOOTH_H_PRED as usize] = [
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_16x16_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_32x32_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_64x64_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_4x8_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_8x4_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_8x16_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_16x8_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_16x32_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_32x16_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_32x64_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_64x32_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_4x16_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_16x4_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_8x32_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_32x8_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_16x64_c)),
        PredEntry::Direct(Some(aom_highbd_smooth_h_predictor_64x16_c)),
    ];
    specs.dc_pred_high[0][0] = [
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_32x32),
        PredEntry::Direct(Some(aom_highbd_dc_128_predictor_64x64_c)),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_128_predictor_32x16),
        PredEntry::Direct(Some(aom_highbd_dc_128_predictor_32x64_c)),
        PredEntry::Direct(Some(aom_highbd_dc_128_predictor_64x32_c)),
        PredEntry::Direct(Some(aom_highbd_dc_128_predictor_4x16_c)),
        PredEntry::Direct(Some(aom_highbd_dc_128_predictor_16x4_c)),
        PredEntry::Direct(Some(aom_highbd_dc_128_predictor_8x32_c)),
        PredEntry::Direct(Some(aom_highbd_dc_128_predictor_32x8_c)),
        PredEntry::Direct(Some(aom_highbd_dc_128_predictor_16x64_c)),
        PredEntry::Direct(Some(aom_highbd_dc_128_predictor_64x16_c)),
    ];
    specs.dc_pred_high[0][1] = [
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_32x32),
        PredEntry::Direct(Some(aom_highbd_dc_top_predictor_64x64_c)),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_top_predictor_32x16),
        PredEntry::Direct(Some(aom_highbd_dc_top_predictor_32x64_c)),
        PredEntry::Direct(Some(aom_highbd_dc_top_predictor_64x32_c)),
        PredEntry::Direct(Some(aom_highbd_dc_top_predictor_4x16_c)),
        PredEntry::Direct(Some(aom_highbd_dc_top_predictor_16x4_c)),
        PredEntry::Direct(Some(aom_highbd_dc_top_predictor_8x32_c)),
        PredEntry::Direct(Some(aom_highbd_dc_top_predictor_32x8_c)),
        PredEntry::Direct(Some(aom_highbd_dc_top_predictor_16x64_c)),
        PredEntry::Direct(Some(aom_highbd_dc_top_predictor_64x16_c)),
    ];
    specs.dc_pred_high[1][0] = [
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_4x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_8x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_16x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_32x32),
        PredEntry::Direct(Some(aom_highbd_dc_left_predictor_64x64_c)),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_left_predictor_32x16),
        PredEntry::Direct(Some(aom_highbd_dc_left_predictor_32x64_c)),
        PredEntry::Direct(Some(aom_highbd_dc_left_predictor_64x32_c)),
        PredEntry::Direct(Some(aom_highbd_dc_left_predictor_4x16_c)),
        PredEntry::Direct(Some(aom_highbd_dc_left_predictor_16x4_c)),
        PredEntry::Direct(Some(aom_highbd_dc_left_predictor_8x32_c)),
        PredEntry::Direct(Some(aom_highbd_dc_left_predictor_32x8_c)),
        PredEntry::Direct(Some(aom_highbd_dc_left_predictor_16x64_c)),
        PredEntry::Direct(Some(aom_highbd_dc_left_predictor_64x16_c)),
    ];
    specs.dc_pred_high[1][1] = [
        PredEntry::Direct(Some(aom_highbd_dc_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_highbd_dc_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_highbd_dc_predictor_16x16_c)),
        PredEntry::Direct(Some(aom_highbd_dc_predictor_32x32_c)),
        PredEntry::Direct(Some(aom_highbd_dc_predictor_64x64_c)),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_4x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_8x4),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_8x16),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_16x8),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_16x32),
        PredEntry::Rtcd(&raw const aom_highbd_dc_predictor_32x16),
        PredEntry::Direct(Some(aom_highbd_dc_predictor_32x64_c)),
        PredEntry::Direct(Some(aom_highbd_dc_predictor_64x32_c)),
        PredEntry::Direct(Some(aom_highbd_dc_predictor_4x16_c)),
        PredEntry::Direct(Some(aom_highbd_dc_predictor_16x4_c)),
        PredEntry::Direct(Some(aom_highbd_dc_predictor_8x32_c)),
        PredEntry::Direct(Some(aom_highbd_dc_predictor_32x8_c)),
        PredEntry::Direct(Some(aom_highbd_dc_predictor_16x64_c)),
        PredEntry::Direct(Some(aom_highbd_dc_predictor_64x16_c)),
    ];
    specs
}

// SAFETY: caller guarantees `aom_dsp_rtcd()` has already completed (synchronizing all
// `aom_dsp` RTCD static function pointers via `std::sync::Once`), so dereferencing every
// `PredEntry::Rtcd` pointer is valid and race-free.
unsafe fn resolve_predictors(specs: IntraPredictorSpecs) -> IntraPredictors {
    let resolve_opt = |entry: PredEntry<intra_pred_fn>| match entry {
        PredEntry::None => None,
        PredEntry::Rtcd(ptr) => *ptr,
        #[cfg(target_arch = "x86_64")]
        PredEntry::Direct(f) => f,
    };
    let resolve_high = |entry: PredEntry<intra_high_pred_fn>| match entry {
        PredEntry::None => None,
        PredEntry::Rtcd(ptr) => *ptr,
        #[cfg(target_arch = "x86_64")]
        PredEntry::Direct(f) => f,
    };
    IntraPredictors {
        pred: specs.pred.map(|row| row.map(resolve_opt)),
        dc_pred: specs.dc_pred.map(|mat| mat.map(|row| row.map(resolve_opt))),
        pred_high: specs.pred_high.map(|row| row.map(resolve_high)),
        dc_pred_high: specs
            .dc_pred_high
            .map(|mat| mat.map(|row| row.map(resolve_high))),
    }
}

#[inline]
fn predictors() -> &'static IntraPredictors {
    INTRA_PREDICTORS.get_or_init(|| {
        let specs = build_intra_predictor_specs();
        // SAFETY: `aom_dsp_rtcd()` initializes all `aom_dsp` RTCD static function pointers
        // once under `std::sync::Once`, establishing a happens-before edge before
        // `resolve_predictors` reads those statics.
        unsafe {
            aom_dsp_rtcd();
            resolve_predictors(specs)
        }
    })
}

// SAFETY: caller guarantees `dst` is aligned for `T` and has `bh` writable (possibly
// uninitialized) rows of `bw` elements separated by `stride`, `above` is aligned for `T`
// and initialized for `((bw + bh - 1) << upsample_above) + 1` elements, and `dst` does
// not overlap `above`.
unsafe fn dr_prediction_z1_raw<T: core::ReconPixel>(
    dst: *mut T,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const T,
    upsample_above: i32,
    dx: i32,
    dy: i32,
) {
    c_assert!(
        dy == 1,
        c"dy == 1",
        c"upstream/aom/av1/common/reconintra.c",
        539,
        c"av1_dr_prediction_z1_c"
    );
    c_assert!(
        dx > 0,
        c"dx > 0",
        c"upstream/aom/av1/common/reconintra.c",
        540,
        c"av1_dr_prediction_z1_c"
    );
    let max_base_x = (bw + bh - 1) << upsample_above;
    let frac_bits = 6 - upsample_above;
    let base_inc = 1 << upsample_above;
    let above_slice = ::core::slice::from_raw_parts(above, (max_base_x + 1) as usize);
    let max_val = above_slice[max_base_x as usize];
    let mut x = dx;
    for r in 0..bh as usize {
        let row = ::core::slice::from_raw_parts_mut(
            dst.offset(r as isize * stride).cast::<MaybeUninit<T>>(),
            bw as usize,
        );
        if core::dr_prediction_z1_row(
            row,
            above_slice,
            x,
            max_base_x,
            frac_bits,
            base_inc,
            upsample_above,
        ) {
            for rem in (r + 1)..bh as usize {
                let rem_row = ::core::slice::from_raw_parts_mut(
                    dst.offset(rem as isize * stride).cast::<MaybeUninit<T>>(),
                    bw as usize,
                );
                rem_row.fill(MaybeUninit::new(max_val));
            }
            return;
        }
        x += dx;
    }
}

// SAFETY: caller guarantees `dst`, `above`, and `left` are aligned for `T`, `dst` has `bh`
// writable (possibly uninitialized) rows of `bw` elements at `stride`, `above` is initialized
// from `-(1 << upsample_above)` through `(bw << upsample_above) - (1 << upsample_above)`,
// `left` is initialized from `-(1 << upsample_left)` through
// `(bh << upsample_left) - (1 << upsample_left)`, and `dst` does not overlap `above` or `left`.
#[allow(clippy::too_many_arguments)]
unsafe fn dr_prediction_z2_raw<T: core::ReconPixel>(
    dst: *mut T,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const T,
    left: *const T,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    c_assert!(
        dx > 0,
        c"dx > 0",
        c"upstream/aom/av1/common/reconintra.c",
        574,
        c"av1_dr_prediction_z2_c"
    );
    c_assert!(
        dy > 0,
        c"dy > 0",
        c"upstream/aom/av1/common/reconintra.c",
        575,
        c"av1_dr_prediction_z2_c"
    );
    let min_base_x = -(1 << upsample_above);
    let min_base_y = -(1 << upsample_left);
    let above_len = ((bw << upsample_above) + 1) as usize;
    let left_len = ((bh << upsample_left) + 1) as usize;
    let above_ext = ::core::slice::from_raw_parts(above.offset(min_base_x as isize), above_len);
    let left_ext = ::core::slice::from_raw_parts(left.offset(min_base_y as isize), left_len);
    for r in 0..bh as usize {
        let row = ::core::slice::from_raw_parts_mut(
            dst.offset(r as isize * stride).cast::<MaybeUninit<T>>(),
            bw as usize,
        );
        core::dr_prediction_z2_row(
            row,
            r as i32,
            above_ext,
            left_ext,
            upsample_above,
            upsample_left,
            dx,
            dy,
        );
    }
}

// SAFETY: caller guarantees `dst` is aligned for `T` and has `bh` writable (possibly
// uninitialized) rows of `bw` elements separated by `stride`, `left` is aligned for `T`
// and initialized for `((bw + bh - 1) << upsample_left) + 1` elements, and `dst` does
// not overlap `left`.
unsafe fn dr_prediction_z3_raw<T: core::ReconPixel>(
    dst: *mut T,
    stride: isize,
    bw: i32,
    bh: i32,
    left: *const T,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    c_assert!(
        dx == 1,
        c"dx == 1",
        c"upstream/aom/av1/common/reconintra.c",
        617,
        c"av1_dr_prediction_z3_c"
    );
    c_assert!(
        dy > 0,
        c"dy > 0",
        c"upstream/aom/av1/common/reconintra.c",
        618,
        c"av1_dr_prediction_z3_c"
    );
    let max_base_y = (bw + bh - 1) << upsample_left;
    let frac_bits = 6 - upsample_left;
    let base_inc = 1 << upsample_left;
    let left_slice = ::core::slice::from_raw_parts(left, (max_base_y + 1) as usize);
    for r in 0..bh as usize {
        let row = ::core::slice::from_raw_parts_mut(
            dst.offset(r as isize * stride).cast::<MaybeUninit<T>>(),
            bw as usize,
        );
        core::dr_prediction_z3_row(
            row,
            r as i32,
            left_slice,
            max_base_y,
            frac_bits,
            base_inc,
            upsample_left,
            dy,
        );
    }
}

// SAFETY: caller guarantees `dst` is aligned for `T` and has `bh` writable (possibly
// uninitialized) rows of `bw` elements at `stride`, `above` is initialized from `-1..bw`,
// `left` is initialized for `0..bh`, `mode < 5`, and `dst` does not overlap `above` or `left`.
unsafe fn filter_intra_predictor_raw<T: core::ReconPixel>(
    dst: *mut T,
    stride: isize,
    tx_size: TX_SIZE,
    above: *const T,
    left: *const T,
    mode: i32,
    bd: i32,
) {
    let (bw_i32, bh_i32) = core::tx_dims(tx_size);
    let bw = bw_i32 as usize;
    let bh = bh_i32 as usize;
    let above_ext = ::core::slice::from_raw_parts(above.offset(-1), bw + 1);
    let left_slice = ::core::slice::from_raw_parts(left, bh);
    let buffer = core::filter_intra_compute(bw, bh, above_ext, left_slice, mode as usize, bd);
    for r in 0..bh {
        let row = ::core::slice::from_raw_parts_mut(
            dst.offset(r as isize * stride).cast::<MaybeUninit<T>>(),
            bw,
        );
        row.write_copy_of_slice(&buffer[r + 1][1..1 + bw]);
    }
}

// SAFETY: caller guarantees `p` is aligned for `T`, `p.offset(-1)` through `p.add(sz - 1)`
// are initialized and readable, and `p.offset(-2)` through `p.add(2 * sz - 2)` are writable
// (possibly uninitialized).
unsafe fn upsample_intra_edge_raw<T: core::ReconPixel>(p: *mut T, sz: i32, bd: i32) {
    c_assert!(
        sz <= 16,
        c"sz <= MAX_UPSAMPLE_SZ",
        c"upstream/aom/av1/common/reconintra.c",
        1063,
        c"av1_upsample_intra_edge_c"
    );
    let sz_usize = sz as usize;
    let mut in_buf = [T::default(); 19];
    {
        let src = ::core::slice::from_raw_parts(p.offset(-1), sz_usize + 1);
        in_buf[0] = src[0];
        in_buf[1..sz_usize + 2].copy_from_slice(src);
        in_buf[sz_usize + 2] = src[sz_usize];
    }
    let out =
        ::core::slice::from_raw_parts_mut(p.offset(-2).cast::<MaybeUninit<T>>(), 2 * sz_usize + 1);
    core::upsample_intra_edge_from_buf(&in_buf, out, sz_usize, bd);
}

// SAFETY: caller guarantees `dst` has `bh` writable rows of `bw` `u8` at `stride` and
// `above` has `((bw + bh - 1) << upsample_above) + 1` initialized `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn av1_dr_prediction_z1_c(
    dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    _left: *const u8,
    upsample_above: i32,
    dx: i32,
    dy: i32,
) {
    dr_prediction_z1_raw(dst, stride, bw, bh, above, upsample_above, dx, dy);
}

// SAFETY: caller guarantees `dst` has `bh` writable rows of `bw` `u8` at `stride`,
// `above` has initialized `u8` at `-(1 << upsample_above)..=(bw << upsample_above) - (1 << upsample_above)`,
// `left` has initialized `u8` at `-(1 << upsample_left)..=(bh << upsample_left) - (1 << upsample_left)`,
// and `dst` does not overlap `above` or `left`.
pub unsafe extern "C-unwind" fn av1_dr_prediction_z2_c(
    dst: *mut u8,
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
    dr_prediction_z2_raw(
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
}

// SAFETY: caller guarantees `dst` has `bh` writable rows of `bw` `u8` at `stride` and
// `left` has `((bw + bh - 1) << upsample_left) + 1` initialized `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn av1_dr_prediction_z3_c(
    dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    _above: *const u8,
    left: *const u8,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    dr_prediction_z3_raw(dst, stride, bw, bh, left, upsample_left, dx, dy);
}

// SAFETY: caller guarantees `dst` and `above` are aligned for `u16`, `dst` has `bh` writable
// rows of `bw` `u16` at `stride`, `above` has `((bw + bh - 1) << upsample_above) + 1`
// initialized `u16`, and `dst` does not overlap `above`.
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z1_c(
    dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    _left: *const u16,
    upsample_above: i32,
    dx: i32,
    dy: i32,
    _bd: i32,
) {
    dr_prediction_z1_raw(dst, stride, bw, bh, above, upsample_above, dx, dy);
}

// SAFETY: caller guarantees `dst`, `above`, and `left` are aligned for `u16`, `dst` has `bh`
// writable rows of `bw` `u16` at `stride`, `above` and `left` are initialized over the full
// Z2 reference ranges, and `dst` does not overlap `above` or `left`.
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z2_c(
    dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    _bd: i32,
) {
    dr_prediction_z2_raw(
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
}

// SAFETY: caller guarantees `dst` and `left` are aligned for `u16`, `dst` has `bh` writable
// rows of `bw` `u16` at `stride`, `left` has `((bw + bh - 1) << upsample_left) + 1`
// initialized `u16`, and `dst` does not overlap `left`.
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z3_c(
    dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    _above: *const u16,
    left: *const u16,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    _bd: i32,
) {
    dr_prediction_z3_raw(dst, stride, bw, bh, left, upsample_left, dx, dy);
}

// SAFETY: caller guarantees `dst` has `tx_size_high[tx_size]` writable rows of
// `tx_size_wide[tx_size]` `u8` at `stride`, `above` is initialized for `-1..bw`, `left` is
// initialized for `0..bh`, `mode < 5`, and `dst` does not overlap `above` or `left`.
pub unsafe extern "C-unwind" fn av1_filter_intra_predictor_c(
    dst: *mut u8,
    stride: isize,
    tx_size: TX_SIZE,
    above: *const u8,
    left: *const u8,
    mode: i32,
) {
    filter_intra_predictor_raw(dst, stride, tx_size, above, left, mode, 8);
}

// SAFETY: caller guarantees `p` points to `sz` (`0 <= sz <= 129`) initialized writable `u8`
// elements and `strength` is in `0..=3`.
pub unsafe extern "C-unwind" fn av1_filter_intra_edge_c(p: *mut u8, sz: i32, strength: i32) {
    if strength == 0 || sz <= 0 {
        return;
    }
    let slice = ::core::slice::from_raw_parts_mut(p, sz as usize);
    core::filter_intra_edge(slice, strength);
}

// SAFETY: caller guarantees `p` is initialized for `-1..sz` (`0 <= sz <= 16`) and writable
// (possibly uninitialized) for `-2..=(2 * sz - 2)`.
pub unsafe extern "C-unwind" fn av1_upsample_intra_edge_c(p: *mut u8, sz: i32) {
    upsample_intra_edge_raw(p, sz, 8);
}

// SAFETY: caller guarantees `p` is aligned for `u16`, points to `sz` (`0 <= sz <= 129`)
// initialized writable `u16` elements, and `strength` is in `0..=3`.
pub unsafe extern "C-unwind" fn av1_highbd_filter_intra_edge_c(
    p: *mut u16,
    sz: i32,
    strength: i32,
) {
    if strength == 0 || sz <= 0 {
        return;
    }
    let slice = ::core::slice::from_raw_parts_mut(p, sz as usize);
    core::filter_intra_edge(slice, strength);
}

// SAFETY: caller guarantees `p` is aligned for `u16`, initialized for `-1..sz` (`0 <= sz <= 16`),
// and writable (possibly uninitialized) for `-2..=(2 * sz - 2)`.
pub unsafe extern "C-unwind" fn av1_highbd_upsample_intra_edge_c(p: *mut u16, sz: i32, bd: i32) {
    upsample_intra_edge_raw(p, sz, bd);
}

// SAFETY: caller guarantees `dst` is aligned for `T` and has `bh` writable (possibly
// uninitialized) rows of `bw` elements separated by `dst_stride`.
#[inline]
unsafe fn fill_block_raw<T: Copy>(dst: *mut T, dst_stride: i32, bw: i32, bh: i32, val: T) {
    let stride = dst_stride as isize;
    for r in 0..bh as usize {
        let row = ::core::slice::from_raw_parts_mut(
            dst.offset(r as isize * stride).cast::<MaybeUninit<T>>(),
            bw as usize,
        );
        row.fill(MaybeUninit::new(val));
    }
}

// SAFETY: caller guarantees `ref_0` is aligned for `T`, and any referenced neighbor pixels
// (`above` when `n_top_px > 0`, `left` when `n_left_px > 0`, `above[-1]` when both `> 0`)
// are initialized and readable at stride `ref_stride`.
#[allow(clippy::too_many_arguments)]
unsafe fn load_and_prepare_neighbors<T: core::ReconPixel>(
    ref_0: *const T,
    ref_stride: i32,
    above_data: &mut [T; core::NEIGHBOR_BUF_LEN],
    left_data: &mut [T; core::NEIGHBOR_BUF_LEN],
    txwpx: i32,
    txhpx: i32,
    n_top_px: i32,
    n_topright_px: i32,
    n_left_px: i32,
    n_bottomleft_px: i32,
    need_above: bool,
    need_left: bool,
    need_above_left: bool,
    bd: i32,
) {
    let r_stride = ref_stride as isize;
    let above_src: &[T] = if n_top_px > 0 {
        let total_top = (n_top_px + n_topright_px.max(0)) as usize;
        ::core::slice::from_raw_parts(ref_0.offset(-r_stride), total_top)
    } else {
        &[]
    };
    let above_first = above_src.first().copied();
    let left_first = if n_left_px > 0 {
        Some(*ref_0.offset(-1))
    } else {
        None
    };
    let above_left = if n_top_px > 0 && n_left_px > 0 {
        Some(*ref_0.offset(-r_stride - 1))
    } else {
        None
    };
    if need_left && n_left_px > 0 {
        let left_ref = ref_0.offset(-1);
        for i in 0..n_left_px as usize {
            left_data[core::EDGE_OFFSET + i] = *left_ref.offset(i as isize * r_stride);
        }
        if n_bottomleft_px > 0 {
            c_assert!(
                n_left_px == txhpx,
                c"i == txhpx",
                c"upstream/aom/av1/common/reconintra.c",
                1156,
                c"build_directional_and_filter_intra_predictors"
            );
            for i in (txhpx as usize)..((txhpx + n_bottomleft_px) as usize) {
                left_data[core::EDGE_OFFSET + i] = *left_ref.offset(i as isize * r_stride);
            }
        }
    }
    core::finalize_neighbor_buffers(
        above_data,
        left_data,
        above_src,
        above_first,
        left_first,
        above_left,
        txwpx,
        txhpx,
        n_top_px,
        n_topright_px,
        n_left_px,
        n_bottomleft_px,
        need_above,
        need_left,
        need_above_left,
        bd,
    );
}

// SAFETY: caller guarantees `ref_0` and `dst` are valid for the block dimensions and neighbor
// counts at `ref_stride` and `dst_stride`, and `av1_rtcd()` / `av1_init_intra_predictors()`
// have been initialized.
#[allow(clippy::too_many_arguments)]
unsafe fn build_directional_and_filter_intra_predictors(
    ref_0: *const u8,
    ref_stride: i32,
    dst: *mut u8,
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
    let (txwpx, txhpx) = core::tx_dims(tx_size);
    let (use_filter_intra, need_above, need_left, need_above_left) =
        core::validate_directional_inputs(
            mode,
            p_angle,
            filter_intra_mode,
            n_top_px,
            n_topright_px,
            n_left_px,
            n_bottomleft_px,
        );
    if (!need_above && n_left_px == 0) || (!need_left && n_top_px == 0) {
        let val = if need_left {
            if n_top_px > 0 {
                *ref_0.offset(-(ref_stride as isize))
            } else {
                129
            }
        } else if n_left_px > 0 {
            *ref_0.offset(-1)
        } else {
            127
        };
        fill_block_raw(dst, dst_stride, txwpx, txhpx, val);
        return;
    }
    let mut left_data = Aligned16([129u8; core::NEIGHBOR_BUF_LEN]);
    let mut above_data = Aligned16([127u8; core::NEIGHBOR_BUF_LEN]);
    load_and_prepare_neighbors(
        ref_0,
        ref_stride,
        &mut above_data.0,
        &mut left_data.0,
        txwpx,
        txhpx,
        n_top_px,
        n_topright_px,
        n_left_px,
        n_bottomleft_px,
        need_above,
        need_left,
        need_above_left,
        8,
    );
    if use_filter_intra {
        av1_filter_intra_predictor.expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            tx_size,
            above_data.0.as_ptr().add(core::EDGE_OFFSET),
            left_data.0.as_ptr().add(core::EDGE_OFFSET),
            filter_intra_mode as i32,
        );
        return;
    }
    let plan = core::compute_edge_filter_plan(
        txwpx,
        txhpx,
        p_angle,
        disable_edge_filter,
        n_top_px,
        n_left_px,
        need_above,
        need_left,
        need_above_left,
        intra_edge_filter_type,
    );
    if plan.filter_corner {
        core::filter_intra_edge_corner(&mut above_data.0, &mut left_data.0);
    }
    if let Some((n_px, strength)) = plan.above_filter {
        av1_filter_intra_edge.expect("non-null function pointer")(
            above_data.0.as_mut_ptr().add(core::EDGE_OFFSET - 1),
            n_px,
            strength,
        );
    }
    if let Some((n_px, strength)) = plan.left_filter {
        av1_filter_intra_edge.expect("non-null function pointer")(
            left_data.0.as_mut_ptr().add(core::EDGE_OFFSET - 1),
            n_px,
            strength,
        );
    }
    if let Some(n_px) = plan.upsample_above_n_px {
        av1_upsample_intra_edge.expect("non-null function pointer")(
            above_data.0.as_mut_ptr().add(core::EDGE_OFFSET),
            n_px,
        );
    }
    if let Some(n_px) = plan.upsample_left_n_px {
        av1_upsample_intra_edge.expect("non-null function pointer")(
            left_data.0.as_mut_ptr().add(core::EDGE_OFFSET),
            n_px,
        );
    }
    let above_ptr = above_data.0.as_ptr().add(core::EDGE_OFFSET);
    let left_ptr = left_data.0.as_ptr().add(core::EDGE_OFFSET);
    if p_angle > 0 && p_angle < 90 {
        av1_dr_prediction_z1.expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            txwpx,
            txhpx,
            above_ptr,
            left_ptr,
            plan.upsample_above,
            plan.dx,
            plan.dy,
        );
    } else if p_angle > 90 && p_angle < 180 {
        av1_dr_prediction_z2.expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            txwpx,
            txhpx,
            above_ptr,
            left_ptr,
            plan.upsample_above,
            plan.upsample_left,
            plan.dx,
            plan.dy,
        );
    } else if p_angle > 180 && p_angle < 270 {
        av1_dr_prediction_z3.expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            txwpx,
            txhpx,
            above_ptr,
            left_ptr,
            plan.upsample_left,
            plan.dx,
            plan.dy,
        );
    } else if p_angle == 90 {
        predictors().pred[V_PRED as usize][tx_size as usize].expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            above_ptr,
            left_ptr,
        );
    } else if p_angle == 180 {
        predictors().pred[H_PRED as usize][tx_size as usize].expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            above_ptr,
            left_ptr,
        );
    }
}

// SAFETY: caller guarantees `ref_0` and `dst` are valid for the block dimensions and neighbor
// counts at `ref_stride` and `dst_stride`, and `av1_init_intra_predictors()` has initialized
// the predictor tables.
#[allow(clippy::too_many_arguments)]
unsafe fn build_non_directional_intra_predictors(
    ref_0: *const u8,
    ref_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    mode: PREDICTION_MODE,
    tx_size: TX_SIZE,
    n_top_px: i32,
    n_left_px: i32,
) {
    let (txwpx, txhpx) = core::tx_dims(tx_size);
    let (need_above, need_left, need_above_left) =
        core::validate_non_directional_inputs(mode, n_top_px, n_left_px);
    if (!need_above && n_left_px == 0) || (!need_left && n_top_px == 0) {
        let val = if need_left {
            if n_top_px > 0 {
                *ref_0.offset(-(ref_stride as isize))
            } else {
                129
            }
        } else if n_left_px > 0 {
            *ref_0.offset(-1)
        } else {
            127
        };
        fill_block_raw(dst, dst_stride, txwpx, txhpx, val);
        return;
    }
    let mut left_data = Aligned16([129u8; core::NEIGHBOR_BUF_LEN]);
    let mut above_data = Aligned16([127u8; core::NEIGHBOR_BUF_LEN]);
    load_and_prepare_neighbors(
        ref_0,
        ref_stride,
        &mut above_data.0,
        &mut left_data.0,
        txwpx,
        txhpx,
        n_top_px,
        -1,
        n_left_px,
        -1,
        need_above,
        need_left,
        need_above_left,
        8,
    );
    let above_row = above_data.0.as_ptr().add(core::EDGE_OFFSET);
    let left_col = left_data.0.as_ptr().add(core::EDGE_OFFSET);
    let tables = predictors();
    if u32::from(mode) == DC_PRED {
        tables.dc_pred[usize::from(n_left_px > 0)][usize::from(n_top_px > 0)][tx_size as usize]
            .expect("non-null function pointer")(
            dst, dst_stride as isize, above_row, left_col
        );
    } else {
        tables.pred[mode as usize][tx_size as usize].expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            above_row,
            left_col,
        );
    }
}

// SAFETY: caller guarantees `ref8` and `dst8` are valid packed short-pointers (`u16` buffers)
// for the block dimensions and neighbor counts at `ref_stride` and `dst_stride`, and
// `av1_rtcd()` / `av1_init_intra_predictors()` have been initialized.
#[allow(clippy::too_many_arguments)]
unsafe fn highbd_build_directional_and_filter_intra_predictors(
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
    let dst = ((dst8 as usize) << 1) as *mut u16;
    let ref_0 = ((ref8 as usize) << 1) as *const u16;
    let (txwpx, txhpx) = core::tx_dims(tx_size);
    let base = (128i32 << (bit_depth - 8)) as u16;
    let (use_filter_intra, need_above, need_left, need_above_left) =
        core::validate_directional_inputs(
            mode,
            p_angle,
            filter_intra_mode,
            n_top_px,
            n_topright_px,
            n_left_px,
            n_bottomleft_px,
        );
    if (!need_above && n_left_px == 0) || (!need_left && n_top_px == 0) {
        let val = if need_left {
            if n_top_px > 0 {
                *ref_0.offset(-(ref_stride as isize))
            } else {
                base + 1
            }
        } else if n_left_px > 0 {
            *ref_0.offset(-1)
        } else {
            base - 1
        };
        fill_block_raw(dst, dst_stride, txwpx, txhpx, val);
        return;
    }
    let mut left_data = Aligned16([base + 1; core::NEIGHBOR_BUF_LEN]);
    let mut above_data = Aligned16([base - 1; core::NEIGHBOR_BUF_LEN]);
    load_and_prepare_neighbors(
        ref_0,
        ref_stride,
        &mut above_data.0,
        &mut left_data.0,
        txwpx,
        txhpx,
        n_top_px,
        n_topright_px,
        n_left_px,
        n_bottomleft_px,
        need_above,
        need_left,
        need_above_left,
        bit_depth,
    );
    if use_filter_intra {
        filter_intra_predictor_raw(
            dst,
            dst_stride as isize,
            tx_size,
            above_data.0.as_ptr().add(core::EDGE_OFFSET),
            left_data.0.as_ptr().add(core::EDGE_OFFSET),
            filter_intra_mode as i32,
            bit_depth,
        );
        return;
    }
    let plan = core::compute_edge_filter_plan(
        txwpx,
        txhpx,
        p_angle,
        disable_edge_filter,
        n_top_px,
        n_left_px,
        need_above,
        need_left,
        need_above_left,
        intra_edge_filter_type,
    );
    if plan.filter_corner {
        core::filter_intra_edge_corner(&mut above_data.0, &mut left_data.0);
    }
    if let Some((n_px, strength)) = plan.above_filter {
        av1_highbd_filter_intra_edge.expect("non-null function pointer")(
            above_data.0.as_mut_ptr().add(core::EDGE_OFFSET - 1),
            n_px,
            strength,
        );
    }
    if let Some((n_px, strength)) = plan.left_filter {
        av1_highbd_filter_intra_edge.expect("non-null function pointer")(
            left_data.0.as_mut_ptr().add(core::EDGE_OFFSET - 1),
            n_px,
            strength,
        );
    }
    if let Some(n_px) = plan.upsample_above_n_px {
        av1_highbd_upsample_intra_edge.expect("non-null function pointer")(
            above_data.0.as_mut_ptr().add(core::EDGE_OFFSET),
            n_px,
            bit_depth,
        );
    }
    if let Some(n_px) = plan.upsample_left_n_px {
        av1_highbd_upsample_intra_edge.expect("non-null function pointer")(
            left_data.0.as_mut_ptr().add(core::EDGE_OFFSET),
            n_px,
            bit_depth,
        );
    }
    let above_ptr = above_data.0.as_ptr().add(core::EDGE_OFFSET);
    let left_ptr = left_data.0.as_ptr().add(core::EDGE_OFFSET);
    if p_angle > 0 && p_angle < 90 {
        av1_highbd_dr_prediction_z1.expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            txwpx,
            txhpx,
            above_ptr,
            left_ptr,
            plan.upsample_above,
            plan.dx,
            plan.dy,
            bit_depth,
        );
    } else if p_angle > 90 && p_angle < 180 {
        av1_highbd_dr_prediction_z2.expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            txwpx,
            txhpx,
            above_ptr,
            left_ptr,
            plan.upsample_above,
            plan.upsample_left,
            plan.dx,
            plan.dy,
            bit_depth,
        );
    } else if p_angle > 180 && p_angle < 270 {
        av1_highbd_dr_prediction_z3.expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            txwpx,
            txhpx,
            above_ptr,
            left_ptr,
            plan.upsample_left,
            plan.dx,
            plan.dy,
            bit_depth,
        );
    } else if p_angle == 90 {
        predictors().pred_high[V_PRED as usize][tx_size as usize]
            .expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            above_ptr,
            left_ptr,
            bit_depth,
        );
    } else if p_angle == 180 {
        predictors().pred_high[H_PRED as usize][tx_size as usize]
            .expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            above_ptr,
            left_ptr,
            bit_depth,
        );
    }
}

// SAFETY: caller guarantees `ref8` and `dst8` are valid packed short-pointers (`u16` buffers)
// for the block dimensions and neighbor counts at `ref_stride` and `dst_stride`, and
// `av1_init_intra_predictors()` has initialized the predictor tables.
#[allow(clippy::too_many_arguments)]
unsafe fn highbd_build_non_directional_intra_predictors(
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
    let dst = ((dst8 as usize) << 1) as *mut u16;
    let ref_0 = ((ref8 as usize) << 1) as *const u16;
    let (txwpx, txhpx) = core::tx_dims(tx_size);
    let (need_above, need_left, need_above_left) =
        core::validate_non_directional_inputs(mode, n_top_px, n_left_px);
    let base = (128i32 << (bit_depth - 8)) as u16;
    if (!need_above && n_left_px == 0) || (!need_left && n_top_px == 0) {
        let val = if need_left {
            if n_top_px > 0 {
                *ref_0.offset(-(ref_stride as isize))
            } else {
                base + 1
            }
        } else if n_left_px > 0 {
            *ref_0.offset(-1)
        } else {
            base - 1
        };
        fill_block_raw(dst, dst_stride, txwpx, txhpx, val);
        return;
    }
    let mut left_data = Aligned16([base + 1; core::NEIGHBOR_BUF_LEN]);
    let mut above_data = Aligned16([base - 1; core::NEIGHBOR_BUF_LEN]);
    load_and_prepare_neighbors(
        ref_0,
        ref_stride,
        &mut above_data.0,
        &mut left_data.0,
        txwpx,
        txhpx,
        n_top_px,
        -1,
        n_left_px,
        -1,
        need_above,
        need_left,
        need_above_left,
        bit_depth,
    );
    let above_row = above_data.0.as_ptr().add(core::EDGE_OFFSET);
    let left_col = left_data.0.as_ptr().add(core::EDGE_OFFSET);
    let tables = predictors();
    if u32::from(mode) == DC_PRED {
        tables.dc_pred_high[usize::from(n_left_px > 0)][usize::from(n_top_px > 0)]
            [tx_size as usize]
            .expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            above_row,
            left_col,
            bit_depth,
        );
    } else {
        tables.pred_high[mode as usize][tx_size as usize].expect("non-null function pointer")(
            dst,
            dst_stride as isize,
            above_row,
            left_col,
            bit_depth,
        );
    }
}

// SAFETY: caller guarantees `xd` and `*xd.mi` are valid, `ref_0` and `dst` point to valid
// pixel buffers (packed short-pointers when HBD) for the requested plane and block geometry,
// and when `use_palette != 0`, `xd.plane[plane != 0].color_index_map` is valid over the block.
#[allow(clippy::too_many_arguments)]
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
    let is_hbd = is_cur_buf_hbd(xd) != 0;
    let xd_ref = &*xd;
    let mbmi = &**xd_ref.mi;
    let (txwpx, txhpx) = core::tx_dims(tx_size);
    let x = col_off << MI_SIZE_LOG2;
    let y = row_off << MI_SIZE_LOG2;
    c_assert!(
        (mode as i32) < INTRA_MODES as i32,
        c"mode < INTRA_MODES",
        c"upstream/aom/av1/common/reconintra.c",
        1703,
        c"av1_predict_intra_block"
    );
    if use_palette != 0 {
        let p_idx = usize::from(plane != 0);
        let map = xd_ref.plane[p_idx]
            .color_index_map
            .offset(xd_ref.color_index_map_offset[p_idx] as isize);
        let pal_start = (plane * PALETTE_MAX_SIZE) as usize;
        let palette = &mbmi.palette_mode_info.palette_colors
            [pal_start..pal_start + PALETTE_MAX_SIZE as usize];
        let d_stride = dst_stride as isize;
        let w_stride = wpx as isize;
        if is_hbd {
            let dst16 = ((dst as usize) << 1) as *mut u16;
            for r in 0..txhpx as usize {
                let map_row = ::core::slice::from_raw_parts(
                    map.offset((r as isize + y as isize) * w_stride + x as isize),
                    txwpx as usize,
                );
                let dst_row = ::core::slice::from_raw_parts_mut(
                    dst16
                        .offset(r as isize * d_stride)
                        .cast::<MaybeUninit<u16>>(),
                    txwpx as usize,
                );
                core::predict_palette_row(dst_row, map_row, palette);
            }
        } else {
            for r in 0..txhpx as usize {
                let map_row = ::core::slice::from_raw_parts(
                    map.offset((r as isize + y as isize) * w_stride + x as isize),
                    txwpx as usize,
                );
                let dst_row = ::core::slice::from_raw_parts_mut(
                    dst.offset(r as isize * d_stride).cast::<MaybeUninit<u8>>(),
                    txwpx as usize,
                );
                core::predict_palette_row(dst_row, map_row, palette);
            }
        }
        return;
    }
    let (above_mbmi, left_mbmi) = if plane == 0 {
        (xd_ref.above_mbmi.as_ref(), xd_ref.left_mbmi.as_ref())
    } else {
        (
            xd_ref.chroma_above_mbmi.as_ref(),
            xd_ref.chroma_left_mbmi.as_ref(),
        )
    };
    match core::plan_intra_block(
        xd_ref,
        mbmi,
        above_mbmi,
        left_mbmi,
        sb_size,
        enable_intra_edge_filter,
        wpx,
        hpx,
        tx_size,
        mode,
        angle_delta,
        filter_intra_mode,
        col_off,
        row_off,
        plane,
    ) {
        core::IntraBlockPlan::NonDirectional {
            n_top_px,
            n_left_px,
        } => {
            if is_hbd {
                highbd_build_non_directional_intra_predictors(
                    ref_0, ref_stride, dst, dst_stride, mode, tx_size, n_top_px, n_left_px,
                    xd_ref.bd,
                );
            } else {
                build_non_directional_intra_predictors(
                    ref_0, ref_stride, dst, dst_stride, mode, tx_size, n_top_px, n_left_px,
                );
            }
        }
        core::IntraBlockPlan::DirectionalOrFilter {
            p_angle,
            disable_edge_filter,
            n_top_px,
            n_topright_px,
            n_left_px,
            n_bottomleft_px,
            intra_edge_filter_type,
        } => {
            if is_hbd {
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
                    xd_ref.bd,
                );
            } else {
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
        }
    }
}

// SAFETY: caller guarantees `cm`, `cm.seq_params`, `xd`, and `*xd.mi` are valid,
// `xd.plane[plane].dst.buf` has valid storage for `(blk_row, blk_col)` and `tx_size`,
// and `av1_rtcd()` / `av1_init_intra_predictors()` have been initialized.
pub unsafe extern "C-unwind" fn av1_predict_intra_block_facade(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    plane: i32,
    blk_col: i32,
    blk_row: i32,
    tx_size: TX_SIZE,
) {
    let mbmi = &**(*xd).mi;
    let pd = &(*xd).plane[plane as usize];
    let dst_stride = pd.dst.stride;
    let offset = (blk_row as isize * dst_stride as isize + blk_col as isize) << MI_SIZE_LOG2;
    // Use `wrapping_offset` because HBD `dst.buf` carries a `CONVERT_TO_BYTEPTR`-halved address.
    let dst = pd.dst.buf.wrapping_offset(offset);
    let pd_width = i32::from(pd.width);
    let pd_height = i32::from(pd.height);
    let mode = if plane == AOM_PLANE_Y {
        mbmi.mode
    } else {
        get_uv_mode(mbmi.uv_mode)
    };
    let use_palette = i32::from(mbmi.palette_mode_info.palette_size[usize::from(plane != 0)] > 0);
    let filter_intra_mode =
        if plane == AOM_PLANE_Y && mbmi.filter_intra_mode_info.use_filter_intra != 0 {
            mbmi.filter_intra_mode_info.filter_intra_mode
        } else {
            FILTER_INTRA_MODES as FILTER_INTRA_MODE
        };
    let angle_delta = i32::from(mbmi.angle_delta[usize::from(plane != AOM_PLANE_Y)]) * ANGLE_STEP;
    let seq_params = &*(*cm).seq_params;
    if plane != AOM_PLANE_Y && u32::from(mbmi.uv_mode) == UV_CFL_PRED {
        #[cfg(debug_assertions)]
        {
            c_assert!(
                is_cfl_allowed(xd) != 0,
                c"is_cfl_allowed(xd)",
                c"upstream/aom/av1/common/reconintra.c",
                1856,
                c"av1_predict_intra_block_facade"
            );
            let plane_bsize = get_plane_block_size(mbmi.bsize, pd.subsampling_x, pd.subsampling_y);
            c_assert!(
                (plane_bsize as i32) < BLOCK_SIZES_ALL as i32,
                c"plane_bsize < BLOCK_SIZES_ALL",
                c"upstream/aom/av1/common/reconintra.c",
                1860,
                c"av1_predict_intra_block_facade"
            );
            if (*xd).lossless[mbmi.segment_id() as usize] == 0 {
                c_assert!(
                    blk_col == 0,
                    c"blk_col == 0",
                    c"upstream/aom/av1/common/reconintra.c",
                    1862,
                    c"av1_predict_intra_block_facade"
                );
                c_assert!(
                    blk_row == 0,
                    c"blk_row == 0",
                    c"upstream/aom/av1/common/reconintra.c",
                    1863,
                    c"av1_predict_intra_block_facade"
                );
                c_assert!(
                    i32::from(block_size_wide[plane_bsize as usize])
                        == tx_size_wide[tx_size as usize],
                    c"block_size_wide[plane_bsize] == tx_size_wide[tx_size]",
                    c"upstream/aom/av1/common/reconintra.c",
                    1864,
                    c"av1_predict_intra_block_facade"
                );
                c_assert!(
                    i32::from(block_size_high[plane_bsize as usize])
                        == tx_size_high[tx_size as usize],
                    c"block_size_high[plane_bsize] == tx_size_high[tx_size]",
                    c"upstream/aom/av1/common/reconintra.c",
                    1865,
                    c"av1_predict_intra_block_facade"
                );
            }
        }
        let pred_plane = get_cfl_pred_type(plane);
        if !(*xd).cfl.dc_pred_is_cached[pred_plane as usize] {
            av1_predict_intra_block(
                xd,
                seq_params.sb_size,
                i32::from(seq_params.enable_intra_edge_filter),
                pd_width,
                pd_height,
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
            if (*xd).cfl.use_dc_pred_cache {
                cfl_store_dc_pred(xd, dst, pred_plane, tx_size_wide[tx_size as usize]);
                (*xd).cfl.dc_pred_is_cached[pred_plane as usize] = true;
            }
        } else {
            cfl_load_dc_pred(xd, dst, dst_stride, tx_size, pred_plane);
        }
        av1_cfl_predict_block(xd, dst, dst_stride, tx_size, plane);
        return;
    }
    av1_predict_intra_block(
        xd,
        seq_params.sb_size,
        i32::from(seq_params.enable_intra_edge_filter),
        pd_width,
        pd_height,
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

pub extern "C-unwind" fn av1_init_intra_predictors() {
    let _ = predictors();
}

#[inline]
pub(crate) extern "C-unwind" fn av1_is_directional_mode(mode: PREDICTION_MODE) -> i32 {
    i32::from(core::is_directional_mode(mode))
}

// SAFETY: caller guarantees `cm` points to a valid `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_allow_intrabc(cm: *const AV1_COMMON) -> i32 {
    let cm = &*cm;
    core::allow_intrabc(
        cm.current_frame.frame_type,
        cm.features.allow_screen_content_tools,
        cm.features.allow_intrabc,
    )
}

// SAFETY: caller guarantees `cm`, `cm.seq_params`, and `mbmi` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_filter_intra_allowed(
    cm: *const AV1_COMMON,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    core::filter_intra_allowed((*(*cm).seq_params).enable_filter_intra, &*mbmi)
}

// SAFETY: caller guarantees `cm` and `cm.seq_params` are valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_filter_intra_allowed_bsize(
    cm: *const AV1_COMMON,
    bs: BLOCK_SIZE,
) -> i32 {
    core::filter_intra_allowed_bsize((*(*cm).seq_params).enable_filter_intra, bs)
}

#[inline]
pub(crate) extern "C-unwind" fn av1_use_angle_delta(bsize: BLOCK_SIZE) -> i32 {
    core::use_angle_delta(bsize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dr_prediction_z1_z2_z3_expected_outputs_8bit_and_12bit() {
        // 45-degree angle (Z1: dx = 64, dy = 1, no upsampling):
        // Row r, col c reads above[c + r + 1] (clamped at above[bw + bh - 1] = above[7]).
        let above8 = [10u8, 20, 30, 40, 50, 60, 70, 80];
        let mut dst8 = [MaybeUninit::<u8>::uninit(); 4 * 4];
        unsafe {
            dr_prediction_z1_raw(dst8.as_mut_ptr().cast(), 4, 4, 4, above8.as_ptr(), 0, 64, 1);
            let out: Vec<u8> = dst8.iter().map(|v| v.assume_init()).collect();
            assert_eq!(
                out,
                vec![
                    20, 30, 40, 50, // r=0: above[1..5]
                    30, 40, 50, 60, // r=1: above[2..6]
                    40, 50, 60, 70, // r=2: above[3..7]
                    50, 60, 70, 80, // r=3: above[4..8]
                ]
            );
        }

        // 135-degree angle (Z2: dx = 64, dy = 64, no upsampling):
        // Main diagonal (r == c) samples corner above[-1] == left[-1] == 99.
        // Above diagonal (c > r) samples above[c - r - 1]; below (r > c) samples left[r - c - 1].
        let above_buf = [99u8, 10, 20, 30, 40];
        let left_buf = [99u8, 110, 120, 130, 140];
        let mut dst_z2 = [MaybeUninit::<u8>::uninit(); 4 * 4];
        unsafe {
            dr_prediction_z2_raw(
                dst_z2.as_mut_ptr().cast(),
                4,
                4,
                4,
                above_buf.as_ptr().add(1),
                left_buf.as_ptr().add(1),
                0,
                0,
                64,
                64,
            );
            let out: Vec<u8> = dst_z2.iter().map(|v| v.assume_init()).collect();
            assert_eq!(
                out,
                vec![
                    99, 10, 20, 30, // r=0
                    110, 99, 10, 20, // r=1
                    120, 110, 99, 10, // r=2
                    130, 120, 110, 99, // r=3
                ]
            );
        }

        // 225-degree angle (Z3: dx = 1, dy = 64, no upsampling):
        // Row r, col c reads left[r + c + 1].
        let left16 = [100u16, 500, 1000, 1500, 2000, 2500, 3000, 4095];
        let mut dst16 = [MaybeUninit::<u16>::uninit(); 4 * 4];
        unsafe {
            dr_prediction_z3_raw(
                dst16.as_mut_ptr().cast(),
                4,
                4,
                4,
                left16.as_ptr(),
                0,
                1,
                64,
            );
            let out: Vec<u16> = dst16.iter().map(|v| v.assume_init()).collect();
            assert_eq!(
                out,
                vec![
                    500, 1000, 1500, 2000, // r=0
                    1000, 1500, 2000, 2500, // r=1
                    1500, 2000, 2500, 3000, // r=2
                    2000, 2500, 3000, 4095, // r=3
                ]
            );
        }
    }

    #[test]
    fn filter_intra_predictor_and_edge_filter_upsample() {
        // Constant 100 boundary -> every tap set sums to 16, so all filter-intra modes output 100.
        let above = [100u8; 5]; // [-1..4]
        let left = [100u8; 4];
        let mut dst = [MaybeUninit::<u8>::uninit(); 4 * 4];
        for mode in 0..5 {
            unsafe {
                filter_intra_predictor_raw(
                    dst.as_mut_ptr().cast(),
                    4,
                    TX_4X4 as TX_SIZE,
                    above.as_ptr().add(1),
                    left.as_ptr(),
                    mode,
                    8,
                );
                for px in &dst {
                    assert_eq!(px.assume_init(), 100);
                }
            }
        }

        // Edge filter strength 1 ([0, 4, 8, 4, 0] / 16) on step [0, 0, 16, 16, 16]:
        // index 0 stays 0; index 1: (4*0 + 8*0 + 4*16 + 8) >> 4 = 4;
        // index 2: (4*0 + 8*16 + 4*16 + 8) >> 4 = 12; index 3,4: 16.
        let mut edge8 = [0u8, 0, 16, 16, 16];
        core::filter_intra_edge(&mut edge8, 1);
        assert_eq!(edge8, [0, 4, 12, 16, 16]);

        // Edge filter strength 3 ([2, 4, 4, 4, 2] / 16) on 12-bit step
        let mut edge16 = [0u16, 0, 1600, 1600, 1600];
        core::filter_intra_edge(&mut edge16, 3);
        // index 1: (2*0 + 4*0 + 4*0 + 4*1600 + 2*1600 + 8) >> 4 = 600
        // index 2: (2*0 + 4*0 + 4*1600 + 4*1600 + 2*1600 + 8) >> 4 = 1000
        // index 3: (2*0 + 4*1600 + 4*1600 + 4*1600 + 2*1600 + 8) >> 4 = 1400
        // index 4: (2*1600 + 4*1600 + 4*1600 + 4*1600 + 2*1600 + 8) >> 4 = 1600
        assert_eq!(edge16, [0, 600, 1000, 1400, 1600]);

        // Upsample intra edge on linear ramp [0, 16, 32, 48, 64] (p[-1]=0, p[0..4]=[16, 32, 48, 64])
        let mut up_buf = [MaybeUninit::<u8>::uninit(); 16];
        up_buf[1].write(0); // p[-1]
        up_buf[2].write(16); // p[0]
        up_buf[3].write(32); // p[1]
        up_buf[4].write(48); // p[2]
        up_buf[5].write(64); // p[3]
        unsafe {
            let p = up_buf.as_mut_ptr().add(2).cast::<u8>();
            upsample_intra_edge_raw(p, 4, 8);
            let vals: Vec<u8> = up_buf[0..9].iter().map(|v| v.assume_init()).collect();
            // p[-2]=0, p[-1]=7 (-(0)+9*0+9*16-32+8 >> 4 = 120>>4 = 7), p[0]=16,
            // p[1]=24 (-(0)+9*16+9*32-48+8 >> 4 = 392>>4 = 24), p[2]=32,
            // p[3]=40 (-(16)+9*32+9*48-64+8 >> 4 = 648>>4 = 40), p[4]=48,
            // p[5]=57 (-(32)+9*48+9*64-64+8 >> 4 = 920>>4 = 57), p[6]=64
            assert_eq!(vals, vec![0, 7, 16, 24, 32, 40, 48, 57, 64]);
        }
    }

    #[test]
    fn has_top_right_bottom_left_and_edge_filter_strength_helpers() {
        assert_eq!(core::intra_edge_filter_strength(4, 4, 0, 0), 0);
        assert_eq!(core::intra_edge_filter_strength(4, 4, 56, 0), 1);
        assert_eq!(core::intra_edge_filter_strength(16, 16, 32, 0), 3);
        assert_eq!(core::intra_edge_filter_strength(4, 4, 64, 1), 2);
        assert_eq!(core::use_intra_edge_upsample(4, 4, 20, 0), 1);
        assert_eq!(core::use_intra_edge_upsample(4, 4, 40, 0), 0);
        assert_eq!(core::use_intra_edge_upsample(8, 8, 20, 1), 0);
        assert_eq!(core::scale_chroma_bsize(BLOCK_4X4, 1, 1), BLOCK_8X8);
        assert_eq!(core::scale_chroma_bsize(BLOCK_4X4, 1, 0), BLOCK_8X4);
        assert_eq!(core::scale_chroma_bsize(BLOCK_4X4, 0, 1), BLOCK_4X8);
        assert_eq!(
            core::has_top_right(
                BLOCK_64X64,
                BLOCK_8X8,
                0,
                0,
                true,
                true,
                PARTITION_NONE as PARTITION_TYPE,
                TX_8X8 as TX_SIZE,
                0,
                0,
                0,
                0
            ),
            1
        );
        assert_eq!(
            core::has_bottom_left(
                BLOCK_64X64,
                BLOCK_8X8,
                0,
                0,
                true,
                true,
                PARTITION_NONE as PARTITION_TYPE,
                TX_8X8 as TX_SIZE,
                0,
                0,
                0,
                0
            ),
            1
        );
    }

    #[test]
    fn init_intra_predictors_populates_rtcd_tables_without_prior_rtcd_call() {
        av1_init_intra_predictors();
        let table = predictors();
        assert!(table.pred[V_PRED as usize][TX_4X4 as usize].is_some());
        assert!(table.pred[H_PRED as usize][TX_8X8 as usize].is_some());
        assert!(table.pred[PAETH_PRED as usize][TX_16X16 as usize].is_some());
        assert!(table.dc_pred[1][1][TX_4X4 as usize].is_some());
        assert!(table.pred_high[V_PRED as usize][TX_4X4 as usize].is_some());
        assert!(table.dc_pred_high[1][1][TX_4X4 as usize].is_some());
    }
}
