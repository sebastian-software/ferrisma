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
use std::sync::{LazyLock, OnceLock};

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
        NEED_BOTTOMLEFT, NEED_LEFT, NUM_INTRA_NEIGHBOUR_PIXELS,
    };

    pub(super) const EDGE_OFFSET: usize = 16;
    /// The most samples behind `EDGE_OFFSET` that a directional predictor may use.
    pub(super) const MAX_NEIGHBOR: usize = NUM_INTRA_NEIGHBOUR_PIXELS as usize - EDGE_OFFSET;
    /// The most samples an edge filter gets: the corner and two sides of the largest transform.
    pub(super) const MAX_EDGE_FILTER_PX: usize = 2 * MAX_TX_SIZE as usize + 1;
    /// 16 samples more than in C, for the look-ahead of the SSE4.1 edge filter.
    pub(super) const NEIGHBOR_BUF_LEN: usize = NUM_INTRA_NEIGHBOUR_PIXELS as usize + 16;

    // The SSE4.1 edge filter works in steps of 8 samples and loads up to 24 samples past the last
    // step. It starts at the corner, one sample in front of `EDGE_OFFSET`.
    const _: () = assert!(
        EDGE_OFFSET - 1 + (MAX_EDGE_FILTER_PX - 1).next_multiple_of(8) + 24 <= NEIGHBOR_BUF_LEN
    );

    pub(super) trait ReconPixel: Copy + Default {
        const IS_HIGHBD: bool;
        fn to_i32(self) -> i32;
        fn from_i32(v: i32) -> Self;
        fn from_u16(v: u16) -> Self;
        fn clip(v: i32, bd: i32) -> Self;
        fn default_corner(bd: i32) -> Self;
    }

    impl ReconPixel for u8 {
        const IS_HIGHBD: bool = false;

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
        const IS_HIGHBD: bool = true;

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

    #[inline]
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
enum PredEntry<F: Copy + 'static> {
    None,
    Rtcd(&'static LazyLock<F>),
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
        PredEntry::Rtcd(&aom_v_predictor_4x4),
        PredEntry::Rtcd(&aom_v_predictor_8x8),
        PredEntry::Rtcd(&aom_v_predictor_16x16),
        PredEntry::Rtcd(&aom_v_predictor_32x32),
        PredEntry::Rtcd(&aom_v_predictor_64x64),
        PredEntry::Rtcd(&aom_v_predictor_4x8),
        PredEntry::Rtcd(&aom_v_predictor_8x4),
        PredEntry::Rtcd(&aom_v_predictor_8x16),
        PredEntry::Rtcd(&aom_v_predictor_16x8),
        PredEntry::Rtcd(&aom_v_predictor_16x32),
        PredEntry::Rtcd(&aom_v_predictor_32x16),
        PredEntry::Rtcd(&aom_v_predictor_32x64),
        PredEntry::Rtcd(&aom_v_predictor_64x32),
        PredEntry::Rtcd(&aom_v_predictor_4x16),
        PredEntry::Rtcd(&aom_v_predictor_16x4),
        PredEntry::Rtcd(&aom_v_predictor_8x32),
        PredEntry::Rtcd(&aom_v_predictor_32x8),
        PredEntry::Rtcd(&aom_v_predictor_16x64),
        PredEntry::Rtcd(&aom_v_predictor_64x16),
    ];
    specs.pred[H_PRED as usize] = [
        PredEntry::Rtcd(&aom_h_predictor_4x4),
        PredEntry::Rtcd(&aom_h_predictor_8x8),
        PredEntry::Rtcd(&aom_h_predictor_16x16),
        PredEntry::Rtcd(&aom_h_predictor_32x32),
        PredEntry::Rtcd(&aom_h_predictor_64x64),
        PredEntry::Rtcd(&aom_h_predictor_4x8),
        PredEntry::Rtcd(&aom_h_predictor_8x4),
        PredEntry::Rtcd(&aom_h_predictor_8x16),
        PredEntry::Rtcd(&aom_h_predictor_16x8),
        PredEntry::Rtcd(&aom_h_predictor_16x32),
        PredEntry::Rtcd(&aom_h_predictor_32x16),
        PredEntry::Rtcd(&aom_h_predictor_32x64),
        PredEntry::Rtcd(&aom_h_predictor_64x32),
        PredEntry::Rtcd(&aom_h_predictor_4x16),
        PredEntry::Rtcd(&aom_h_predictor_16x4),
        PredEntry::Rtcd(&aom_h_predictor_8x32),
        PredEntry::Rtcd(&aom_h_predictor_32x8),
        PredEntry::Rtcd(&aom_h_predictor_16x64),
        PredEntry::Rtcd(&aom_h_predictor_64x16),
    ];
    specs.pred[PAETH_PRED as usize] = [
        PredEntry::Rtcd(&aom_paeth_predictor_4x4),
        PredEntry::Rtcd(&aom_paeth_predictor_8x8),
        PredEntry::Rtcd(&aom_paeth_predictor_16x16),
        PredEntry::Rtcd(&aom_paeth_predictor_32x32),
        PredEntry::Rtcd(&aom_paeth_predictor_64x64),
        PredEntry::Rtcd(&aom_paeth_predictor_4x8),
        PredEntry::Rtcd(&aom_paeth_predictor_8x4),
        PredEntry::Rtcd(&aom_paeth_predictor_8x16),
        PredEntry::Rtcd(&aom_paeth_predictor_16x8),
        PredEntry::Rtcd(&aom_paeth_predictor_16x32),
        PredEntry::Rtcd(&aom_paeth_predictor_32x16),
        PredEntry::Rtcd(&aom_paeth_predictor_32x64),
        PredEntry::Rtcd(&aom_paeth_predictor_64x32),
        PredEntry::Rtcd(&aom_paeth_predictor_4x16),
        PredEntry::Rtcd(&aom_paeth_predictor_16x4),
        PredEntry::Rtcd(&aom_paeth_predictor_8x32),
        PredEntry::Rtcd(&aom_paeth_predictor_32x8),
        PredEntry::Rtcd(&aom_paeth_predictor_16x64),
        PredEntry::Rtcd(&aom_paeth_predictor_64x16),
    ];
    specs.pred[SMOOTH_PRED as usize] = [
        PredEntry::Rtcd(&aom_smooth_predictor_4x4),
        PredEntry::Rtcd(&aom_smooth_predictor_8x8),
        PredEntry::Rtcd(&aom_smooth_predictor_16x16),
        PredEntry::Rtcd(&aom_smooth_predictor_32x32),
        PredEntry::Rtcd(&aom_smooth_predictor_64x64),
        PredEntry::Rtcd(&aom_smooth_predictor_4x8),
        PredEntry::Rtcd(&aom_smooth_predictor_8x4),
        PredEntry::Rtcd(&aom_smooth_predictor_8x16),
        PredEntry::Rtcd(&aom_smooth_predictor_16x8),
        PredEntry::Rtcd(&aom_smooth_predictor_16x32),
        PredEntry::Rtcd(&aom_smooth_predictor_32x16),
        PredEntry::Rtcd(&aom_smooth_predictor_32x64),
        PredEntry::Rtcd(&aom_smooth_predictor_64x32),
        PredEntry::Rtcd(&aom_smooth_predictor_4x16),
        PredEntry::Rtcd(&aom_smooth_predictor_16x4),
        PredEntry::Rtcd(&aom_smooth_predictor_8x32),
        PredEntry::Rtcd(&aom_smooth_predictor_32x8),
        PredEntry::Rtcd(&aom_smooth_predictor_16x64),
        PredEntry::Rtcd(&aom_smooth_predictor_64x16),
    ];
    specs.pred[SMOOTH_V_PRED as usize] = [
        PredEntry::Rtcd(&aom_smooth_v_predictor_4x4),
        PredEntry::Rtcd(&aom_smooth_v_predictor_8x8),
        PredEntry::Rtcd(&aom_smooth_v_predictor_16x16),
        PredEntry::Rtcd(&aom_smooth_v_predictor_32x32),
        PredEntry::Rtcd(&aom_smooth_v_predictor_64x64),
        PredEntry::Rtcd(&aom_smooth_v_predictor_4x8),
        PredEntry::Rtcd(&aom_smooth_v_predictor_8x4),
        PredEntry::Rtcd(&aom_smooth_v_predictor_8x16),
        PredEntry::Rtcd(&aom_smooth_v_predictor_16x8),
        PredEntry::Rtcd(&aom_smooth_v_predictor_16x32),
        PredEntry::Rtcd(&aom_smooth_v_predictor_32x16),
        PredEntry::Rtcd(&aom_smooth_v_predictor_32x64),
        PredEntry::Rtcd(&aom_smooth_v_predictor_64x32),
        PredEntry::Rtcd(&aom_smooth_v_predictor_4x16),
        PredEntry::Rtcd(&aom_smooth_v_predictor_16x4),
        PredEntry::Rtcd(&aom_smooth_v_predictor_8x32),
        PredEntry::Rtcd(&aom_smooth_v_predictor_32x8),
        PredEntry::Rtcd(&aom_smooth_v_predictor_16x64),
        PredEntry::Rtcd(&aom_smooth_v_predictor_64x16),
    ];
    specs.pred[SMOOTH_H_PRED as usize] = [
        PredEntry::Rtcd(&aom_smooth_h_predictor_4x4),
        PredEntry::Rtcd(&aom_smooth_h_predictor_8x8),
        PredEntry::Rtcd(&aom_smooth_h_predictor_16x16),
        PredEntry::Rtcd(&aom_smooth_h_predictor_32x32),
        PredEntry::Rtcd(&aom_smooth_h_predictor_64x64),
        PredEntry::Rtcd(&aom_smooth_h_predictor_4x8),
        PredEntry::Rtcd(&aom_smooth_h_predictor_8x4),
        PredEntry::Rtcd(&aom_smooth_h_predictor_8x16),
        PredEntry::Rtcd(&aom_smooth_h_predictor_16x8),
        PredEntry::Rtcd(&aom_smooth_h_predictor_16x32),
        PredEntry::Rtcd(&aom_smooth_h_predictor_32x16),
        PredEntry::Rtcd(&aom_smooth_h_predictor_32x64),
        PredEntry::Rtcd(&aom_smooth_h_predictor_64x32),
        PredEntry::Rtcd(&aom_smooth_h_predictor_4x16),
        PredEntry::Rtcd(&aom_smooth_h_predictor_16x4),
        PredEntry::Rtcd(&aom_smooth_h_predictor_8x32),
        PredEntry::Rtcd(&aom_smooth_h_predictor_32x8),
        PredEntry::Rtcd(&aom_smooth_h_predictor_16x64),
        PredEntry::Rtcd(&aom_smooth_h_predictor_64x16),
    ];
    specs.dc_pred[0][0] = [
        PredEntry::Rtcd(&aom_dc_128_predictor_4x4),
        PredEntry::Rtcd(&aom_dc_128_predictor_8x8),
        PredEntry::Rtcd(&aom_dc_128_predictor_16x16),
        PredEntry::Rtcd(&aom_dc_128_predictor_32x32),
        PredEntry::Rtcd(&aom_dc_128_predictor_64x64),
        PredEntry::Rtcd(&aom_dc_128_predictor_4x8),
        PredEntry::Rtcd(&aom_dc_128_predictor_8x4),
        PredEntry::Rtcd(&aom_dc_128_predictor_8x16),
        PredEntry::Rtcd(&aom_dc_128_predictor_16x8),
        PredEntry::Rtcd(&aom_dc_128_predictor_16x32),
        PredEntry::Rtcd(&aom_dc_128_predictor_32x16),
        PredEntry::Rtcd(&aom_dc_128_predictor_32x64),
        PredEntry::Rtcd(&aom_dc_128_predictor_64x32),
        PredEntry::Rtcd(&aom_dc_128_predictor_4x16),
        PredEntry::Rtcd(&aom_dc_128_predictor_16x4),
        PredEntry::Rtcd(&aom_dc_128_predictor_8x32),
        PredEntry::Rtcd(&aom_dc_128_predictor_32x8),
        PredEntry::Rtcd(&aom_dc_128_predictor_16x64),
        PredEntry::Rtcd(&aom_dc_128_predictor_64x16),
    ];
    specs.dc_pred[0][1] = [
        PredEntry::Rtcd(&aom_dc_top_predictor_4x4),
        PredEntry::Rtcd(&aom_dc_top_predictor_8x8),
        PredEntry::Rtcd(&aom_dc_top_predictor_16x16),
        PredEntry::Rtcd(&aom_dc_top_predictor_32x32),
        PredEntry::Rtcd(&aom_dc_top_predictor_64x64),
        PredEntry::Rtcd(&aom_dc_top_predictor_4x8),
        PredEntry::Rtcd(&aom_dc_top_predictor_8x4),
        PredEntry::Rtcd(&aom_dc_top_predictor_8x16),
        PredEntry::Rtcd(&aom_dc_top_predictor_16x8),
        PredEntry::Rtcd(&aom_dc_top_predictor_16x32),
        PredEntry::Rtcd(&aom_dc_top_predictor_32x16),
        PredEntry::Rtcd(&aom_dc_top_predictor_32x64),
        PredEntry::Rtcd(&aom_dc_top_predictor_64x32),
        PredEntry::Rtcd(&aom_dc_top_predictor_4x16),
        PredEntry::Rtcd(&aom_dc_top_predictor_16x4),
        PredEntry::Rtcd(&aom_dc_top_predictor_8x32),
        PredEntry::Rtcd(&aom_dc_top_predictor_32x8),
        PredEntry::Rtcd(&aom_dc_top_predictor_16x64),
        PredEntry::Rtcd(&aom_dc_top_predictor_64x16),
    ];
    specs.dc_pred[1][0] = [
        PredEntry::Rtcd(&aom_dc_left_predictor_4x4),
        PredEntry::Rtcd(&aom_dc_left_predictor_8x8),
        PredEntry::Rtcd(&aom_dc_left_predictor_16x16),
        PredEntry::Rtcd(&aom_dc_left_predictor_32x32),
        PredEntry::Rtcd(&aom_dc_left_predictor_64x64),
        PredEntry::Rtcd(&aom_dc_left_predictor_4x8),
        PredEntry::Rtcd(&aom_dc_left_predictor_8x4),
        PredEntry::Rtcd(&aom_dc_left_predictor_8x16),
        PredEntry::Rtcd(&aom_dc_left_predictor_16x8),
        PredEntry::Rtcd(&aom_dc_left_predictor_16x32),
        PredEntry::Rtcd(&aom_dc_left_predictor_32x16),
        PredEntry::Rtcd(&aom_dc_left_predictor_32x64),
        PredEntry::Rtcd(&aom_dc_left_predictor_64x32),
        PredEntry::Rtcd(&aom_dc_left_predictor_4x16),
        PredEntry::Rtcd(&aom_dc_left_predictor_16x4),
        PredEntry::Rtcd(&aom_dc_left_predictor_8x32),
        PredEntry::Rtcd(&aom_dc_left_predictor_32x8),
        PredEntry::Rtcd(&aom_dc_left_predictor_16x64),
        PredEntry::Rtcd(&aom_dc_left_predictor_64x16),
    ];
    specs.dc_pred[1][1] = [
        PredEntry::Rtcd(&aom_dc_predictor_4x4),
        PredEntry::Rtcd(&aom_dc_predictor_8x8),
        PredEntry::Rtcd(&aom_dc_predictor_16x16),
        PredEntry::Rtcd(&aom_dc_predictor_32x32),
        PredEntry::Rtcd(&aom_dc_predictor_64x64),
        PredEntry::Rtcd(&aom_dc_predictor_4x8),
        PredEntry::Rtcd(&aom_dc_predictor_8x4),
        PredEntry::Rtcd(&aom_dc_predictor_8x16),
        PredEntry::Rtcd(&aom_dc_predictor_16x8),
        PredEntry::Rtcd(&aom_dc_predictor_16x32),
        PredEntry::Rtcd(&aom_dc_predictor_32x16),
        PredEntry::Rtcd(&aom_dc_predictor_32x64),
        PredEntry::Rtcd(&aom_dc_predictor_64x32),
        PredEntry::Rtcd(&aom_dc_predictor_4x16),
        PredEntry::Rtcd(&aom_dc_predictor_16x4),
        PredEntry::Rtcd(&aom_dc_predictor_8x32),
        PredEntry::Rtcd(&aom_dc_predictor_32x8),
        PredEntry::Rtcd(&aom_dc_predictor_16x64),
        PredEntry::Rtcd(&aom_dc_predictor_64x16),
    ];
    specs.pred_high[V_PRED as usize] = [
        PredEntry::Rtcd(&aom_highbd_v_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_v_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_v_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_v_predictor_32x32),
        PredEntry::Rtcd(&aom_highbd_v_predictor_64x64),
        PredEntry::Rtcd(&aom_highbd_v_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_v_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_v_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_v_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_v_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_v_predictor_32x16),
        PredEntry::Rtcd(&aom_highbd_v_predictor_32x64),
        PredEntry::Rtcd(&aom_highbd_v_predictor_64x32),
        PredEntry::Rtcd(&aom_highbd_v_predictor_4x16),
        PredEntry::Rtcd(&aom_highbd_v_predictor_16x4),
        PredEntry::Rtcd(&aom_highbd_v_predictor_8x32),
        PredEntry::Rtcd(&aom_highbd_v_predictor_32x8),
        PredEntry::Rtcd(&aom_highbd_v_predictor_16x64),
        PredEntry::Rtcd(&aom_highbd_v_predictor_64x16),
    ];
    specs.pred_high[H_PRED as usize] = [
        PredEntry::Rtcd(&aom_highbd_h_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_h_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_h_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_h_predictor_32x32),
        PredEntry::Rtcd(&aom_highbd_h_predictor_64x64),
        PredEntry::Rtcd(&aom_highbd_h_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_h_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_h_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_h_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_h_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_h_predictor_32x16),
        PredEntry::Rtcd(&aom_highbd_h_predictor_32x64),
        PredEntry::Rtcd(&aom_highbd_h_predictor_64x32),
        PredEntry::Rtcd(&aom_highbd_h_predictor_4x16),
        PredEntry::Rtcd(&aom_highbd_h_predictor_16x4),
        PredEntry::Rtcd(&aom_highbd_h_predictor_8x32),
        PredEntry::Rtcd(&aom_highbd_h_predictor_32x8),
        PredEntry::Rtcd(&aom_highbd_h_predictor_16x64),
        PredEntry::Rtcd(&aom_highbd_h_predictor_64x16),
    ];
    specs.pred_high[PAETH_PRED as usize] = [
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_32x32),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_64x64),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_32x16),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_32x64),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_64x32),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_4x16),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_16x4),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_8x32),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_32x8),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_16x64),
        PredEntry::Rtcd(&aom_highbd_paeth_predictor_64x16),
    ];
    specs.pred_high[SMOOTH_PRED as usize] = [
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_32x32),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_64x64),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_32x16),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_32x64),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_64x32),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_4x16),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_16x4),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_8x32),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_32x8),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_16x64),
        PredEntry::Rtcd(&aom_highbd_smooth_predictor_64x16),
    ];
    specs.pred_high[SMOOTH_V_PRED as usize] = [
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_32x32),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_64x64),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_32x16),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_32x64),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_64x32),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_4x16),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_16x4),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_8x32),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_32x8),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_16x64),
        PredEntry::Rtcd(&aom_highbd_smooth_v_predictor_64x16),
    ];
    specs.pred_high[SMOOTH_H_PRED as usize] = [
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_32x32),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_64x64),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_32x16),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_32x64),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_64x32),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_4x16),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_16x4),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_8x32),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_32x8),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_16x64),
        PredEntry::Rtcd(&aom_highbd_smooth_h_predictor_64x16),
    ];
    specs.dc_pred_high[0][0] = [
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_32x32),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_64x64),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_32x16),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_32x64),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_64x32),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_4x16),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_16x4),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_8x32),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_32x8),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_16x64),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_64x16),
    ];
    specs.dc_pred_high[0][1] = [
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_32x32),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_64x64),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_32x16),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_32x64),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_64x32),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_4x16),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_16x4),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_8x32),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_32x8),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_16x64),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_64x16),
    ];
    specs.dc_pred_high[1][0] = [
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_32x32),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_64x64),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_32x16),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_32x64),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_64x32),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_4x16),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_16x4),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_8x32),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_32x8),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_16x64),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_64x16),
    ];
    specs.dc_pred_high[1][1] = [
        PredEntry::Rtcd(&aom_highbd_dc_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_32x32),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_64x64),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_32x16),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_32x64),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_64x32),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_4x16),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_16x4),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_8x32),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_32x8),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_16x64),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_64x16),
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
        PredEntry::Rtcd(&aom_v_predictor_32x32),
        PredEntry::Rtcd(&aom_v_predictor_64x64),
        PredEntry::Rtcd(&aom_v_predictor_4x8),
        PredEntry::Rtcd(&aom_v_predictor_8x4),
        PredEntry::Rtcd(&aom_v_predictor_8x16),
        PredEntry::Rtcd(&aom_v_predictor_16x8),
        PredEntry::Rtcd(&aom_v_predictor_16x32),
        PredEntry::Rtcd(&aom_v_predictor_32x16),
        PredEntry::Rtcd(&aom_v_predictor_32x64),
        PredEntry::Rtcd(&aom_v_predictor_64x32),
        PredEntry::Rtcd(&aom_v_predictor_4x16),
        PredEntry::Rtcd(&aom_v_predictor_16x4),
        PredEntry::Rtcd(&aom_v_predictor_8x32),
        PredEntry::Rtcd(&aom_v_predictor_32x8),
        PredEntry::Rtcd(&aom_v_predictor_16x64),
        PredEntry::Rtcd(&aom_v_predictor_64x16),
    ];
    specs.pred[H_PRED as usize] = [
        PredEntry::Direct(Some(aom_h_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_h_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_h_predictor_16x16_c)),
        PredEntry::Rtcd(&aom_h_predictor_32x32),
        PredEntry::Rtcd(&aom_h_predictor_64x64),
        PredEntry::Rtcd(&aom_h_predictor_4x8),
        PredEntry::Rtcd(&aom_h_predictor_8x4),
        PredEntry::Rtcd(&aom_h_predictor_8x16),
        PredEntry::Rtcd(&aom_h_predictor_16x8),
        PredEntry::Rtcd(&aom_h_predictor_16x32),
        PredEntry::Rtcd(&aom_h_predictor_32x16),
        PredEntry::Rtcd(&aom_h_predictor_32x64),
        PredEntry::Rtcd(&aom_h_predictor_64x32),
        PredEntry::Rtcd(&aom_h_predictor_4x16),
        PredEntry::Rtcd(&aom_h_predictor_16x4),
        PredEntry::Rtcd(&aom_h_predictor_8x32),
        PredEntry::Rtcd(&aom_h_predictor_32x8),
        PredEntry::Rtcd(&aom_h_predictor_16x64),
        PredEntry::Rtcd(&aom_h_predictor_64x16),
    ];
    specs.pred[PAETH_PRED as usize] = [
        PredEntry::Rtcd(&aom_paeth_predictor_4x4),
        PredEntry::Rtcd(&aom_paeth_predictor_8x8),
        PredEntry::Rtcd(&aom_paeth_predictor_16x16),
        PredEntry::Rtcd(&aom_paeth_predictor_32x32),
        PredEntry::Rtcd(&aom_paeth_predictor_64x64),
        PredEntry::Rtcd(&aom_paeth_predictor_4x8),
        PredEntry::Rtcd(&aom_paeth_predictor_8x4),
        PredEntry::Rtcd(&aom_paeth_predictor_8x16),
        PredEntry::Rtcd(&aom_paeth_predictor_16x8),
        PredEntry::Rtcd(&aom_paeth_predictor_16x32),
        PredEntry::Rtcd(&aom_paeth_predictor_32x16),
        PredEntry::Rtcd(&aom_paeth_predictor_32x64),
        PredEntry::Rtcd(&aom_paeth_predictor_64x32),
        PredEntry::Rtcd(&aom_paeth_predictor_4x16),
        PredEntry::Rtcd(&aom_paeth_predictor_16x4),
        PredEntry::Rtcd(&aom_paeth_predictor_8x32),
        PredEntry::Rtcd(&aom_paeth_predictor_32x8),
        PredEntry::Rtcd(&aom_paeth_predictor_16x64),
        PredEntry::Rtcd(&aom_paeth_predictor_64x16),
    ];
    specs.pred[SMOOTH_PRED as usize] = [
        PredEntry::Rtcd(&aom_smooth_predictor_4x4),
        PredEntry::Rtcd(&aom_smooth_predictor_8x8),
        PredEntry::Rtcd(&aom_smooth_predictor_16x16),
        PredEntry::Rtcd(&aom_smooth_predictor_32x32),
        PredEntry::Rtcd(&aom_smooth_predictor_64x64),
        PredEntry::Rtcd(&aom_smooth_predictor_4x8),
        PredEntry::Rtcd(&aom_smooth_predictor_8x4),
        PredEntry::Rtcd(&aom_smooth_predictor_8x16),
        PredEntry::Rtcd(&aom_smooth_predictor_16x8),
        PredEntry::Rtcd(&aom_smooth_predictor_16x32),
        PredEntry::Rtcd(&aom_smooth_predictor_32x16),
        PredEntry::Rtcd(&aom_smooth_predictor_32x64),
        PredEntry::Rtcd(&aom_smooth_predictor_64x32),
        PredEntry::Rtcd(&aom_smooth_predictor_4x16),
        PredEntry::Rtcd(&aom_smooth_predictor_16x4),
        PredEntry::Rtcd(&aom_smooth_predictor_8x32),
        PredEntry::Rtcd(&aom_smooth_predictor_32x8),
        PredEntry::Rtcd(&aom_smooth_predictor_16x64),
        PredEntry::Rtcd(&aom_smooth_predictor_64x16),
    ];
    specs.pred[SMOOTH_V_PRED as usize] = [
        PredEntry::Rtcd(&aom_smooth_v_predictor_4x4),
        PredEntry::Rtcd(&aom_smooth_v_predictor_8x8),
        PredEntry::Rtcd(&aom_smooth_v_predictor_16x16),
        PredEntry::Rtcd(&aom_smooth_v_predictor_32x32),
        PredEntry::Rtcd(&aom_smooth_v_predictor_64x64),
        PredEntry::Rtcd(&aom_smooth_v_predictor_4x8),
        PredEntry::Rtcd(&aom_smooth_v_predictor_8x4),
        PredEntry::Rtcd(&aom_smooth_v_predictor_8x16),
        PredEntry::Rtcd(&aom_smooth_v_predictor_16x8),
        PredEntry::Rtcd(&aom_smooth_v_predictor_16x32),
        PredEntry::Rtcd(&aom_smooth_v_predictor_32x16),
        PredEntry::Rtcd(&aom_smooth_v_predictor_32x64),
        PredEntry::Rtcd(&aom_smooth_v_predictor_64x32),
        PredEntry::Rtcd(&aom_smooth_v_predictor_4x16),
        PredEntry::Rtcd(&aom_smooth_v_predictor_16x4),
        PredEntry::Rtcd(&aom_smooth_v_predictor_8x32),
        PredEntry::Rtcd(&aom_smooth_v_predictor_32x8),
        PredEntry::Rtcd(&aom_smooth_v_predictor_16x64),
        PredEntry::Rtcd(&aom_smooth_v_predictor_64x16),
    ];
    specs.pred[SMOOTH_H_PRED as usize] = [
        PredEntry::Rtcd(&aom_smooth_h_predictor_4x4),
        PredEntry::Rtcd(&aom_smooth_h_predictor_8x8),
        PredEntry::Rtcd(&aom_smooth_h_predictor_16x16),
        PredEntry::Rtcd(&aom_smooth_h_predictor_32x32),
        PredEntry::Rtcd(&aom_smooth_h_predictor_64x64),
        PredEntry::Rtcd(&aom_smooth_h_predictor_4x8),
        PredEntry::Rtcd(&aom_smooth_h_predictor_8x4),
        PredEntry::Rtcd(&aom_smooth_h_predictor_8x16),
        PredEntry::Rtcd(&aom_smooth_h_predictor_16x8),
        PredEntry::Rtcd(&aom_smooth_h_predictor_16x32),
        PredEntry::Rtcd(&aom_smooth_h_predictor_32x16),
        PredEntry::Rtcd(&aom_smooth_h_predictor_32x64),
        PredEntry::Rtcd(&aom_smooth_h_predictor_64x32),
        PredEntry::Rtcd(&aom_smooth_h_predictor_4x16),
        PredEntry::Rtcd(&aom_smooth_h_predictor_16x4),
        PredEntry::Rtcd(&aom_smooth_h_predictor_8x32),
        PredEntry::Rtcd(&aom_smooth_h_predictor_32x8),
        PredEntry::Rtcd(&aom_smooth_h_predictor_16x64),
        PredEntry::Rtcd(&aom_smooth_h_predictor_64x16),
    ];
    specs.dc_pred[0][0] = [
        PredEntry::Direct(Some(aom_dc_128_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_dc_128_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_dc_128_predictor_16x16_c)),
        PredEntry::Rtcd(&aom_dc_128_predictor_32x32),
        PredEntry::Rtcd(&aom_dc_128_predictor_64x64),
        PredEntry::Rtcd(&aom_dc_128_predictor_4x8),
        PredEntry::Rtcd(&aom_dc_128_predictor_8x4),
        PredEntry::Rtcd(&aom_dc_128_predictor_8x16),
        PredEntry::Rtcd(&aom_dc_128_predictor_16x8),
        PredEntry::Rtcd(&aom_dc_128_predictor_16x32),
        PredEntry::Rtcd(&aom_dc_128_predictor_32x16),
        PredEntry::Rtcd(&aom_dc_128_predictor_32x64),
        PredEntry::Rtcd(&aom_dc_128_predictor_64x32),
        PredEntry::Rtcd(&aom_dc_128_predictor_4x16),
        PredEntry::Rtcd(&aom_dc_128_predictor_16x4),
        PredEntry::Rtcd(&aom_dc_128_predictor_8x32),
        PredEntry::Rtcd(&aom_dc_128_predictor_32x8),
        PredEntry::Rtcd(&aom_dc_128_predictor_16x64),
        PredEntry::Rtcd(&aom_dc_128_predictor_64x16),
    ];
    specs.dc_pred[0][1] = [
        PredEntry::Direct(Some(aom_dc_top_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_dc_top_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_dc_top_predictor_16x16_c)),
        PredEntry::Rtcd(&aom_dc_top_predictor_32x32),
        PredEntry::Rtcd(&aom_dc_top_predictor_64x64),
        PredEntry::Rtcd(&aom_dc_top_predictor_4x8),
        PredEntry::Rtcd(&aom_dc_top_predictor_8x4),
        PredEntry::Rtcd(&aom_dc_top_predictor_8x16),
        PredEntry::Rtcd(&aom_dc_top_predictor_16x8),
        PredEntry::Rtcd(&aom_dc_top_predictor_16x32),
        PredEntry::Rtcd(&aom_dc_top_predictor_32x16),
        PredEntry::Rtcd(&aom_dc_top_predictor_32x64),
        PredEntry::Rtcd(&aom_dc_top_predictor_64x32),
        PredEntry::Rtcd(&aom_dc_top_predictor_4x16),
        PredEntry::Rtcd(&aom_dc_top_predictor_16x4),
        PredEntry::Rtcd(&aom_dc_top_predictor_8x32),
        PredEntry::Rtcd(&aom_dc_top_predictor_32x8),
        PredEntry::Rtcd(&aom_dc_top_predictor_16x64),
        PredEntry::Rtcd(&aom_dc_top_predictor_64x16),
    ];
    specs.dc_pred[1][0] = [
        PredEntry::Direct(Some(aom_dc_left_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_dc_left_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_dc_left_predictor_16x16_c)),
        PredEntry::Rtcd(&aom_dc_left_predictor_32x32),
        PredEntry::Rtcd(&aom_dc_left_predictor_64x64),
        PredEntry::Rtcd(&aom_dc_left_predictor_4x8),
        PredEntry::Rtcd(&aom_dc_left_predictor_8x4),
        PredEntry::Rtcd(&aom_dc_left_predictor_8x16),
        PredEntry::Rtcd(&aom_dc_left_predictor_16x8),
        PredEntry::Rtcd(&aom_dc_left_predictor_16x32),
        PredEntry::Rtcd(&aom_dc_left_predictor_32x16),
        PredEntry::Rtcd(&aom_dc_left_predictor_32x64),
        PredEntry::Rtcd(&aom_dc_left_predictor_64x32),
        PredEntry::Rtcd(&aom_dc_left_predictor_4x16),
        PredEntry::Rtcd(&aom_dc_left_predictor_16x4),
        PredEntry::Rtcd(&aom_dc_left_predictor_8x32),
        PredEntry::Rtcd(&aom_dc_left_predictor_32x8),
        PredEntry::Rtcd(&aom_dc_left_predictor_16x64),
        PredEntry::Rtcd(&aom_dc_left_predictor_64x16),
    ];
    specs.dc_pred[1][1] = [
        PredEntry::Direct(Some(aom_dc_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_dc_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_dc_predictor_16x16_c)),
        PredEntry::Rtcd(&aom_dc_predictor_32x32),
        PredEntry::Rtcd(&aom_dc_predictor_64x64),
        PredEntry::Rtcd(&aom_dc_predictor_4x8),
        PredEntry::Rtcd(&aom_dc_predictor_8x4),
        PredEntry::Rtcd(&aom_dc_predictor_8x16),
        PredEntry::Rtcd(&aom_dc_predictor_16x8),
        PredEntry::Rtcd(&aom_dc_predictor_16x32),
        PredEntry::Rtcd(&aom_dc_predictor_32x16),
        PredEntry::Rtcd(&aom_dc_predictor_32x64),
        PredEntry::Rtcd(&aom_dc_predictor_64x32),
        PredEntry::Rtcd(&aom_dc_predictor_4x16),
        PredEntry::Rtcd(&aom_dc_predictor_16x4),
        PredEntry::Rtcd(&aom_dc_predictor_8x32),
        PredEntry::Rtcd(&aom_dc_predictor_32x8),
        PredEntry::Rtcd(&aom_dc_predictor_16x64),
        PredEntry::Rtcd(&aom_dc_predictor_64x16),
    ];
    specs.pred_high[V_PRED as usize] = [
        PredEntry::Direct(Some(aom_highbd_v_predictor_4x4_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_8x8_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_16x16_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_32x32_c)),
        PredEntry::Direct(Some(aom_highbd_v_predictor_64x64_c)),
        PredEntry::Rtcd(&aom_highbd_v_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_v_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_v_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_v_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_v_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_v_predictor_32x16),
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
        PredEntry::Rtcd(&aom_highbd_h_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_h_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_h_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_h_predictor_32x32),
        PredEntry::Direct(Some(aom_highbd_h_predictor_64x64_c)),
        PredEntry::Rtcd(&aom_highbd_h_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_h_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_h_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_h_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_h_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_h_predictor_32x16),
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
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_32x32),
        PredEntry::Direct(Some(aom_highbd_dc_128_predictor_64x64_c)),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_dc_128_predictor_32x16),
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
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_32x32),
        PredEntry::Direct(Some(aom_highbd_dc_top_predictor_64x64_c)),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_dc_top_predictor_32x16),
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
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_4x4),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_8x8),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_16x16),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_32x32),
        PredEntry::Direct(Some(aom_highbd_dc_left_predictor_64x64_c)),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_dc_left_predictor_32x16),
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
        PredEntry::Rtcd(&aom_highbd_dc_predictor_4x8),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_8x4),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_8x16),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_16x8),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_16x32),
        PredEntry::Rtcd(&aom_highbd_dc_predictor_32x16),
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

fn resolve_predictors(specs: IntraPredictorSpecs) -> IntraPredictors {
    let resolve_opt = |entry: PredEntry<intra_pred_fn>| match entry {
        PredEntry::None => None,
        PredEntry::Rtcd(slot) => **slot,
        #[cfg(target_arch = "x86_64")]
        PredEntry::Direct(f) => f,
    };
    let resolve_high = |entry: PredEntry<intra_high_pred_fn>| match entry {
        PredEntry::None => None,
        PredEntry::Rtcd(slot) => **slot,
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
        aom_dsp_rtcd();
        resolve_predictors(specs)
    })
}

mod raw_intra {
    use super::*;
    use crate::av1::common::common_data::tx_size_high;

    pub(super) struct DstRows<T: core::ReconPixel> {
        dst: *mut T,
        stride: isize,
        bw: usize,
        bh: usize,
    }

    pub(super) enum DirCall {
        FilterIntra {
            tx_size: TX_SIZE,
            mode: i32,
        },
        DrZ1 {
            upsample_above: i32,
            dx: i32,
            dy: i32,
        },
        DrZ2 {
            upsample_above: i32,
            upsample_left: i32,
            dx: i32,
            dy: i32,
        },
        DrZ3 {
            upsample_left: i32,
            dx: i32,
            dy: i32,
        },
        Pred {
            mode: usize,
            tx_size: usize,
        },
        DcPred {
            has_left: usize,
            has_top: usize,
            tx_size: usize,
        },
    }

    impl<T: core::ReconPixel> DstRows<T> {
        // SAFETY: caller guarantees `dst` is aligned for `T` and has `bh` writable (possibly
        // uninitialized) rows of `bw` elements separated by `stride` elements.
        #[cfg(test)]
        #[inline]
        pub(super) unsafe fn new(dst: *mut T, stride: isize, bw: usize, bh: usize) -> Self {
            Self {
                dst,
                stride,
                bw,
                bh,
            }
        }

        #[inline]
        pub(super) fn row_mut(&mut self, r: usize) -> &mut [MaybeUninit<T>] {
            assert!(r < self.bh);
            let off = r as isize * self.stride;
            // SAFETY: `r < self.bh` and `DstRows::new` guarantees `bw` writable elements per row.
            unsafe { ::core::slice::from_raw_parts_mut(self.dst.offset(off).cast(), self.bw) }
        }

        #[inline(always)]
        pub(super) fn dispatch_dir(
            &mut self,
            call: DirCall,
            above: &[T; core::NEIGHBOR_BUF_LEN],
            left: &[T; core::NEIGHBOR_BUF_LEN],
            bd: i32,
        ) {
            const MAX_NEIGHBOR: usize = core::MAX_NEIGHBOR;
            assert!(
                !self.dst.is_null()
                    && self.bw > 0
                    && self.bh > 0
                    && (!T::IS_HIGHBD || (8..=12).contains(&bd))
            );
            match call {
                DirCall::Pred { mode, tx_size } => {
                    assert!(
                        tx_size < TX_SIZES_ALL as usize
                            && mode < INTRA_MODES as usize
                            && tx_size_wide[tx_size] as usize <= self.bw
                            && tx_size_high[tx_size] as usize <= self.bh
                    );
                }
                DirCall::DcPred {
                    has_left,
                    has_top,
                    tx_size,
                } => {
                    assert!(
                        tx_size < TX_SIZES_ALL as usize
                            && has_left < 2
                            && has_top < 2
                            && tx_size_wide[tx_size] as usize <= self.bw
                            && tx_size_high[tx_size] as usize <= self.bh
                    );
                }
                DirCall::FilterIntra { tx_size, mode } => {
                    let ts = tx_size as usize;
                    assert!(
                        !T::IS_HIGHBD
                            && ts < TX_SIZES_ALL as usize
                            && (mode as usize) < FILTER_INTRA_MODES as usize
                            && tx_size_wide[ts] as usize <= self.bw
                            && tx_size_high[ts] as usize <= self.bh
                    );
                }
                DirCall::DrZ1 {
                    upsample_above: u,
                    dx,
                    ..
                } => {
                    assert!(
                        (u == 0 || u == 1)
                            && dx > 0
                            && dx <= 1023
                            && self.bw <= 64
                            && self.bh <= 64
                            && ((self.bw + self.bh) << (u as usize)) <= MAX_NEIGHBOR
                    );
                }
                DirCall::DrZ2 {
                    upsample_above: ua,
                    upsample_left: ul,
                    dx,
                    dy,
                } => {
                    assert!(
                        (ua == 0 || ua == 1)
                            && (ul == 0 || ul == 1)
                            && dx > 0
                            && dy > 0
                            && dx <= 1023
                            && dy <= 1023
                            && i64::from(dx) * i64::from(dy) <= 4096
                            && self.bw <= 64
                            && self.bh <= 64
                            && (self.bw << (ua as usize)) <= MAX_NEIGHBOR
                            && (self.bh << (ul as usize)) <= MAX_NEIGHBOR
                    );
                }
                DirCall::DrZ3 {
                    upsample_left: u,
                    dy,
                    ..
                } => {
                    assert!(
                        (u == 0 || u == 1)
                            && dy > 0
                            && dy <= 1023
                            && self.bw <= 64
                            && self.bh <= 64
                            && ((self.bw + self.bh) << (u as usize)) <= MAX_NEIGHBOR
                    );
                }
            }
            let (bw, bh, st) = (self.bw as i32, self.bh as i32, self.stride);
            let (ab, lf) = (
                above.as_ptr().wrapping_add(core::EDGE_OFFSET),
                left.as_ptr().wrapping_add(core::EDGE_OFFSET),
            );
            let d = self.dst;
            let (d16, a16, l16) = (d.cast::<u16>(), ab.cast::<u16>(), lf.cast::<u16>());
            let (d8, a8, l8) = (d.cast::<u8>(), ab.cast::<u8>(), lf.cast::<u8>());
            enum DirDispatch {
                HbdZ1(
                    unsafe extern "C-unwind" fn(
                        *mut u16,
                        isize,
                        i32,
                        i32,
                        *const u16,
                        *const u16,
                        i32,
                        i32,
                        i32,
                        i32,
                    ),
                    i32,
                    i32,
                    i32,
                ),
                HbdZ2(
                    unsafe extern "C-unwind" fn(
                        *mut u16,
                        isize,
                        i32,
                        i32,
                        *const u16,
                        *const u16,
                        i32,
                        i32,
                        i32,
                        i32,
                        i32,
                    ),
                    i32,
                    i32,
                    i32,
                    i32,
                ),
                HbdPred(unsafe extern "C-unwind" fn(*mut u16, isize, *const u16, *const u16, i32)),
                LbdFi(
                    unsafe extern "C-unwind" fn(*mut u8, isize, TX_SIZE, *const u8, *const u8, i32),
                    TX_SIZE,
                    i32,
                ),
                LbdZ1(
                    unsafe extern "C-unwind" fn(
                        *mut u8,
                        isize,
                        i32,
                        i32,
                        *const u8,
                        *const u8,
                        i32,
                        i32,
                        i32,
                    ),
                    i32,
                    i32,
                    i32,
                ),
                LbdZ2(
                    unsafe extern "C-unwind" fn(
                        *mut u8,
                        isize,
                        i32,
                        i32,
                        *const u8,
                        *const u8,
                        i32,
                        i32,
                        i32,
                        i32,
                    ),
                    i32,
                    i32,
                    i32,
                    i32,
                ),
                LbdPred(unsafe extern "C-unwind" fn(*mut u8, isize, *const u8, *const u8)),
            }
            let disp = if T::IS_HIGHBD {
                match call {
                    DirCall::DrZ1 {
                        upsample_above: u,
                        dx,
                        dy,
                    } => DirDispatch::HbdZ1(
                        av1_highbd_dr_prediction_z1.expect("non-null"),
                        u,
                        dx,
                        dy,
                    ),
                    DirCall::DrZ2 {
                        upsample_above: ua,
                        upsample_left: ul,
                        dx,
                        dy,
                    } => DirDispatch::HbdZ2(
                        av1_highbd_dr_prediction_z2.expect("non-null"),
                        ua,
                        ul,
                        dx,
                        dy,
                    ),
                    DirCall::DrZ3 {
                        upsample_left: u,
                        dx,
                        dy,
                    } => DirDispatch::HbdZ1(
                        av1_highbd_dr_prediction_z3.expect("non-null"),
                        u,
                        dx,
                        dy,
                    ),
                    DirCall::Pred { mode, tx_size } => DirDispatch::HbdPred(
                        predictors().pred_high[mode][tx_size].expect("non-null"),
                    ),
                    DirCall::DcPred {
                        has_left,
                        has_top,
                        tx_size,
                    } => DirDispatch::HbdPred(
                        predictors().dc_pred_high[has_left][has_top][tx_size].expect("non-null"),
                    ),
                    DirCall::FilterIntra { .. } => unreachable!(),
                }
            } else {
                match call {
                    DirCall::FilterIntra { tx_size, mode } => DirDispatch::LbdFi(
                        av1_filter_intra_predictor.expect("non-null"),
                        tx_size,
                        mode,
                    ),
                    DirCall::DrZ1 {
                        upsample_above: u,
                        dx,
                        dy,
                    } => DirDispatch::LbdZ1(av1_dr_prediction_z1.expect("non-null"), u, dx, dy),
                    DirCall::DrZ2 {
                        upsample_above: ua,
                        upsample_left: ul,
                        dx,
                        dy,
                    } => {
                        DirDispatch::LbdZ2(av1_dr_prediction_z2.expect("non-null"), ua, ul, dx, dy)
                    }
                    DirCall::DrZ3 {
                        upsample_left: u,
                        dx,
                        dy,
                    } => DirDispatch::LbdZ1(av1_dr_prediction_z3.expect("non-null"), u, dx, dy),
                    DirCall::Pred { mode, tx_size } => {
                        DirDispatch::LbdPred(predictors().pred[mode][tx_size].expect("non-null"))
                    }
                    DirCall::DcPred {
                        has_left,
                        has_top,
                        tx_size,
                    } => DirDispatch::LbdPred(
                        predictors().dc_pred[has_left][has_top][tx_size].expect("non-null"),
                    ),
                }
            };
            // SAFETY: `!d.is_null()`, predictor/transform dimensions fit within `(self.bw, self.bh)`
            // per `DstRows::new`, `ab`/`lf` point into `[T; NEIGHBOR_BUF_LEN]` at `EDGE_OFFSET`,
            // `dx`/`dy` and indices were validated above, and RTCD statics are initialized.
            unsafe {
                match disp {
                    DirDispatch::HbdZ1(f, u, dx, dy) => f(d16, st, bw, bh, a16, l16, u, dx, dy, bd),
                    DirDispatch::HbdZ2(f, ua, ul, dx, dy) => {
                        f(d16, st, bw, bh, a16, l16, ua, ul, dx, dy, bd)
                    }
                    DirDispatch::HbdPred(f) => f(d16, st, a16, l16, bd),
                    DirDispatch::LbdFi(f, ts, md) => f(d8, st, ts, a8, l8, md),
                    DirDispatch::LbdZ1(f, u, dx, dy) => f(d8, st, bw, bh, a8, l8, u, dx, dy),
                    DirDispatch::LbdZ2(f, ua, ul, dx, dy) => {
                        f(d8, st, bw, bh, a8, l8, ua, ul, dx, dy)
                    }
                    DirDispatch::LbdPred(f) => f(d8, st, a8, l8),
                }
            }
        }
    }

    pub(super) struct IntraRef<T: core::ReconPixel> {
        ref_0: *const T,
        ref_stride: isize,
        n_top_px: i32,
        n_topright_px: i32,
        n_left_px: i32,
        n_bottomleft_px: i32,
    }

    impl<T: core::ReconPixel> IntraRef<T> {
        #[inline]
        pub(super) fn load_raw_or_fill_val(
            &self,
            left_data: Option<&mut [T; core::NEIGHBOR_BUF_LEN]>,
            txhpx: i32,
            need_left: bool,
            fallback_val: Option<T>,
        ) -> Result<(&[T], Option<T>, Option<T>), T> {
            let (r0, rs) = (self.ref_0, self.ref_stride);
            let (nt, ntr, nl, nbl) = (
                self.n_top_px,
                self.n_topright_px,
                self.n_left_px,
                self.n_bottomleft_px,
            );
            if fallback_val.is_none() && need_left && nl > 0 && nbl > 0 {
                c_assert!(
                    nl == txhpx,
                    c"i == txhpx",
                    c"upstream/aom/av1/common/reconintra.c",
                    1156,
                    c"build_directional_and_filter_intra_predictors"
                );
            }
            let total_top = if fallback_val.is_none() && nt > 0 {
                (nt + ntr.max(0)) as usize
            } else {
                0
            };
            let total_left = if fallback_val.is_none() && need_left && nl > 0 {
                let end = if nbl > 0 {
                    (txhpx + nbl) as usize
                } else {
                    nl as usize
                };
                assert!(core::EDGE_OFFSET + end <= core::NEIGHBOR_BUF_LEN);
                end
            } else {
                0
            };
            let fb_off = fallback_val.map(|def| {
                if need_left {
                    (nt > 0).then_some(-rs)
                } else {
                    (nl > 0).then_some(-1)
                }
                .ok_or(def)
            });
            if let Some(Err(def)) = fb_off {
                return Err(def);
            }
            let fb_ok = fb_off.and_then(|r| r.ok());
            let left_dst = (fb_ok.is_none() && total_left > 0).then(|| {
                &mut left_data.expect("left_data")
                    [core::EDGE_OFFSET..core::EDGE_OFFSET + total_left]
            });
            // SAFETY: `r0` covers the neighbor spans established by `IntraRef`, and
            // `left_dst` was bounds-checked against `left_data`.
            unsafe {
                if let Some(o) = fb_ok {
                    return Err(*r0.offset(o));
                }
                let ab = if total_top > 0 {
                    ::core::slice::from_raw_parts(r0.offset(-rs), total_top)
                } else {
                    &[]
                };
                let (lf, al) = (
                    (nl > 0).then(|| *r0.offset(-1)),
                    (nt > 0 && nl > 0).then(|| *r0.offset(-rs - 1)),
                );
                if let Some(dst) = left_dst {
                    for (i, s) in dst.iter_mut().enumerate() {
                        *s = *r0.offset(-1 + i as isize * rs);
                    }
                }
                Ok((ab, lf, al))
            }
        }
    }

    /// Filters the first `n_px` samples of an edge with `strength`, starting at the corner, or
    /// upsamples them if there is no strength.
    ///
    /// This runs for most directional predictions the encoder tries. Every caller has a fixed
    /// operation, so inlining leaves its checks and one RTCD call, without a list of operations.
    #[inline(always)]
    fn run_edge_op<T: core::ReconPixel>(
        edge: &mut [T; core::NEIGHBOR_BUF_LEN],
        n_px: i32,
        strength: Option<i32>,
        bd: i32,
    ) {
        let start = core::EDGE_OFFSET - usize::from(strength.is_some());
        let max = match strength {
            Some(s) => {
                assert!((0..=3).contains(&s), "invalid edge filter strength");
                core::MAX_EDGE_FILTER_PX
            }
            None => 16,
        };
        assert!(
            n_px >= 0 && n_px as usize <= max,
            "edge has too many samples"
        );
        // The kernels also touch samples in front of `p`, so it is derived from the whole array.
        let p = edge.as_mut_ptr().wrapping_add(start);
        // SAFETY: `p` points into `edge` with `EDGE_OFFSET` samples (or one less) in front of it.
        // Filtering writes at most 16 samples of padding behind the `n_px` samples, and the
        // look-ahead of its loads fits into `edge` per the assertion at `NEIGHBOR_BUF_LEN`.
        // Upsampling at most 16 samples stays within `-2..64`, including the padding that SSE4.1
        // writes. `T` is `u16` exactly when `T::IS_HIGHBD`.
        unsafe {
            match (strength, T::IS_HIGHBD) {
                (Some(s), true) => av1_highbd_filter_intra_edge.unwrap()(p.cast(), n_px, s),
                (Some(s), false) => av1_filter_intra_edge.unwrap()(p.cast(), n_px, s),
                (None, true) => av1_highbd_upsample_intra_edge.unwrap()(p.cast(), n_px, bd),
                (None, false) => av1_upsample_intra_edge.unwrap()(p.cast(), n_px),
            }
        }
    }

    #[inline]
    pub(super) fn apply_edge_filters_and_upsample<T: core::ReconPixel>(
        above: &mut [T; core::NEIGHBOR_BUF_LEN],
        left: &mut [T; core::NEIGHBOR_BUF_LEN],
        plan: &core::EdgeFilterPlan,
        bd: i32,
    ) {
        if let Some((n_px, strength)) = plan.above_filter {
            run_edge_op(above, n_px, Some(strength), bd);
        }
        if let Some((n_px, strength)) = plan.left_filter {
            run_edge_op(left, n_px, Some(strength), bd);
        }
        if let Some(n_px) = plan.upsample_above_n_px {
            run_edge_op(above, n_px, None, bd);
        }
        if let Some(n_px) = plan.upsample_left_n_px {
            run_edge_op(left, n_px, None, bd);
        }
    }

    pub(super) struct BlockEnv {
        xd: *const MACROBLOCKD,
        ref_0: *const u8,
        ref_stride: i32,
        dst: *mut u8,
        dst_stride: i32,
        wpx: i32,
        hpx: i32,
        max_bw: usize,
        max_bh: usize,
    }

    pub(super) enum EntryOp {
        Block(
            *const MACROBLOCKD,
            *const u8,
            i32,
            *mut u8,
            i32,
            i32,
            i32,
            TX_SIZE,
        ),
        Facade(*const AV1_COMMON, *mut MACROBLOCKD, i32, i32, i32),
    }

    pub(super) enum EntryEnv {
        Block(BlockEnv),
        Facade(FacadeEnv),
    }

    fn facade_dst_offset(
        xd: &MACROBLOCKD,
        plane: i32,
        blk_col: i32,
        blk_row: i32,
    ) -> (*mut u8, isize) {
        let pd = &xd.plane[plane as usize];
        (
            pd.dst.buf,
            (blk_row as isize * pd.dst.stride as isize + blk_col as isize) << MI_SIZE_LOG2,
        )
    }

    impl EntryEnv {
        // SAFETY: caller guarantees all raw pointers in `op` satisfy `av1_predict_intra_block` or `av1_predict_intra_block_facade`.
        #[inline]
        pub(super) unsafe fn new(op: EntryOp) -> Self {
            match op {
                EntryOp::Block(xd, r0, rs, d, ds, w, h, ts) => {
                    let (tw, th) = core::tx_dims(ts);
                    Self::Block(BlockEnv {
                        xd,
                        ref_0: r0,
                        ref_stride: rs,
                        dst: d,
                        dst_stride: ds,
                        wpx: w,
                        hpx: h,
                        max_bw: tw as usize,
                        max_bh: th as usize,
                    })
                }
                EntryOp::Facade(cm, xd, pl, bc, br) => {
                    let (xr, mbmi, seq) = (&*xd, &**(*xd).mi, &*(*cm).seq_params);
                    let (buf, off) = facade_dst_offset(xr, pl, bc, br);
                    Self::Facade(FacadeEnv {
                        xd,
                        dst: buf.wrapping_offset(off),
                        info: extract_facade_info(
                            mbmi,
                            &xr.plane[pl as usize],
                            seq,
                            &xr.lossless,
                            &xr.cfl,
                            pl,
                        ),
                    })
                }
            }
        }
    }

    impl BlockEnv {
        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub(super) fn run_block(
            &mut self,
            sb_size: BLOCK_SIZE,
            enable_intra_edge_filter: i32,
            wpx: i32,
            hpx: i32,
            tx_size: TX_SIZE,
            mode: PREDICTION_MODE,
            angle_delta: i32,
            use_palette: i32,
            filter_intra_mode: FILTER_INTRA_MODE,
            col_off: i32,
            row_off: i32,
            plane: i32,
        ) {
            let (txwpx, txhpx) = core::tx_dims(tx_size);
            let (bw, bh) = (txwpx as usize, txhpx as usize);
            c_assert!(
                (mode as i32) < INTRA_MODES as i32,
                c"mode < INTRA_MODES",
                c"upstream/aom/av1/common/reconintra.c",
                1703,
                c"av1_predict_intra_block"
            );
            let (xd, ref_0, rs, dst, ds) = (
                self.xd,
                self.ref_0,
                self.ref_stride,
                self.dst,
                self.dst_stride,
            );
            assert!(
                !xd.is_null()
                    && !ref_0.is_null()
                    && !dst.is_null()
                    && (0..MAX_MB_PLANE as i32).contains(&plane)
                    && wpx == self.wpx
                    && hpx == self.hpx
                    && wpx > 0
                    && hpx > 0
                    && bw <= self.max_bw
                    && bh <= self.max_bh
                    && col_off >= 0
                    && row_off >= 0
            );
            let x64 = i64::from(col_off) << MI_SIZE_LOG2;
            let y64 = i64::from(row_off) << MI_SIZE_LOG2;
            assert!(x64 + bw as i64 <= i64::from(wpx) && y64 + bh as i64 <= i64::from(hpx));
            let (x, y) = (x64 as usize, y64 as usize);
            let pi = usize::from(plane != 0);
            let map_len = (use_palette != 0).then(|| {
                (y + bh)
                    .checked_mul(wpx as usize)
                    .expect("palette map overflow")
            });
            let pal_base = map_len.map(|len| (pi, len));
            // SAFETY: non-null `xd`, `*xd.mi`, neighbor pointers, and palette map bounds were validated above.
            let (is_hbd, xd_ref, mbmi, ap, lp, pm_ptr, pm_off) = unsafe {
                let xr = &*xd;
                let (ap, lp) = if plane == 0 {
                    (xr.above_mbmi, xr.left_mbmi)
                } else {
                    (xr.chroma_above_mbmi, xr.chroma_left_mbmi)
                };
                (
                    is_cur_buf_hbd(xd) != 0,
                    xr,
                    &**xr.mi,
                    ap.as_ref(),
                    lp.as_ref(),
                    xr.plane[pi].color_index_map,
                    xr.color_index_map_offset[pi] as isize,
                )
            };
            let pal_map = pal_base.map(|(_, len)| {
                assert!(!pm_ptr.is_null());
                // SAFETY: `pm_ptr` is non-null and covers `len` elements at `pm_off` per `EntryEnv::new`.
                unsafe { ::core::slice::from_raw_parts(pm_ptr.offset(pm_off), len) }
            });
            let (am, lm) = (ap, lp);
            let bd = xd_ref.bd;
            if let Some(map) = pal_map {
                let ps = (plane * PALETTE_MAX_SIZE) as usize;
                let pal =
                    &mbmi.palette_mode_info.palette_colors[ps..ps + PALETTE_MAX_SIZE as usize];
                if is_hbd {
                    let mut d = DstRows {
                        dst: ((dst as usize) << 1) as *mut u16,
                        stride: ds as isize,
                        bw,
                        bh,
                    };
                    predict_palette_safe(&mut d, map, pal, bw, bh, wpx as usize, x, y);
                } else {
                    let mut d = DstRows {
                        dst,
                        stride: ds as isize,
                        bw,
                        bh,
                    };
                    predict_palette_safe(&mut d, map, pal, bw, bh, wpx as usize, x, y);
                }
                return;
            }
            let plan = core::plan_intra_block(
                xd_ref,
                mbmi,
                am,
                lm,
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
            );
            match plan {
                core::IntraBlockPlan::NonDirectional {
                    n_top_px: nt,
                    n_left_px: nl,
                } => {
                    if is_hbd {
                        let r = IntraRef {
                            ref_0: ((ref_0 as usize) << 1) as *const u16,
                            ref_stride: rs as isize,
                            n_top_px: nt,
                            n_topright_px: -1,
                            n_left_px: nl,
                            n_bottomleft_px: -1,
                        };
                        let mut d = DstRows {
                            dst: ((dst as usize) << 1) as *mut u16,
                            stride: ds as isize,
                            bw,
                            bh,
                        };
                        build_non_directional_safe(&r, &mut d, mode, tx_size, nt, nl, bd);
                    } else {
                        let r = IntraRef {
                            ref_0,
                            ref_stride: rs as isize,
                            n_top_px: nt,
                            n_topright_px: -1,
                            n_left_px: nl,
                            n_bottomleft_px: -1,
                        };
                        let mut d = DstRows {
                            dst,
                            stride: ds as isize,
                            bw,
                            bh,
                        };
                        build_non_directional_safe(&r, &mut d, mode, tx_size, nt, nl, 8);
                    }
                }
                core::IntraBlockPlan::DirectionalOrFilter {
                    p_angle,
                    disable_edge_filter: def,
                    n_top_px: nt,
                    n_topright_px: ntr,
                    n_left_px: nl,
                    n_bottomleft_px: nbl,
                    intra_edge_filter_type: eft,
                } => {
                    if is_hbd {
                        let r = IntraRef {
                            ref_0: ((ref_0 as usize) << 1) as *const u16,
                            ref_stride: rs as isize,
                            n_top_px: nt,
                            n_topright_px: ntr,
                            n_left_px: nl,
                            n_bottomleft_px: nbl,
                        };
                        let mut d = DstRows {
                            dst: ((dst as usize) << 1) as *mut u16,
                            stride: ds as isize,
                            bw,
                            bh,
                        };
                        build_directional_and_filter_safe(
                            &r,
                            &mut d,
                            mode,
                            p_angle,
                            filter_intra_mode,
                            tx_size,
                            def,
                            nt,
                            ntr,
                            nl,
                            nbl,
                            eft,
                            bd,
                        );
                    } else {
                        let r = IntraRef {
                            ref_0,
                            ref_stride: rs as isize,
                            n_top_px: nt,
                            n_topright_px: ntr,
                            n_left_px: nl,
                            n_bottomleft_px: nbl,
                        };
                        let mut d = DstRows {
                            dst,
                            stride: ds as isize,
                            bw,
                            bh,
                        };
                        build_directional_and_filter_safe(
                            &r,
                            &mut d,
                            mode,
                            p_angle,
                            filter_intra_mode,
                            tx_size,
                            def,
                            nt,
                            ntr,
                            nl,
                            nbl,
                            eft,
                            8,
                        );
                    }
                }
            }
        }
    }

    pub(super) struct FacadeEnv {
        xd: *mut MACROBLOCKD,
        dst: *mut u8,
        info: FacadeInfo,
    }

    #[derive(Clone, Copy)]
    pub(super) struct FacadeInfo {
        pub(super) dst_stride: i32,
        pub(super) pd_width: i32,
        pub(super) pd_height: i32,
        #[cfg(debug_assertions)]
        pub(super) subsampling_x: i32,
        #[cfg(debug_assertions)]
        pub(super) subsampling_y: i32,
        #[cfg(debug_assertions)]
        pub(super) bsize: BLOCK_SIZE,
        pub(super) mode: PREDICTION_MODE,
        pub(super) uv_mode: UV_PREDICTION_MODE,
        pub(super) use_palette: i32,
        pub(super) filter_intra_mode: FILTER_INTRA_MODE,
        pub(super) angle_delta: i32,
        pub(super) sb_size: BLOCK_SIZE,
        pub(super) enable_intra_edge_filter: i32,
        #[cfg(debug_assertions)]
        pub(super) lossless: i32,
        pub(super) cfl_is_cached: bool,
        pub(super) cfl_use_cache: bool,
    }

    pub(super) enum CflOp {
        #[cfg(debug_assertions)]
        IsCflAllowed,
        StoreDcPred {
            pred_plane: CFL_PRED_TYPE,
            width: i32,
        },
        LoadDcPred {
            tx_size: TX_SIZE,
            pred_plane: CFL_PRED_TYPE,
        },
        CflPredict {
            plane: i32,
            tx_size: TX_SIZE,
        },
    }

    impl FacadeEnv {
        #[inline]
        pub(super) fn info(&self) -> &FacadeInfo {
            &self.info
        }

        #[inline]
        pub(super) fn predict_intra(
            &mut self,
            plane: i32,
            blk_col: i32,
            blk_row: i32,
            tx_size: TX_SIZE,
        ) {
            let i = &self.info;
            let (tw, th) = core::tx_dims(tx_size);
            let mut blk = BlockEnv {
                xd: self.xd,
                ref_0: self.dst,
                ref_stride: i.dst_stride,
                dst: self.dst,
                dst_stride: i.dst_stride,
                wpx: i.pd_width,
                hpx: i.pd_height,
                max_bw: tw as usize,
                max_bh: th as usize,
            };
            blk.run_block(
                i.sb_size,
                i.enable_intra_edge_filter,
                i.pd_width,
                i.pd_height,
                tx_size,
                i.mode,
                i.angle_delta,
                i.use_palette,
                i.filter_intra_mode,
                blk_col,
                blk_row,
                plane,
            );
        }

        #[cold]
        pub(super) fn cfl_op(&mut self, op: CflOp) -> bool {
            let (xd, d, ds) = (self.xd, self.dst, self.info.dst_stride);
            // SAFETY: `xd` and `d` satisfy `FacadeEnv::new` preconditions.
            unsafe {
                match op {
                    #[cfg(debug_assertions)]
                    CflOp::IsCflAllowed => crate::av1::common::cfl::is_cfl_allowed(xd) != 0,
                    CflOp::StoreDcPred {
                        pred_plane: pp,
                        width: w,
                    } => {
                        cfl_store_dc_pred(xd, d, pp, w);
                        (*xd).cfl.dc_pred_is_cached[pp as usize] = true;
                        true
                    }
                    CflOp::LoadDcPred {
                        tx_size: ts,
                        pred_plane: pp,
                    } => {
                        cfl_load_dc_pred(xd, d, ds, ts, pp);
                        true
                    }
                    CflOp::CflPredict {
                        plane: p,
                        tx_size: ts,
                    } => {
                        av1_cfl_predict_block(xd, d, ds, ts, p);
                        true
                    }
                }
            }
        }
    }

    pub(super) enum ShimOp<T> {
        Z1(*mut T, isize, i32, i32, *const T, i32, i32, i32),
        Z2(
            *mut T,
            isize,
            i32,
            i32,
            *const T,
            *const T,
            i32,
            i32,
            i32,
            i32,
        ),
        Z3(*mut T, isize, i32, i32, *const T, i32, i32, i32),
        Flt(*mut T, i32, i32),
        Up(*mut T, i32, i32),
        Fi(*mut T, isize, TX_SIZE, *const T, *const T, i32),
    }

    pub(super) struct ShimCall<T>(ShimOp<T>);

    impl<T: core::ReconPixel> ShimCall<T> {
        // SAFETY: caller guarantees all raw pointers in `op` satisfy the selected intra-pred shim preconditions.
        #[inline(always)]
        pub(super) unsafe fn new(op: ShimOp<T>) -> Self {
            Self(op)
        }

        #[inline(always)]
        pub(super) fn run(self) {
            use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};
            let mut up_buf = [T::default(); 17];
            enum Span<T: core::ReconPixel> {
                One(DstRows<T>, *const T, isize, usize),
                Two(DstRows<T>, *const T, isize, usize, *const T, isize, usize),
                Flt(*mut T, usize, i32),
                Up(*mut T, usize, i32, i32),
            }
            let (kind, span) = match self.0 {
                ShimOp::Z1(d, st, bw, bh, ab, ua, dx, dy) => (
                    (0u8, bw, bh, ua, 0, dx, dy, 0 as TX_SIZE),
                    Span::One(
                        DstRows {
                            dst: d,
                            stride: st,
                            bw: bw as usize,
                            bh: bh as usize,
                        },
                        ab,
                        0,
                        (((bw + bh - 1) << ua) + 1) as usize,
                    ),
                ),
                ShimOp::Z2(d, st, bw, bh, ab, lf, ua, ul, dx, dy) => (
                    (1, bw, bh, ua, ul, dx, dy, 0 as TX_SIZE),
                    Span::Two(
                        DstRows {
                            dst: d,
                            stride: st,
                            bw: bw as usize,
                            bh: bh as usize,
                        },
                        ab,
                        -(1isize << ua),
                        ((bw << ua) + 1) as usize,
                        lf,
                        -(1isize << ul),
                        ((bh << ul) + 1) as usize,
                    ),
                ),
                ShimOp::Z3(d, st, bw, bh, lf, ul, dx, dy) => (
                    (2, bw, bh, ul, 0, dx, dy, 0 as TX_SIZE),
                    Span::One(
                        DstRows {
                            dst: d,
                            stride: st,
                            bw: bw as usize,
                            bh: bh as usize,
                        },
                        lf,
                        0,
                        (((bw + bh - 1) << ul) + 1) as usize,
                    ),
                ),
                ShimOp::Flt(p, sz, s) if s != 0 && sz > 0 => (
                    (3, 0, 0, 0, 0, 0, 0, 0 as TX_SIZE),
                    Span::Flt(p, sz as usize, s),
                ),
                ShimOp::Flt(..) => return,
                ShimOp::Up(p, sz, bd) => (
                    (4, 0, 0, 0, 0, 0, 0, 0 as TX_SIZE),
                    Span::Up(p, sz.clamp(0, 16) as usize, sz, bd),
                ),
                ShimOp::Fi(d, st, ts, ab, lf, m) => {
                    let (bw, bh) = core::tx_dims(ts);
                    (
                        (5, bw, bh, m, 0, 0, 0, ts),
                        Span::Two(
                            DstRows {
                                dst: d,
                                stride: st,
                                bw: bw as usize,
                                bh: bh as usize,
                            },
                            ab,
                            -1,
                            bw as usize + 1,
                            lf,
                            0,
                            bh as usize,
                        ),
                    )
                }
            };
            enum Out<'a, T: core::ReconPixel> {
                One(DstRows<T>, &'a [T]),
                Two(DstRows<T>, &'a [T], &'a [T]),
                Flt(&'a mut [T], i32),
                Up(usize, &'a mut [MaybeUninit<T>], i32, i32),
            }
            // SAFETY: `ShimCall::new` guarantees all raw pointers in `self.0` cover the spans computed above.
            let out = unsafe {
                match span {
                    Span::One(d, p, o, n) => Out::One(d, sl(p.offset(o), n)),
                    Span::Two(d, a, ao, an, l, lo, ln) => {
                        Out::Two(d, sl(a.offset(ao), an), sl(l.offset(lo), ln))
                    }
                    Span::Flt(p, n, s) => Out::Flt(slm(p, n), s),
                    Span::Up(p, n, sz, bd) => {
                        up_buf[..n + 1].copy_from_slice(sl(p.offset(-1), n + 1));
                        Out::Up(n, slm(p.offset(-2).cast(), 2 * n + 1), sz, bd)
                    }
                }
            };
            let (tag, bw, bh, a0, a1, dx, dy, ts) = kind;
            match (tag, out) {
                (0, Out::One(mut d, a)) => {
                    super::dr_prediction_z1_safe(&mut d, bw, bh, a, a0, dx, dy)
                }
                (1, Out::Two(mut d, a, l)) => {
                    super::dr_prediction_z2_safe(&mut d, bh, a, l, a0, a1, dx, dy)
                }
                (2, Out::One(mut d, l)) => {
                    super::dr_prediction_z3_safe(&mut d, bw, bh, l, a0, dx, dy)
                }
                (3, Out::Flt(s, st)) => core::filter_intra_edge(s, st),
                (4, Out::Up(n, o, sz, bd)) => {
                    super::upsample_intra_edge_safe(&up_buf[..n + 1], o, sz, bd)
                }
                (5, Out::Two(mut d, a, l)) => {
                    super::filter_intra_predictor_safe(&mut d, ts, a, l, a0, 8)
                }
                _ => unreachable!(),
            }
        }
    }
}

#[inline]
fn extract_facade_info(
    mbmi: &MB_MODE_INFO,
    pd: &MACROBLOCKD_PLANE,
    seq_params: &SequenceHeader,
    #[cfg_attr(not(debug_assertions), allow(unused_variables))] lossless: &[i32; MAX_SEGMENTS
         as usize],
    cfl: &CFL_CTX,
    plane: i32,
) -> raw_intra::FacadeInfo {
    let pred_plane = if plane != AOM_PLANE_Y {
        get_cfl_pred_type(plane) as usize
    } else {
        0
    };
    raw_intra::FacadeInfo {
        dst_stride: pd.dst.stride,
        pd_width: i32::from(pd.width),
        pd_height: i32::from(pd.height),
        #[cfg(debug_assertions)]
        subsampling_x: pd.subsampling_x,
        #[cfg(debug_assertions)]
        subsampling_y: pd.subsampling_y,
        #[cfg(debug_assertions)]
        bsize: mbmi.bsize,
        mode: if plane == AOM_PLANE_Y {
            mbmi.mode
        } else {
            get_uv_mode(mbmi.uv_mode)
        },
        uv_mode: mbmi.uv_mode,
        use_palette: i32::from(mbmi.palette_mode_info.palette_size[usize::from(plane != 0)] > 0),
        filter_intra_mode: if plane == AOM_PLANE_Y
            && mbmi.filter_intra_mode_info.use_filter_intra != 0
        {
            mbmi.filter_intra_mode_info.filter_intra_mode
        } else {
            FILTER_INTRA_MODES as FILTER_INTRA_MODE
        },
        angle_delta: i32::from(mbmi.angle_delta[usize::from(plane != AOM_PLANE_Y)]) * ANGLE_STEP,
        sb_size: seq_params.sb_size,
        enable_intra_edge_filter: i32::from(seq_params.enable_intra_edge_filter),
        #[cfg(debug_assertions)]
        lossless: lossless[mbmi.segment_id() as usize],
        cfl_is_cached: cfl.dc_pred_is_cached[pred_plane],
        cfl_use_cache: cfl.use_dc_pred_cache,
    }
}

fn dr_prediction_z1_safe<T: core::ReconPixel>(
    dst: &mut raw_intra::DstRows<T>,
    bw: i32,
    bh: i32,
    above_slice: &[T],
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
    let max_val = above_slice[max_base_x as usize];
    let mut x = dx;
    for r in 0..bh as usize {
        if core::dr_prediction_z1_row(
            dst.row_mut(r),
            above_slice,
            x,
            max_base_x,
            frac_bits,
            base_inc,
            upsample_above,
        ) {
            for rem in (r + 1)..bh as usize {
                dst.row_mut(rem).fill(MaybeUninit::new(max_val));
            }
            return;
        }
        x += dx;
    }
}

#[allow(clippy::too_many_arguments)]
fn dr_prediction_z2_safe<T: core::ReconPixel>(
    dst: &mut raw_intra::DstRows<T>,
    bh: i32,
    above_ext: &[T],
    left_ext: &[T],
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
    for r in 0..bh as usize {
        core::dr_prediction_z2_row(
            dst.row_mut(r),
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

fn dr_prediction_z3_safe<T: core::ReconPixel>(
    dst: &mut raw_intra::DstRows<T>,
    bw: i32,
    bh: i32,
    left_slice: &[T],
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
    for r in 0..bh as usize {
        core::dr_prediction_z3_row(
            dst.row_mut(r),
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

fn filter_intra_predictor_safe<T: core::ReconPixel>(
    dst: &mut raw_intra::DstRows<T>,
    tx_size: TX_SIZE,
    above_ext: &[T],
    left_slice: &[T],
    mode: i32,
    bd: i32,
) {
    let (bw_i32, bh_i32) = core::tx_dims(tx_size);
    let (bw, bh) = (bw_i32 as usize, bh_i32 as usize);
    let buffer = core::filter_intra_compute(bw, bh, above_ext, left_slice, mode as usize, bd);
    for r in 0..bh {
        dst.row_mut(r)
            .write_copy_of_slice(&buffer[r + 1][1..1 + bw]);
    }
}

fn upsample_intra_edge_safe<T: core::ReconPixel>(
    src: &[T],
    out: &mut [MaybeUninit<T>],
    sz: i32,
    bd: i32,
) {
    c_assert!(
        sz <= 16,
        c"sz <= MAX_UPSAMPLE_SZ",
        c"upstream/aom/av1/common/reconintra.c",
        1063,
        c"av1_upsample_intra_edge_c"
    );
    let sz_usize = sz as usize;
    let mut in_buf = [T::default(); 19];
    in_buf[0] = src[0];
    in_buf[1..sz_usize + 2].copy_from_slice(&src[..sz_usize + 1]);
    in_buf[sz_usize + 2] = src[sz_usize];
    core::upsample_intra_edge_from_buf(&in_buf, out, sz_usize, bd);
}

#[inline]
fn fill_block_safe<T: core::ReconPixel>(dst: &mut raw_intra::DstRows<T>, bh: i32, val: T) {
    for r in 0..bh as usize {
        dst.row_mut(r).fill(MaybeUninit::new(val));
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn build_directional_and_filter_safe<T: core::ReconPixel>(
    iref: &raw_intra::IntraRef<T>,
    dst: &mut raw_intra::DstRows<T>,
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
    bd: i32,
) {
    let (txwpx, txhpx) = core::tx_dims(tx_size);
    let base_i32 = 128i32 << (bd - 8);
    let (left_def, above_def) = (T::from_i32(base_i32 + 1), T::from_i32(base_i32 - 1));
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
        let def = if need_left { left_def } else { above_def };
        let Err(val) = iref.load_raw_or_fill_val(None, txhpx, need_left, Some(def)) else {
            unreachable!()
        };
        fill_block_safe(dst, txhpx, val);
        return;
    }
    let mut left_data = Aligned16([left_def; core::NEIGHBOR_BUF_LEN]);
    let mut above_data = Aligned16([above_def; core::NEIGHBOR_BUF_LEN]);
    let Ok((above_src, left_first, above_left)) =
        iref.load_raw_or_fill_val(Some(&mut left_data.0), txhpx, need_left, None)
    else {
        unreachable!()
    };
    core::finalize_neighbor_buffers(
        &mut above_data.0,
        &mut left_data.0,
        above_src,
        above_src.first().copied(),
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
    if use_filter_intra {
        if T::IS_HIGHBD {
            filter_intra_predictor_safe(
                dst,
                tx_size,
                &above_data.0[core::EDGE_OFFSET - 1..core::EDGE_OFFSET + txwpx as usize],
                &left_data.0[core::EDGE_OFFSET..core::EDGE_OFFSET + txhpx as usize],
                filter_intra_mode as i32,
                bd,
            );
        } else {
            dst.dispatch_dir(
                raw_intra::DirCall::FilterIntra {
                    tx_size,
                    mode: filter_intra_mode as i32,
                },
                &above_data.0,
                &left_data.0,
                bd,
            );
        }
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
    raw_intra::apply_edge_filters_and_upsample(&mut above_data.0, &mut left_data.0, &plan, bd);
    let call = if p_angle > 0 && p_angle < 90 {
        raw_intra::DirCall::DrZ1 {
            upsample_above: plan.upsample_above,
            dx: plan.dx,
            dy: plan.dy,
        }
    } else if p_angle > 90 && p_angle < 180 {
        raw_intra::DirCall::DrZ2 {
            upsample_above: plan.upsample_above,
            upsample_left: plan.upsample_left,
            dx: plan.dx,
            dy: plan.dy,
        }
    } else if p_angle > 180 && p_angle < 270 {
        raw_intra::DirCall::DrZ3 {
            upsample_left: plan.upsample_left,
            dx: plan.dx,
            dy: plan.dy,
        }
    } else if p_angle == 90 {
        raw_intra::DirCall::Pred {
            mode: V_PRED as usize,
            tx_size: tx_size as usize,
        }
    } else if p_angle == 180 {
        raw_intra::DirCall::Pred {
            mode: H_PRED as usize,
            tx_size: tx_size as usize,
        }
    } else {
        return;
    };
    dst.dispatch_dir(call, &above_data.0, &left_data.0, bd);
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn build_non_directional_safe<T: core::ReconPixel>(
    iref: &raw_intra::IntraRef<T>,
    dst: &mut raw_intra::DstRows<T>,
    mode: PREDICTION_MODE,
    tx_size: TX_SIZE,
    n_top_px: i32,
    n_left_px: i32,
    bd: i32,
) {
    let (txwpx, txhpx) = core::tx_dims(tx_size);
    let base_i32 = 128i32 << (bd - 8);
    let (left_def, above_def) = (T::from_i32(base_i32 + 1), T::from_i32(base_i32 - 1));
    let (need_above, need_left, need_above_left) =
        core::validate_non_directional_inputs(mode, n_top_px, n_left_px);
    if (!need_above && n_left_px == 0) || (!need_left && n_top_px == 0) {
        let def = if need_left { left_def } else { above_def };
        let Err(val) = iref.load_raw_or_fill_val(None, txhpx, need_left, Some(def)) else {
            unreachable!()
        };
        fill_block_safe(dst, txhpx, val);
        return;
    }
    let mut left_data = Aligned16([left_def; core::NEIGHBOR_BUF_LEN]);
    let mut above_data = Aligned16([above_def; core::NEIGHBOR_BUF_LEN]);
    let Ok((above_src, left_first, above_left)) =
        iref.load_raw_or_fill_val(Some(&mut left_data.0), txhpx, need_left, None)
    else {
        unreachable!()
    };
    core::finalize_neighbor_buffers(
        &mut above_data.0,
        &mut left_data.0,
        above_src,
        above_src.first().copied(),
        left_first,
        above_left,
        txwpx,
        txhpx,
        n_top_px,
        -1,
        n_left_px,
        -1,
        need_above,
        need_left,
        need_above_left,
        bd,
    );
    let call = if u32::from(mode) == DC_PRED {
        raw_intra::DirCall::DcPred {
            has_left: usize::from(n_left_px > 0),
            has_top: usize::from(n_top_px > 0),
            tx_size: tx_size as usize,
        }
    } else {
        raw_intra::DirCall::Pred {
            mode: mode as usize,
            tx_size: tx_size as usize,
        }
    };
    dst.dispatch_dir(call, &above_data.0, &left_data.0, bd);
}

#[allow(clippy::too_many_arguments)]
fn predict_palette_safe<T: core::ReconPixel>(
    dst: &mut raw_intra::DstRows<T>,
    map: &[u8],
    palette: &[u16],
    txwpx: usize,
    txhpx: usize,
    wpx: usize,
    x: usize,
    y: usize,
) {
    for r in 0..txhpx {
        let start = (r + y) * wpx + x;
        core::predict_palette_row(dst.row_mut(r), &map[start..start + txwpx], palette);
    }
}

#[inline]
fn predict_intra_block_facade_safe(
    env: &mut raw_intra::FacadeEnv,
    plane: i32,
    blk_col: i32,
    blk_row: i32,
    tx_size: TX_SIZE,
) {
    let info = *env.info();
    if plane != AOM_PLANE_Y && u32::from(info.uv_mode) == UV_CFL_PRED {
        #[cfg(debug_assertions)]
        {
            let cfl_ok = env.cfl_op(raw_intra::CflOp::IsCflAllowed);
            c_assert!(
                cfl_ok,
                c"is_cfl_allowed(xd)",
                c"upstream/aom/av1/common/reconintra.c",
                1856,
                c"av1_predict_intra_block_facade"
            );
            let plane_bsize =
                get_plane_block_size(info.bsize, info.subsampling_x, info.subsampling_y);
            c_assert!(
                (plane_bsize as i32) < BLOCK_SIZES_ALL as i32,
                c"plane_bsize < BLOCK_SIZES_ALL",
                c"upstream/aom/av1/common/reconintra.c",
                1860,
                c"av1_predict_intra_block_facade"
            );
            if info.lossless == 0 {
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
        if !info.cfl_is_cached {
            env.predict_intra(plane, blk_col, blk_row, tx_size);
            if info.cfl_use_cache {
                env.cfl_op(raw_intra::CflOp::StoreDcPred {
                    pred_plane,
                    width: tx_size_wide[tx_size as usize],
                });
            }
        } else {
            env.cfl_op(raw_intra::CflOp::LoadDcPred {
                tx_size,
                pred_plane,
            });
        }
        env.cfl_op(raw_intra::CflOp::CflPredict { plane, tx_size });
        return;
    }
    env.predict_intra(plane, blk_col, blk_row, tx_size);
}

use raw_intra::{EntryEnv as EE, EntryOp as EO, ShimCall as SC, ShimOp as SO};

// SAFETY: caller guarantees `dst` has `bh` writable rows of `bw` `u8` at `st` and
// `ab` has `((bw + bh - 1) << ua) + 1` initialized `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn av1_dr_prediction_z1_c(
    dst: *mut u8,
    st: isize,
    bw: i32,
    bh: i32,
    ab: *const u8,
    _lf: *const u8,
    ua: i32,
    dx: i32,
    dy: i32,
) {
    SC::new(SO::Z1(dst, st, bw, bh, ab, ua, dx, dy)).run();
}

// SAFETY: caller guarantees `dst` has `bh` writable rows of `bw` `u8` at `st`,
// `ab` and `lf` are initialized over the Z2 reference ranges, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn av1_dr_prediction_z2_c(
    dst: *mut u8,
    st: isize,
    bw: i32,
    bh: i32,
    ab: *const u8,
    lf: *const u8,
    ua: i32,
    ul: i32,
    dx: i32,
    dy: i32,
) {
    SC::new(SO::Z2(dst, st, bw, bh, ab, lf, ua, ul, dx, dy)).run();
}

// SAFETY: caller guarantees `dst` has `bh` writable rows of `bw` `u8` at `st` and
// `lf` has `((bw + bh - 1) << ul) + 1` initialized `u8` not overlapping `dst`.
pub unsafe extern "C-unwind" fn av1_dr_prediction_z3_c(
    dst: *mut u8,
    st: isize,
    bw: i32,
    bh: i32,
    _ab: *const u8,
    lf: *const u8,
    ul: i32,
    dx: i32,
    dy: i32,
) {
    SC::new(SO::Z3(dst, st, bw, bh, lf, ul, dx, dy)).run();
}

// SAFETY: caller guarantees `p` points to `sz` (`0 <= sz <= 129`) initialized writable `u8`
// elements and `strength` is in `0..=3`.
pub unsafe extern "C-unwind" fn av1_filter_intra_edge_c(p: *mut u8, sz: i32, strength: i32) {
    SC::new(SO::Flt(p, sz, strength)).run();
}

// SAFETY: caller guarantees `p` is initialized for `-1..sz` (`0 <= sz <= 16`) and writable
// (possibly uninitialized) for `-2..=(2 * sz - 2)`.
pub unsafe extern "C-unwind" fn av1_upsample_intra_edge_c(p: *mut u8, sz: i32) {
    SC::new(SO::Up(p, sz, 8)).run();
}

// SAFETY: caller guarantees `dst` has `bh` writable rows of `bw` `u16` at `st` and
// `ab` has `((bw + bh - 1) << ua) + 1` initialized `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z1_c(
    dst: *mut u16,
    st: isize,
    bw: i32,
    bh: i32,
    ab: *const u16,
    _lf: *const u16,
    ua: i32,
    dx: i32,
    dy: i32,
    _bd: i32,
) {
    SC::new(SO::Z1(dst, st, bw, bh, ab, ua, dx, dy)).run();
}

// SAFETY: caller guarantees `dst` has `bh` writable rows of `bw` `u16` at `st`,
// `ab` and `lf` are initialized over the Z2 reference ranges, and `dst` does not overlap them.
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z2_c(
    dst: *mut u16,
    st: isize,
    bw: i32,
    bh: i32,
    ab: *const u16,
    lf: *const u16,
    ua: i32,
    ul: i32,
    dx: i32,
    dy: i32,
    _bd: i32,
) {
    SC::new(SO::Z2(dst, st, bw, bh, ab, lf, ua, ul, dx, dy)).run();
}

// SAFETY: caller guarantees `dst` has `bh` writable rows of `bw` `u16` at `st` and
// `lf` has `((bw + bh - 1) << ul) + 1` initialized `u16` not overlapping `dst`.
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z3_c(
    dst: *mut u16,
    st: isize,
    bw: i32,
    bh: i32,
    _ab: *const u16,
    lf: *const u16,
    ul: i32,
    dx: i32,
    dy: i32,
    _bd: i32,
) {
    SC::new(SO::Z3(dst, st, bw, bh, lf, ul, dx, dy)).run();
}

// SAFETY: caller guarantees `p` points to `sz` (`0 <= sz <= 129`) initialized writable `u16`
// elements and `strength` is in `0..=3`.
pub unsafe extern "C-unwind" fn av1_highbd_filter_intra_edge_c(
    p: *mut u16,
    sz: i32,
    strength: i32,
) {
    SC::new(SO::Flt(p, sz, strength)).run();
}

// SAFETY: caller guarantees `p` is initialized for `-1..sz` (`0 <= sz <= 16`) and writable
// (possibly uninitialized) for `-2..=(2 * sz - 2)`.
pub unsafe extern "C-unwind" fn av1_highbd_upsample_intra_edge_c(p: *mut u16, sz: i32, bd: i32) {
    SC::new(SO::Up(p, sz, bd)).run();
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
    SC::new(SO::Fi(dst, stride, tx_size, above, left, mode)).run();
}

// SAFETY: caller guarantees `xd` and `*xd.mi` are valid, `ref_0` and `dst` point to valid
// pixel buffers (packed short-pointers when HBD) for the requested plane and block geometry,
// and when `use_palette != 0`, `xd.plane[plane != 0].color_index_map` is valid over the block.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_predict_intra_block(
    xd: *const MACROBLOCKD,
    sbs: BLOCK_SIZE,
    ef: i32,
    wpx: i32,
    hpx: i32,
    ts: TX_SIZE,
    md: PREDICTION_MODE,
    ad: i32,
    up: i32,
    fm: FILTER_INTRA_MODE,
    r0: *const u8,
    rs: i32,
    dst: *mut u8,
    ds: i32,
    co: i32,
    ro: i32,
    pl: i32,
) {
    if let EE::Block(mut e) = EE::new(EO::Block(xd, r0, rs, dst, ds, wpx, hpx, ts)) {
        e.run_block(sbs, ef, wpx, hpx, ts, md, ad, up, fm, co, ro, pl);
    }
}

// SAFETY: caller guarantees `cm`, `cm.seq_params`, `xd`, and `*xd.mi` are valid,
// `xd.plane[plane].dst.buf` has valid storage for `(blk_row, blk_col)` and `tx_size`,
// and `av1_rtcd()` / `av1_init_intra_predictors()` have been initialized.
pub unsafe extern "C-unwind" fn av1_predict_intra_block_facade(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    pl: i32,
    bc: i32,
    br: i32,
    ts: TX_SIZE,
) {
    if let EE::Facade(mut e) = EE::new(EO::Facade(cm, xd, pl, bc, br)) {
        predict_intra_block_facade_safe(&mut e, pl, bc, br, ts);
    }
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
    core::allow_intrabc(
        (*cm).current_frame.frame_type,
        (*cm).features.allow_screen_content_tools,
        (*cm).features.allow_intrabc,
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
            let mut d = raw_intra::DstRows::new(dst8.as_mut_ptr().cast(), 4, 4, 4);
            dr_prediction_z1_safe(&mut d, 4, 4, &above8, 0, 64, 1);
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
            let mut d = raw_intra::DstRows::new(dst_z2.as_mut_ptr().cast(), 4, 4, 4);
            dr_prediction_z2_safe(&mut d, 4, &above_buf, &left_buf, 0, 0, 64, 64);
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
            let mut d = raw_intra::DstRows::new(dst16.as_mut_ptr().cast(), 4, 4, 4);
            dr_prediction_z3_safe(&mut d, 4, 4, &left16, 0, 1, 64);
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
                let mut d = raw_intra::DstRows::new(dst.as_mut_ptr().cast(), 4, 4, 4);
                filter_intra_predictor_safe(&mut d, TX_4X4 as TX_SIZE, &above, &left, mode, 8);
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
        let src = [0u8, 16, 32, 48, 64];
        upsample_intra_edge_safe(&src, &mut up_buf[0..9], 4, 8);
        unsafe {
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

    /// The edge kernels read and write in front of the first sample they get, so their pointer
    /// has to cover the whole neighbor buffer. Miri checks that.
    #[test]
    fn edge_operations_reach_in_front_of_the_edge() {
        const O: usize = core::EDGE_OFFSET;
        fn check<T: core::ReconPixel + PartialEq + ::core::fmt::Debug>(bd: i32) {
            let ramp: [T; core::NEIGHBOR_BUF_LEN] =
                ::core::array::from_fn(|i| T::from_i32((i * i % 200) as i32));
            let plan = core::EdgeFilterPlan {
                filter_corner: false,
                above_filter: Some((9, 2)),
                left_filter: Some((5, 3)),
                upsample_above_n_px: Some(8),
                upsample_left_n_px: Some(4),
                upsample_above: 1,
                upsample_left: 1,
                dx: 1,
                dy: 1,
            };
            let expect = |(sz, strength): (usize, i32), n: usize| {
                let mut edge = ramp;
                core::filter_intra_edge(&mut edge[O - 1..O - 1 + sz], strength);
                let mut out = [MaybeUninit::<T>::uninit(); 2 * 16 + 1];
                let src = edge[O - 1..O + n].to_vec();
                upsample_intra_edge_safe(&src, &mut out[..2 * n + 1], n as i32, bd);
                // SAFETY: the upsampling filter initialized the first `2 * n + 1` samples.
                let up = out[..2 * n + 1].iter().map(|v| unsafe { v.assume_init() });
                up.collect::<Vec<T>>()
            };
            let (mut above, mut left) = (ramp, ramp);
            raw_intra::apply_edge_filters_and_upsample(&mut above, &mut left, &plan, bd);
            assert_eq!(above[O - 2..O - 1 + 2 * 8], expect((9, 2), 8)[..]);
            assert_eq!(left[O - 2..O - 1 + 2 * 4], expect((5, 3), 4)[..]);
        }
        crate::av1::common::av1_rtcd::av1_rtcd();
        check::<u8>(8);
        check::<u16>(10);
    }

    /// A 64x64 block at 45 degrees filters this many samples.
    #[test]
    fn edge_filter_takes_the_longest_edge() {
        const START: usize = core::EDGE_OFFSET - 1;
        const N: usize = core::MAX_EDGE_FILTER_PX;
        fn check<T: core::ReconPixel + PartialEq + ::core::fmt::Debug>(bd: i32) {
            let ramp: [T; core::NEIGHBOR_BUF_LEN] =
                ::core::array::from_fn(|i| T::from_i32((i * i % 200) as i32));
            let mut plan =
                core::compute_edge_filter_plan(64, 64, 45, 0, 64, 64, true, true, true, 0);
            assert_eq!(plan.above_filter.map(|(n_px, _)| n_px), Some(N as i32));
            for strength in 0..=3 {
                plan.above_filter = Some((N as i32, strength));
                let (mut above, mut left, mut expected) = (ramp, ramp, ramp);
                raw_intra::apply_edge_filters_and_upsample(&mut above, &mut left, &plan, bd);
                core::filter_intra_edge(&mut expected[START..START + N], strength);
                assert_eq!(above[START..START + N], expected[START..START + N]);
            }
        }
        crate::av1::common::av1_rtcd::av1_rtcd();
        check::<u8>(8);
        check::<u16>(10);
    }

    #[test]
    #[should_panic(expected = "edge has too many samples")]
    fn edge_operations_reject_too_many_samples() {
        let mut plan = core::compute_edge_filter_plan(8, 8, 45, 1, 8, 8, true, false, true, 0);
        plan.above_filter = Some((core::MAX_EDGE_FILTER_PX as i32 + 1, 1));
        let (mut above, mut left) = ([0u8; core::NEIGHBOR_BUF_LEN], [0u8; core::NEIGHBOR_BUF_LEN]);
        raw_intra::apply_edge_filters_and_upsample(&mut above, &mut left, &plan, 8);
    }

    #[test]
    #[should_panic(expected = "invalid edge filter strength")]
    fn edge_operations_reject_invalid_strength() {
        let mut plan = core::compute_edge_filter_plan(8, 8, 45, 1, 8, 8, true, false, true, 0);
        plan.above_filter = Some((9, 4));
        let (mut above, mut left) = ([0u8; core::NEIGHBOR_BUF_LEN], [0u8; core::NEIGHBOR_BUF_LEN]);
        raw_intra::apply_edge_filters_and_upsample(&mut above, &mut left, &plan, 8);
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

    #[test]
    #[should_panic]
    fn dst_rows_oob_panics_cleanly() {
        let mut buf = [0u8; 16];
        // SAFETY: `buf` covers 4x4 writable bytes at stride 4.
        let mut dst = unsafe { raw_intra::DstRows::new(buf.as_mut_ptr(), 4, 4, 4) };
        let _ = dst.row_mut(4);
    }

    #[test]
    #[should_panic]
    fn dst_rows_dispatch_non_dir_rejects_oversized_tx_size() {
        let mut buf = [0u8; 16];
        let above = [128u8; core::NEIGHBOR_BUF_LEN];
        let left = [128u8; core::NEIGHBOR_BUF_LEN];
        // SAFETY: `buf` covers 4x4 writable bytes at stride 4.
        let mut dst = unsafe { raw_intra::DstRows::new(buf.as_mut_ptr(), 4, 4, 4) };
        // Dispatching TX_16X16 into a 4x4 `DstRows` must panic before invoking RTCD.
        dst.dispatch_dir(
            raw_intra::DirCall::DcPred {
                has_left: 1,
                has_top: 1,
                tx_size: TX_16X16 as usize,
            },
            &above,
            &left,
            8,
        );
    }

    #[test]
    #[should_panic]
    fn dst_rows_dispatch_dir_rejects_oversized_tx_size() {
        let mut buf = [0u8; 16];
        let above = [128u8; core::NEIGHBOR_BUF_LEN];
        let left = [128u8; core::NEIGHBOR_BUF_LEN];
        // SAFETY: `buf` covers 4x4 writable bytes at stride 4.
        let mut dst = unsafe { raw_intra::DstRows::new(buf.as_mut_ptr(), 4, 4, 4) };
        // Dispatching TX_16X16 into a 4x4 `DstRows` must panic before invoking RTCD.
        dst.dispatch_dir(
            raw_intra::DirCall::Pred {
                mode: V_PRED as usize,
                tx_size: TX_16X16 as usize,
            },
            &above,
            &left,
            8,
        );
    }

    #[test]
    #[should_panic]
    fn dst_rows_dispatch_dir_rejects_dr_z2_invalid_dx_dy_angle() {
        let mut buf = [0u8; 16];
        let above = [128u8; core::NEIGHBOR_BUF_LEN];
        let left = [128u8; core::NEIGHBOR_BUF_LEN];
        // SAFETY: `buf` covers 4x4 writable bytes at stride 4.
        let mut dst = unsafe { raw_intra::DstRows::new(buf.as_mut_ptr(), 4, 4, 4) };
        // `dx * dy > 4096` would compute `base_y < min_base_y` and read left of `left`.
        dst.dispatch_dir(
            raw_intra::DirCall::DrZ2 {
                upsample_above: 0,
                upsample_left: 0,
                dx: 512,
                dy: 512,
            },
            &above,
            &left,
            8,
        );
    }

    #[test]
    #[should_panic]
    fn block_env_rejects_oob_palette_row_off() {
        // SAFETY: zero-initialized POD structs for an 8x8 palette block.
        unsafe {
            let mut mbmi: MB_MODE_INFO = ::core::mem::zeroed();
            mbmi.bsize = BLOCK_8X8;
            let mut mi_ptr: *mut MB_MODE_INFO = &raw mut mbmi;
            let cur_buf: YV12_BUFFER_CONFIG = ::core::mem::zeroed();
            let mut xd: Box<MACROBLOCKD> = Box::new_zeroed().assume_init();
            xd.mi = &raw mut mi_ptr;
            xd.cur_buf = &raw const cur_buf;
            xd.bd = 8;
            let mut pal_map = [0u8; 64];
            xd.plane[0].color_index_map = pal_map.as_mut_ptr();
            let mut dst = [0u8; 64];
            let raw_intra::EntryEnv::Block(mut env) =
                raw_intra::EntryEnv::new(raw_intra::EntryOp::Block(
                    &raw const *xd,
                    dst.as_ptr(),
                    8,
                    dst.as_mut_ptr(),
                    8,
                    8,
                    8,
                    TX_4X4 as TX_SIZE,
                ))
            else {
                unreachable!()
            };
            // `row_off = 2` -> `y = 8`, so `y + bh = 12 > hpx = 8` must panic.
            env.run_block(
                BLOCK_64X64,
                0,
                8,
                8,
                TX_4X4 as TX_SIZE,
                DC_PRED as PREDICTION_MODE,
                0,
                1,
                FILTER_INTRA_MODES as FILTER_INTRA_MODE,
                0,
                2,
                0,
            );
        }
    }
}
