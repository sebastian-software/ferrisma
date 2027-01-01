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

// Ported from upstream/aom/av1/encoder/encoder.c.

use ::core::mem::MaybeUninit;

use crate::aom::aom_codec::{aom_internal_error, aom_set_error};
use crate::aom::aom_encoder::aom_codec_pkt_list_add;
use crate::aom::aom_integer::{aom_uleb_decode, aom_uleb_encode, aom_uleb_size_in_bytes};
use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_dsp_rtcd, aom_highbd_10_variance128x128, aom_highbd_10_variance128x64,
    aom_highbd_10_variance16x16, aom_highbd_10_variance16x32, aom_highbd_10_variance16x64,
    aom_highbd_10_variance16x8, aom_highbd_10_variance32x16, aom_highbd_10_variance32x32,
    aom_highbd_10_variance32x64, aom_highbd_10_variance32x8, aom_highbd_10_variance4x4,
    aom_highbd_10_variance64x128, aom_highbd_10_variance64x16, aom_highbd_10_variance64x32,
    aom_highbd_10_variance64x64, aom_highbd_10_variance8x16, aom_highbd_10_variance8x32,
    aom_highbd_10_variance8x8, aom_highbd_12_variance4x4, aom_highbd_8_variance4x4,
    aom_variance128x128, aom_variance128x64, aom_variance16x16, aom_variance16x32,
    aom_variance16x4, aom_variance16x64, aom_variance16x8, aom_variance32x16, aom_variance32x32,
    aom_variance32x64, aom_variance32x8, aom_variance4x16, aom_variance4x4, aom_variance4x8,
    aom_variance64x128, aom_variance64x16, aom_variance64x32, aom_variance64x64, aom_variance8x16,
    aom_variance8x32, aom_variance8x4, aom_variance8x8,
};
#[cfg(target_arch = "aarch64")]
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_highbd_10_variance16x4, aom_highbd_10_variance4x16, aom_highbd_10_variance4x8,
    aom_highbd_10_variance8x4, aom_highbd_12_variance128x128, aom_highbd_12_variance128x64,
    aom_highbd_12_variance16x16, aom_highbd_12_variance16x32, aom_highbd_12_variance16x4,
    aom_highbd_12_variance16x64, aom_highbd_12_variance16x8, aom_highbd_12_variance32x16,
    aom_highbd_12_variance32x32, aom_highbd_12_variance32x64, aom_highbd_12_variance32x8,
    aom_highbd_12_variance4x16, aom_highbd_12_variance4x8, aom_highbd_12_variance64x128,
    aom_highbd_12_variance64x16, aom_highbd_12_variance64x32, aom_highbd_12_variance64x64,
    aom_highbd_12_variance8x16, aom_highbd_12_variance8x32, aom_highbd_12_variance8x4,
    aom_highbd_12_variance8x8, aom_highbd_8_variance128x128, aom_highbd_8_variance128x64,
    aom_highbd_8_variance16x16, aom_highbd_8_variance16x32, aom_highbd_8_variance16x4,
    aom_highbd_8_variance16x64, aom_highbd_8_variance16x8, aom_highbd_8_variance32x16,
    aom_highbd_8_variance32x32, aom_highbd_8_variance32x64, aom_highbd_8_variance32x8,
    aom_highbd_8_variance4x16, aom_highbd_8_variance4x8, aom_highbd_8_variance64x128,
    aom_highbd_8_variance64x16, aom_highbd_8_variance64x32, aom_highbd_8_variance64x64,
    aom_highbd_8_variance8x16, aom_highbd_8_variance8x32, aom_highbd_8_variance8x4,
    aom_highbd_8_variance8x8,
};
use crate::aom_dsp::flow_estimation::corner_detect::av1_invalidate_corner_list;
use crate::aom_dsp::grain_table::{aom_film_grain_table_append, aom_film_grain_table_free};
use crate::aom_dsp::noise_model::{
    aom_denoise_and_model_alloc, aom_denoise_and_model_free, aom_denoise_and_model_run,
};
use crate::aom_dsp::psnr::{
    aom_calc_highbd_psnr, aom_calc_psnr, aom_get_y_sse, aom_highbd_get_y_sse,
};
use crate::aom_dsp::pyramid::aom_invalidate_pyramid;
use crate::aom_dsp::sad::{
    aom_highbd_sad128x128_avg_c, aom_highbd_sad128x128_c, aom_highbd_sad128x128x3d_c,
    aom_highbd_sad128x128x4d_c, aom_highbd_sad128x64_avg_c, aom_highbd_sad128x64_c,
    aom_highbd_sad128x64x3d_c, aom_highbd_sad128x64x4d_c, aom_highbd_sad16x16_avg_c,
    aom_highbd_sad16x16_c, aom_highbd_sad16x16x3d_c, aom_highbd_sad16x16x4d_c,
    aom_highbd_sad16x32_avg_c, aom_highbd_sad16x32_c, aom_highbd_sad16x32x3d_c,
    aom_highbd_sad16x32x4d_c, aom_highbd_sad16x4_c, aom_highbd_sad16x4x3d_c,
    aom_highbd_sad16x4x4d_c, aom_highbd_sad16x64_avg_c, aom_highbd_sad16x64_c,
    aom_highbd_sad16x64x3d_c, aom_highbd_sad16x64x4d_c, aom_highbd_sad16x8_avg_c,
    aom_highbd_sad16x8_c, aom_highbd_sad16x8x3d_c, aom_highbd_sad16x8x4d_c,
    aom_highbd_sad32x16_avg_c, aom_highbd_sad32x16_c, aom_highbd_sad32x16x3d_c,
    aom_highbd_sad32x16x4d_c, aom_highbd_sad32x32_avg_c, aom_highbd_sad32x32_c,
    aom_highbd_sad32x32x3d_c, aom_highbd_sad32x32x4d_c, aom_highbd_sad32x64_avg_c,
    aom_highbd_sad32x64_c, aom_highbd_sad32x64x3d_c, aom_highbd_sad32x64x4d_c,
    aom_highbd_sad32x8_avg_c, aom_highbd_sad32x8_c, aom_highbd_sad32x8x3d_c,
    aom_highbd_sad32x8x4d_c, aom_highbd_sad4x16_c, aom_highbd_sad4x16x3d_c,
    aom_highbd_sad4x16x4d_c, aom_highbd_sad4x4_c, aom_highbd_sad4x4x3d_c, aom_highbd_sad4x4x4d_c,
    aom_highbd_sad4x8_c, aom_highbd_sad4x8x3d_c, aom_highbd_sad4x8x4d_c,
    aom_highbd_sad64x128_avg_c, aom_highbd_sad64x128_c, aom_highbd_sad64x128x3d_c,
    aom_highbd_sad64x128x4d_c, aom_highbd_sad64x16_avg_c, aom_highbd_sad64x16_c,
    aom_highbd_sad64x16x3d_c, aom_highbd_sad64x16x4d_c, aom_highbd_sad64x32_avg_c,
    aom_highbd_sad64x32_c, aom_highbd_sad64x32x3d_c, aom_highbd_sad64x32x4d_c,
    aom_highbd_sad64x64_avg_c, aom_highbd_sad64x64_c, aom_highbd_sad64x64x3d_c,
    aom_highbd_sad64x64x4d_c, aom_highbd_sad8x16_avg_c, aom_highbd_sad8x16_c,
    aom_highbd_sad8x16x3d_c, aom_highbd_sad8x16x4d_c, aom_highbd_sad8x32_avg_c,
    aom_highbd_sad8x32_c, aom_highbd_sad8x32x3d_c, aom_highbd_sad8x32x4d_c, aom_highbd_sad8x4_c,
    aom_highbd_sad8x4x3d_c, aom_highbd_sad8x4x4d_c, aom_highbd_sad8x8_avg_c, aom_highbd_sad8x8_c,
    aom_highbd_sad8x8x3d_c, aom_highbd_sad8x8x4d_c, aom_highbd_sad_skip_128x128_c,
    aom_highbd_sad_skip_128x128x4d_c, aom_highbd_sad_skip_128x64_c,
    aom_highbd_sad_skip_128x64x4d_c, aom_highbd_sad_skip_16x16_c, aom_highbd_sad_skip_16x16x4d_c,
    aom_highbd_sad_skip_16x32_c, aom_highbd_sad_skip_16x32x4d_c, aom_highbd_sad_skip_16x64_c,
    aom_highbd_sad_skip_16x64x4d_c, aom_highbd_sad_skip_32x16_c, aom_highbd_sad_skip_32x16x4d_c,
    aom_highbd_sad_skip_32x32_c, aom_highbd_sad_skip_32x32x4d_c, aom_highbd_sad_skip_32x64_c,
    aom_highbd_sad_skip_32x64x4d_c, aom_highbd_sad_skip_4x16_c, aom_highbd_sad_skip_4x16x4d_c,
    aom_highbd_sad_skip_64x128_c, aom_highbd_sad_skip_64x128x4d_c, aom_highbd_sad_skip_64x16_c,
    aom_highbd_sad_skip_64x16x4d_c, aom_highbd_sad_skip_64x32_c, aom_highbd_sad_skip_64x32x4d_c,
    aom_highbd_sad_skip_64x64_c, aom_highbd_sad_skip_64x64x4d_c, aom_highbd_sad_skip_8x16_c,
    aom_highbd_sad_skip_8x16x4d_c, aom_highbd_sad_skip_8x32_c, aom_highbd_sad_skip_8x32x4d_c,
    aom_sad128x128_avg_c, aom_sad128x128_c, aom_sad128x128x3d_c, aom_sad128x128x4d_c,
    aom_sad128x64_avg_c, aom_sad128x64_c, aom_sad128x64x3d_c, aom_sad128x64x4d_c,
    aom_sad16x16_avg_c, aom_sad16x16_c, aom_sad16x16x3d_c, aom_sad16x16x4d_c, aom_sad16x32_avg_c,
    aom_sad16x32_c, aom_sad16x32x3d_c, aom_sad16x32x4d_c, aom_sad16x4_c, aom_sad16x4x3d_c,
    aom_sad16x4x4d_c, aom_sad16x64_avg_c, aom_sad16x64_c, aom_sad16x64x3d_c, aom_sad16x64x4d_c,
    aom_sad16x8_avg_c, aom_sad16x8_c, aom_sad16x8x3d_c, aom_sad16x8x4d_c, aom_sad32x16_avg_c,
    aom_sad32x16_c, aom_sad32x16x3d_c, aom_sad32x16x4d_c, aom_sad32x32_avg_c, aom_sad32x32_c,
    aom_sad32x32x3d_c, aom_sad32x32x4d_c, aom_sad32x64_avg_c, aom_sad32x64_c, aom_sad32x64x3d_c,
    aom_sad32x64x4d_c, aom_sad32x8_avg_c, aom_sad32x8_c, aom_sad32x8x3d_c, aom_sad32x8x4d_c,
    aom_sad4x16_c, aom_sad4x16x3d_c, aom_sad4x16x4d_c, aom_sad4x4_c, aom_sad4x4x3d_c,
    aom_sad4x4x4d_c, aom_sad4x8_c, aom_sad4x8x3d_c, aom_sad4x8x4d_c, aom_sad64x128_avg_c,
    aom_sad64x128_c, aom_sad64x128x3d_c, aom_sad64x128x4d_c, aom_sad64x16_avg_c, aom_sad64x16_c,
    aom_sad64x16x3d_c, aom_sad64x16x4d_c, aom_sad64x32_avg_c, aom_sad64x32_c, aom_sad64x32x3d_c,
    aom_sad64x32x4d_c, aom_sad64x64_avg_c, aom_sad64x64_c, aom_sad64x64x3d_c, aom_sad64x64x4d_c,
    aom_sad8x16_avg_c, aom_sad8x16_c, aom_sad8x16x3d_c, aom_sad8x16x4d_c, aom_sad8x32_avg_c,
    aom_sad8x32_c, aom_sad8x32x3d_c, aom_sad8x32x4d_c, aom_sad8x4_c, aom_sad8x4x3d_c,
    aom_sad8x4x4d_c, aom_sad8x8_avg_c, aom_sad8x8_c, aom_sad8x8x3d_c, aom_sad8x8x4d_c,
    aom_sad_skip_128x128_c, aom_sad_skip_128x128x4d_c, aom_sad_skip_128x64_c,
    aom_sad_skip_128x64x4d_c, aom_sad_skip_16x16_c, aom_sad_skip_16x16x4d_c, aom_sad_skip_16x32_c,
    aom_sad_skip_16x32x4d_c, aom_sad_skip_16x64_c, aom_sad_skip_16x64x4d_c, aom_sad_skip_32x16_c,
    aom_sad_skip_32x16x4d_c, aom_sad_skip_32x32_c, aom_sad_skip_32x32x4d_c, aom_sad_skip_32x64_c,
    aom_sad_skip_32x64x4d_c, aom_sad_skip_4x16_c, aom_sad_skip_4x16x4d_c, aom_sad_skip_64x128_c,
    aom_sad_skip_64x128x4d_c, aom_sad_skip_64x16_c, aom_sad_skip_64x16x4d_c, aom_sad_skip_64x32_c,
    aom_sad_skip_64x32x4d_c, aom_sad_skip_64x64_c, aom_sad_skip_64x64x4d_c, aom_sad_skip_8x16_c,
    aom_sad_skip_8x16x4d_c, aom_sad_skip_8x32_c, aom_sad_skip_8x32x4d_c,
};
use crate::aom_dsp::sad_av1::{
    aom_highbd_masked_sad128x128_c, aom_highbd_masked_sad128x64_c, aom_highbd_masked_sad16x16_c,
    aom_highbd_masked_sad16x32_c, aom_highbd_masked_sad16x4_c, aom_highbd_masked_sad16x64_c,
    aom_highbd_masked_sad16x8_c, aom_highbd_masked_sad32x16_c, aom_highbd_masked_sad32x32_c,
    aom_highbd_masked_sad32x64_c, aom_highbd_masked_sad32x8_c, aom_highbd_masked_sad4x16_c,
    aom_highbd_masked_sad4x4_c, aom_highbd_masked_sad4x8_c, aom_highbd_masked_sad64x128_c,
    aom_highbd_masked_sad64x16_c, aom_highbd_masked_sad64x32_c, aom_highbd_masked_sad64x64_c,
    aom_highbd_masked_sad8x16_c, aom_highbd_masked_sad8x32_c, aom_highbd_masked_sad8x4_c,
    aom_highbd_masked_sad8x8_c, aom_highbd_obmc_sad128x128_c, aom_highbd_obmc_sad128x64_c,
    aom_highbd_obmc_sad16x16_c, aom_highbd_obmc_sad16x32_c, aom_highbd_obmc_sad16x4_c,
    aom_highbd_obmc_sad16x64_c, aom_highbd_obmc_sad16x8_c, aom_highbd_obmc_sad32x16_c,
    aom_highbd_obmc_sad32x32_c, aom_highbd_obmc_sad32x64_c, aom_highbd_obmc_sad32x8_c,
    aom_highbd_obmc_sad4x16_c, aom_highbd_obmc_sad4x4_c, aom_highbd_obmc_sad4x8_c,
    aom_highbd_obmc_sad64x128_c, aom_highbd_obmc_sad64x16_c, aom_highbd_obmc_sad64x32_c,
    aom_highbd_obmc_sad64x64_c, aom_highbd_obmc_sad8x16_c, aom_highbd_obmc_sad8x32_c,
    aom_highbd_obmc_sad8x4_c, aom_highbd_obmc_sad8x8_c, aom_masked_sad128x128_c,
    aom_masked_sad128x64_c, aom_masked_sad16x16_c, aom_masked_sad16x32_c, aom_masked_sad16x4_c,
    aom_masked_sad16x64_c, aom_masked_sad16x8_c, aom_masked_sad32x16_c, aom_masked_sad32x32_c,
    aom_masked_sad32x64_c, aom_masked_sad32x8_c, aom_masked_sad4x16_c, aom_masked_sad4x4_c,
    aom_masked_sad4x8_c, aom_masked_sad64x128_c, aom_masked_sad64x16_c, aom_masked_sad64x32_c,
    aom_masked_sad64x64_c, aom_masked_sad8x16_c, aom_masked_sad8x32_c, aom_masked_sad8x4_c,
    aom_masked_sad8x8_c, aom_obmc_sad128x128_c, aom_obmc_sad128x64_c, aom_obmc_sad16x16_c,
    aom_obmc_sad16x32_c, aom_obmc_sad16x4_c, aom_obmc_sad16x64_c, aom_obmc_sad16x8_c,
    aom_obmc_sad32x16_c, aom_obmc_sad32x32_c, aom_obmc_sad32x64_c, aom_obmc_sad32x8_c,
    aom_obmc_sad4x16_c, aom_obmc_sad4x4_c, aom_obmc_sad4x8_c, aom_obmc_sad64x128_c,
    aom_obmc_sad64x16_c, aom_obmc_sad64x32_c, aom_obmc_sad64x64_c, aom_obmc_sad8x16_c,
    aom_obmc_sad8x32_c, aom_obmc_sad8x4_c, aom_obmc_sad8x8_c,
};
use crate::aom_dsp::variance::{
    aom_highbd_10_masked_sub_pixel_variance128x128_c,
    aom_highbd_10_masked_sub_pixel_variance128x64_c,
    aom_highbd_10_masked_sub_pixel_variance16x16_c, aom_highbd_10_masked_sub_pixel_variance16x32_c,
    aom_highbd_10_masked_sub_pixel_variance16x4_c, aom_highbd_10_masked_sub_pixel_variance16x64_c,
    aom_highbd_10_masked_sub_pixel_variance16x8_c, aom_highbd_10_masked_sub_pixel_variance32x16_c,
    aom_highbd_10_masked_sub_pixel_variance32x32_c, aom_highbd_10_masked_sub_pixel_variance32x64_c,
    aom_highbd_10_masked_sub_pixel_variance32x8_c, aom_highbd_10_masked_sub_pixel_variance4x16_c,
    aom_highbd_10_masked_sub_pixel_variance4x4_c, aom_highbd_10_masked_sub_pixel_variance4x8_c,
    aom_highbd_10_masked_sub_pixel_variance64x128_c,
    aom_highbd_10_masked_sub_pixel_variance64x16_c, aom_highbd_10_masked_sub_pixel_variance64x32_c,
    aom_highbd_10_masked_sub_pixel_variance64x64_c, aom_highbd_10_masked_sub_pixel_variance8x16_c,
    aom_highbd_10_masked_sub_pixel_variance8x32_c, aom_highbd_10_masked_sub_pixel_variance8x4_c,
    aom_highbd_10_masked_sub_pixel_variance8x8_c, aom_highbd_10_obmc_sub_pixel_variance128x128_c,
    aom_highbd_10_obmc_sub_pixel_variance128x64_c, aom_highbd_10_obmc_sub_pixel_variance16x16_c,
    aom_highbd_10_obmc_sub_pixel_variance16x32_c, aom_highbd_10_obmc_sub_pixel_variance16x4_c,
    aom_highbd_10_obmc_sub_pixel_variance16x64_c, aom_highbd_10_obmc_sub_pixel_variance16x8_c,
    aom_highbd_10_obmc_sub_pixel_variance32x16_c, aom_highbd_10_obmc_sub_pixel_variance32x32_c,
    aom_highbd_10_obmc_sub_pixel_variance32x64_c, aom_highbd_10_obmc_sub_pixel_variance32x8_c,
    aom_highbd_10_obmc_sub_pixel_variance4x16_c, aom_highbd_10_obmc_sub_pixel_variance4x4_c,
    aom_highbd_10_obmc_sub_pixel_variance4x8_c, aom_highbd_10_obmc_sub_pixel_variance64x128_c,
    aom_highbd_10_obmc_sub_pixel_variance64x16_c, aom_highbd_10_obmc_sub_pixel_variance64x32_c,
    aom_highbd_10_obmc_sub_pixel_variance64x64_c, aom_highbd_10_obmc_sub_pixel_variance8x16_c,
    aom_highbd_10_obmc_sub_pixel_variance8x32_c, aom_highbd_10_obmc_sub_pixel_variance8x4_c,
    aom_highbd_10_obmc_sub_pixel_variance8x8_c, aom_highbd_10_obmc_variance128x128_c,
    aom_highbd_10_obmc_variance128x64_c, aom_highbd_10_obmc_variance16x16_c,
    aom_highbd_10_obmc_variance16x32_c, aom_highbd_10_obmc_variance16x4_c,
    aom_highbd_10_obmc_variance16x64_c, aom_highbd_10_obmc_variance16x8_c,
    aom_highbd_10_obmc_variance32x16_c, aom_highbd_10_obmc_variance32x32_c,
    aom_highbd_10_obmc_variance32x64_c, aom_highbd_10_obmc_variance32x8_c,
    aom_highbd_10_obmc_variance4x16_c, aom_highbd_10_obmc_variance4x4_c,
    aom_highbd_10_obmc_variance4x8_c, aom_highbd_10_obmc_variance64x128_c,
    aom_highbd_10_obmc_variance64x16_c, aom_highbd_10_obmc_variance64x32_c,
    aom_highbd_10_obmc_variance64x64_c, aom_highbd_10_obmc_variance8x16_c,
    aom_highbd_10_obmc_variance8x32_c, aom_highbd_10_obmc_variance8x4_c,
    aom_highbd_10_obmc_variance8x8_c, aom_highbd_10_sub_pixel_avg_variance128x128_c,
    aom_highbd_10_sub_pixel_avg_variance128x64_c, aom_highbd_10_sub_pixel_avg_variance16x16_c,
    aom_highbd_10_sub_pixel_avg_variance16x32_c, aom_highbd_10_sub_pixel_avg_variance16x4_c,
    aom_highbd_10_sub_pixel_avg_variance16x64_c, aom_highbd_10_sub_pixel_avg_variance16x8_c,
    aom_highbd_10_sub_pixel_avg_variance32x16_c, aom_highbd_10_sub_pixel_avg_variance32x32_c,
    aom_highbd_10_sub_pixel_avg_variance32x64_c, aom_highbd_10_sub_pixel_avg_variance32x8_c,
    aom_highbd_10_sub_pixel_avg_variance4x16_c, aom_highbd_10_sub_pixel_avg_variance4x4_c,
    aom_highbd_10_sub_pixel_avg_variance4x8_c, aom_highbd_10_sub_pixel_avg_variance64x128_c,
    aom_highbd_10_sub_pixel_avg_variance64x16_c, aom_highbd_10_sub_pixel_avg_variance64x32_c,
    aom_highbd_10_sub_pixel_avg_variance64x64_c, aom_highbd_10_sub_pixel_avg_variance8x16_c,
    aom_highbd_10_sub_pixel_avg_variance8x32_c, aom_highbd_10_sub_pixel_avg_variance8x4_c,
    aom_highbd_10_sub_pixel_avg_variance8x8_c, aom_highbd_10_sub_pixel_variance128x128_c,
    aom_highbd_10_sub_pixel_variance128x64_c, aom_highbd_10_sub_pixel_variance16x16_c,
    aom_highbd_10_sub_pixel_variance16x32_c, aom_highbd_10_sub_pixel_variance16x4_c,
    aom_highbd_10_sub_pixel_variance16x64_c, aom_highbd_10_sub_pixel_variance16x8_c,
    aom_highbd_10_sub_pixel_variance32x16_c, aom_highbd_10_sub_pixel_variance32x32_c,
    aom_highbd_10_sub_pixel_variance32x64_c, aom_highbd_10_sub_pixel_variance32x8_c,
    aom_highbd_10_sub_pixel_variance4x16_c, aom_highbd_10_sub_pixel_variance4x4_c,
    aom_highbd_10_sub_pixel_variance4x8_c, aom_highbd_10_sub_pixel_variance64x128_c,
    aom_highbd_10_sub_pixel_variance64x16_c, aom_highbd_10_sub_pixel_variance64x32_c,
    aom_highbd_10_sub_pixel_variance64x64_c, aom_highbd_10_sub_pixel_variance8x16_c,
    aom_highbd_10_sub_pixel_variance8x32_c, aom_highbd_10_sub_pixel_variance8x4_c,
    aom_highbd_10_sub_pixel_variance8x8_c, aom_highbd_12_masked_sub_pixel_variance128x128_c,
    aom_highbd_12_masked_sub_pixel_variance128x64_c,
    aom_highbd_12_masked_sub_pixel_variance16x16_c, aom_highbd_12_masked_sub_pixel_variance16x32_c,
    aom_highbd_12_masked_sub_pixel_variance16x4_c, aom_highbd_12_masked_sub_pixel_variance16x64_c,
    aom_highbd_12_masked_sub_pixel_variance16x8_c, aom_highbd_12_masked_sub_pixel_variance32x16_c,
    aom_highbd_12_masked_sub_pixel_variance32x32_c, aom_highbd_12_masked_sub_pixel_variance32x64_c,
    aom_highbd_12_masked_sub_pixel_variance32x8_c, aom_highbd_12_masked_sub_pixel_variance4x16_c,
    aom_highbd_12_masked_sub_pixel_variance4x4_c, aom_highbd_12_masked_sub_pixel_variance4x8_c,
    aom_highbd_12_masked_sub_pixel_variance64x128_c,
    aom_highbd_12_masked_sub_pixel_variance64x16_c, aom_highbd_12_masked_sub_pixel_variance64x32_c,
    aom_highbd_12_masked_sub_pixel_variance64x64_c, aom_highbd_12_masked_sub_pixel_variance8x16_c,
    aom_highbd_12_masked_sub_pixel_variance8x32_c, aom_highbd_12_masked_sub_pixel_variance8x4_c,
    aom_highbd_12_masked_sub_pixel_variance8x8_c, aom_highbd_12_obmc_sub_pixel_variance128x128_c,
    aom_highbd_12_obmc_sub_pixel_variance128x64_c, aom_highbd_12_obmc_sub_pixel_variance16x16_c,
    aom_highbd_12_obmc_sub_pixel_variance16x32_c, aom_highbd_12_obmc_sub_pixel_variance16x4_c,
    aom_highbd_12_obmc_sub_pixel_variance16x64_c, aom_highbd_12_obmc_sub_pixel_variance16x8_c,
    aom_highbd_12_obmc_sub_pixel_variance32x16_c, aom_highbd_12_obmc_sub_pixel_variance32x32_c,
    aom_highbd_12_obmc_sub_pixel_variance32x64_c, aom_highbd_12_obmc_sub_pixel_variance32x8_c,
    aom_highbd_12_obmc_sub_pixel_variance4x16_c, aom_highbd_12_obmc_sub_pixel_variance4x4_c,
    aom_highbd_12_obmc_sub_pixel_variance4x8_c, aom_highbd_12_obmc_sub_pixel_variance64x128_c,
    aom_highbd_12_obmc_sub_pixel_variance64x16_c, aom_highbd_12_obmc_sub_pixel_variance64x32_c,
    aom_highbd_12_obmc_sub_pixel_variance64x64_c, aom_highbd_12_obmc_sub_pixel_variance8x16_c,
    aom_highbd_12_obmc_sub_pixel_variance8x32_c, aom_highbd_12_obmc_sub_pixel_variance8x4_c,
    aom_highbd_12_obmc_sub_pixel_variance8x8_c, aom_highbd_12_obmc_variance128x128_c,
    aom_highbd_12_obmc_variance128x64_c, aom_highbd_12_obmc_variance16x16_c,
    aom_highbd_12_obmc_variance16x32_c, aom_highbd_12_obmc_variance16x4_c,
    aom_highbd_12_obmc_variance16x64_c, aom_highbd_12_obmc_variance16x8_c,
    aom_highbd_12_obmc_variance32x16_c, aom_highbd_12_obmc_variance32x32_c,
    aom_highbd_12_obmc_variance32x64_c, aom_highbd_12_obmc_variance32x8_c,
    aom_highbd_12_obmc_variance4x16_c, aom_highbd_12_obmc_variance4x4_c,
    aom_highbd_12_obmc_variance4x8_c, aom_highbd_12_obmc_variance64x128_c,
    aom_highbd_12_obmc_variance64x16_c, aom_highbd_12_obmc_variance64x32_c,
    aom_highbd_12_obmc_variance64x64_c, aom_highbd_12_obmc_variance8x16_c,
    aom_highbd_12_obmc_variance8x32_c, aom_highbd_12_obmc_variance8x4_c,
    aom_highbd_12_obmc_variance8x8_c, aom_highbd_12_sub_pixel_avg_variance128x128_c,
    aom_highbd_12_sub_pixel_avg_variance128x64_c, aom_highbd_12_sub_pixel_avg_variance16x16_c,
    aom_highbd_12_sub_pixel_avg_variance16x32_c, aom_highbd_12_sub_pixel_avg_variance16x4_c,
    aom_highbd_12_sub_pixel_avg_variance16x64_c, aom_highbd_12_sub_pixel_avg_variance16x8_c,
    aom_highbd_12_sub_pixel_avg_variance32x16_c, aom_highbd_12_sub_pixel_avg_variance32x32_c,
    aom_highbd_12_sub_pixel_avg_variance32x64_c, aom_highbd_12_sub_pixel_avg_variance32x8_c,
    aom_highbd_12_sub_pixel_avg_variance4x16_c, aom_highbd_12_sub_pixel_avg_variance4x4_c,
    aom_highbd_12_sub_pixel_avg_variance4x8_c, aom_highbd_12_sub_pixel_avg_variance64x128_c,
    aom_highbd_12_sub_pixel_avg_variance64x16_c, aom_highbd_12_sub_pixel_avg_variance64x32_c,
    aom_highbd_12_sub_pixel_avg_variance64x64_c, aom_highbd_12_sub_pixel_avg_variance8x16_c,
    aom_highbd_12_sub_pixel_avg_variance8x32_c, aom_highbd_12_sub_pixel_avg_variance8x4_c,
    aom_highbd_12_sub_pixel_avg_variance8x8_c, aom_highbd_12_sub_pixel_variance128x128_c,
    aom_highbd_12_sub_pixel_variance128x64_c, aom_highbd_12_sub_pixel_variance16x16_c,
    aom_highbd_12_sub_pixel_variance16x32_c, aom_highbd_12_sub_pixel_variance16x4_c,
    aom_highbd_12_sub_pixel_variance16x64_c, aom_highbd_12_sub_pixel_variance16x8_c,
    aom_highbd_12_sub_pixel_variance32x16_c, aom_highbd_12_sub_pixel_variance32x32_c,
    aom_highbd_12_sub_pixel_variance32x64_c, aom_highbd_12_sub_pixel_variance32x8_c,
    aom_highbd_12_sub_pixel_variance4x16_c, aom_highbd_12_sub_pixel_variance4x4_c,
    aom_highbd_12_sub_pixel_variance4x8_c, aom_highbd_12_sub_pixel_variance64x128_c,
    aom_highbd_12_sub_pixel_variance64x16_c, aom_highbd_12_sub_pixel_variance64x32_c,
    aom_highbd_12_sub_pixel_variance64x64_c, aom_highbd_12_sub_pixel_variance8x16_c,
    aom_highbd_12_sub_pixel_variance8x32_c, aom_highbd_12_sub_pixel_variance8x4_c,
    aom_highbd_12_sub_pixel_variance8x8_c, aom_highbd_8_masked_sub_pixel_variance128x128_c,
    aom_highbd_8_masked_sub_pixel_variance128x64_c, aom_highbd_8_masked_sub_pixel_variance16x16_c,
    aom_highbd_8_masked_sub_pixel_variance16x32_c, aom_highbd_8_masked_sub_pixel_variance16x4_c,
    aom_highbd_8_masked_sub_pixel_variance16x64_c, aom_highbd_8_masked_sub_pixel_variance16x8_c,
    aom_highbd_8_masked_sub_pixel_variance32x16_c, aom_highbd_8_masked_sub_pixel_variance32x32_c,
    aom_highbd_8_masked_sub_pixel_variance32x64_c, aom_highbd_8_masked_sub_pixel_variance32x8_c,
    aom_highbd_8_masked_sub_pixel_variance4x16_c, aom_highbd_8_masked_sub_pixel_variance4x4_c,
    aom_highbd_8_masked_sub_pixel_variance4x8_c, aom_highbd_8_masked_sub_pixel_variance64x128_c,
    aom_highbd_8_masked_sub_pixel_variance64x16_c, aom_highbd_8_masked_sub_pixel_variance64x32_c,
    aom_highbd_8_masked_sub_pixel_variance64x64_c, aom_highbd_8_masked_sub_pixel_variance8x16_c,
    aom_highbd_8_masked_sub_pixel_variance8x32_c, aom_highbd_8_masked_sub_pixel_variance8x4_c,
    aom_highbd_8_masked_sub_pixel_variance8x8_c, aom_highbd_8_obmc_sub_pixel_variance128x128_c,
    aom_highbd_8_obmc_sub_pixel_variance128x64_c, aom_highbd_8_obmc_sub_pixel_variance16x16_c,
    aom_highbd_8_obmc_sub_pixel_variance16x32_c, aom_highbd_8_obmc_sub_pixel_variance16x4_c,
    aom_highbd_8_obmc_sub_pixel_variance16x64_c, aom_highbd_8_obmc_sub_pixel_variance16x8_c,
    aom_highbd_8_obmc_sub_pixel_variance32x16_c, aom_highbd_8_obmc_sub_pixel_variance32x32_c,
    aom_highbd_8_obmc_sub_pixel_variance32x64_c, aom_highbd_8_obmc_sub_pixel_variance32x8_c,
    aom_highbd_8_obmc_sub_pixel_variance4x16_c, aom_highbd_8_obmc_sub_pixel_variance4x4_c,
    aom_highbd_8_obmc_sub_pixel_variance4x8_c, aom_highbd_8_obmc_sub_pixel_variance64x128_c,
    aom_highbd_8_obmc_sub_pixel_variance64x16_c, aom_highbd_8_obmc_sub_pixel_variance64x32_c,
    aom_highbd_8_obmc_sub_pixel_variance64x64_c, aom_highbd_8_obmc_sub_pixel_variance8x16_c,
    aom_highbd_8_obmc_sub_pixel_variance8x32_c, aom_highbd_8_obmc_sub_pixel_variance8x4_c,
    aom_highbd_8_obmc_sub_pixel_variance8x8_c, aom_highbd_8_obmc_variance128x128_c,
    aom_highbd_8_obmc_variance128x64_c, aom_highbd_8_obmc_variance16x16_c,
    aom_highbd_8_obmc_variance16x32_c, aom_highbd_8_obmc_variance16x4_c,
    aom_highbd_8_obmc_variance16x64_c, aom_highbd_8_obmc_variance16x8_c,
    aom_highbd_8_obmc_variance32x16_c, aom_highbd_8_obmc_variance32x32_c,
    aom_highbd_8_obmc_variance32x64_c, aom_highbd_8_obmc_variance32x8_c,
    aom_highbd_8_obmc_variance4x16_c, aom_highbd_8_obmc_variance4x4_c,
    aom_highbd_8_obmc_variance4x8_c, aom_highbd_8_obmc_variance64x128_c,
    aom_highbd_8_obmc_variance64x16_c, aom_highbd_8_obmc_variance64x32_c,
    aom_highbd_8_obmc_variance64x64_c, aom_highbd_8_obmc_variance8x16_c,
    aom_highbd_8_obmc_variance8x32_c, aom_highbd_8_obmc_variance8x4_c,
    aom_highbd_8_obmc_variance8x8_c, aom_highbd_8_sub_pixel_avg_variance128x128_c,
    aom_highbd_8_sub_pixel_avg_variance128x64_c, aom_highbd_8_sub_pixel_avg_variance16x16_c,
    aom_highbd_8_sub_pixel_avg_variance16x32_c, aom_highbd_8_sub_pixel_avg_variance16x4_c,
    aom_highbd_8_sub_pixel_avg_variance16x64_c, aom_highbd_8_sub_pixel_avg_variance16x8_c,
    aom_highbd_8_sub_pixel_avg_variance32x16_c, aom_highbd_8_sub_pixel_avg_variance32x32_c,
    aom_highbd_8_sub_pixel_avg_variance32x64_c, aom_highbd_8_sub_pixel_avg_variance32x8_c,
    aom_highbd_8_sub_pixel_avg_variance4x16_c, aom_highbd_8_sub_pixel_avg_variance4x4_c,
    aom_highbd_8_sub_pixel_avg_variance4x8_c, aom_highbd_8_sub_pixel_avg_variance64x128_c,
    aom_highbd_8_sub_pixel_avg_variance64x16_c, aom_highbd_8_sub_pixel_avg_variance64x32_c,
    aom_highbd_8_sub_pixel_avg_variance64x64_c, aom_highbd_8_sub_pixel_avg_variance8x16_c,
    aom_highbd_8_sub_pixel_avg_variance8x32_c, aom_highbd_8_sub_pixel_avg_variance8x4_c,
    aom_highbd_8_sub_pixel_avg_variance8x8_c, aom_highbd_8_sub_pixel_variance128x128_c,
    aom_highbd_8_sub_pixel_variance128x64_c, aom_highbd_8_sub_pixel_variance16x16_c,
    aom_highbd_8_sub_pixel_variance16x32_c, aom_highbd_8_sub_pixel_variance16x4_c,
    aom_highbd_8_sub_pixel_variance16x64_c, aom_highbd_8_sub_pixel_variance16x8_c,
    aom_highbd_8_sub_pixel_variance32x16_c, aom_highbd_8_sub_pixel_variance32x32_c,
    aom_highbd_8_sub_pixel_variance32x64_c, aom_highbd_8_sub_pixel_variance32x8_c,
    aom_highbd_8_sub_pixel_variance4x16_c, aom_highbd_8_sub_pixel_variance4x4_c,
    aom_highbd_8_sub_pixel_variance4x8_c, aom_highbd_8_sub_pixel_variance64x128_c,
    aom_highbd_8_sub_pixel_variance64x16_c, aom_highbd_8_sub_pixel_variance64x32_c,
    aom_highbd_8_sub_pixel_variance64x64_c, aom_highbd_8_sub_pixel_variance8x16_c,
    aom_highbd_8_sub_pixel_variance8x32_c, aom_highbd_8_sub_pixel_variance8x4_c,
    aom_highbd_8_sub_pixel_variance8x8_c, aom_masked_sub_pixel_variance128x128_c,
    aom_masked_sub_pixel_variance128x64_c, aom_masked_sub_pixel_variance16x16_c,
    aom_masked_sub_pixel_variance16x32_c, aom_masked_sub_pixel_variance16x4_c,
    aom_masked_sub_pixel_variance16x64_c, aom_masked_sub_pixel_variance16x8_c,
    aom_masked_sub_pixel_variance32x16_c, aom_masked_sub_pixel_variance32x32_c,
    aom_masked_sub_pixel_variance32x64_c, aom_masked_sub_pixel_variance32x8_c,
    aom_masked_sub_pixel_variance4x16_c, aom_masked_sub_pixel_variance4x4_c,
    aom_masked_sub_pixel_variance4x8_c, aom_masked_sub_pixel_variance64x128_c,
    aom_masked_sub_pixel_variance64x16_c, aom_masked_sub_pixel_variance64x32_c,
    aom_masked_sub_pixel_variance64x64_c, aom_masked_sub_pixel_variance8x16_c,
    aom_masked_sub_pixel_variance8x32_c, aom_masked_sub_pixel_variance8x4_c,
    aom_masked_sub_pixel_variance8x8_c, aom_obmc_sub_pixel_variance128x128_c,
    aom_obmc_sub_pixel_variance128x64_c, aom_obmc_sub_pixel_variance16x16_c,
    aom_obmc_sub_pixel_variance16x32_c, aom_obmc_sub_pixel_variance16x4_c,
    aom_obmc_sub_pixel_variance16x64_c, aom_obmc_sub_pixel_variance16x8_c,
    aom_obmc_sub_pixel_variance32x16_c, aom_obmc_sub_pixel_variance32x32_c,
    aom_obmc_sub_pixel_variance32x64_c, aom_obmc_sub_pixel_variance32x8_c,
    aom_obmc_sub_pixel_variance4x16_c, aom_obmc_sub_pixel_variance4x4_c,
    aom_obmc_sub_pixel_variance4x8_c, aom_obmc_sub_pixel_variance64x128_c,
    aom_obmc_sub_pixel_variance64x16_c, aom_obmc_sub_pixel_variance64x32_c,
    aom_obmc_sub_pixel_variance64x64_c, aom_obmc_sub_pixel_variance8x16_c,
    aom_obmc_sub_pixel_variance8x32_c, aom_obmc_sub_pixel_variance8x4_c,
    aom_obmc_sub_pixel_variance8x8_c, aom_obmc_variance128x128_c, aom_obmc_variance128x64_c,
    aom_obmc_variance16x16_c, aom_obmc_variance16x32_c, aom_obmc_variance16x4_c,
    aom_obmc_variance16x64_c, aom_obmc_variance16x8_c, aom_obmc_variance32x16_c,
    aom_obmc_variance32x32_c, aom_obmc_variance32x64_c, aom_obmc_variance32x8_c,
    aom_obmc_variance4x16_c, aom_obmc_variance4x4_c, aom_obmc_variance4x8_c,
    aom_obmc_variance64x128_c, aom_obmc_variance64x16_c, aom_obmc_variance64x32_c,
    aom_obmc_variance64x64_c, aom_obmc_variance8x16_c, aom_obmc_variance8x32_c,
    aom_obmc_variance8x4_c, aom_obmc_variance8x8_c, aom_sub_pixel_avg_variance128x128_c,
    aom_sub_pixel_avg_variance128x64_c, aom_sub_pixel_avg_variance16x16_c,
    aom_sub_pixel_avg_variance16x32_c, aom_sub_pixel_avg_variance16x4_c,
    aom_sub_pixel_avg_variance16x64_c, aom_sub_pixel_avg_variance16x8_c,
    aom_sub_pixel_avg_variance32x16_c, aom_sub_pixel_avg_variance32x32_c,
    aom_sub_pixel_avg_variance32x64_c, aom_sub_pixel_avg_variance32x8_c,
    aom_sub_pixel_avg_variance4x16_c, aom_sub_pixel_avg_variance4x4_c,
    aom_sub_pixel_avg_variance4x8_c, aom_sub_pixel_avg_variance64x128_c,
    aom_sub_pixel_avg_variance64x16_c, aom_sub_pixel_avg_variance64x32_c,
    aom_sub_pixel_avg_variance64x64_c, aom_sub_pixel_avg_variance8x16_c,
    aom_sub_pixel_avg_variance8x32_c, aom_sub_pixel_avg_variance8x4_c,
    aom_sub_pixel_avg_variance8x8_c, aom_sub_pixel_variance128x128_c,
    aom_sub_pixel_variance128x64_c, aom_sub_pixel_variance16x16_c, aom_sub_pixel_variance16x32_c,
    aom_sub_pixel_variance16x4_c, aom_sub_pixel_variance16x64_c, aom_sub_pixel_variance16x8_c,
    aom_sub_pixel_variance32x16_c, aom_sub_pixel_variance32x32_c, aom_sub_pixel_variance32x64_c,
    aom_sub_pixel_variance32x8_c, aom_sub_pixel_variance4x16_c, aom_sub_pixel_variance4x4_c,
    aom_sub_pixel_variance4x8_c, aom_sub_pixel_variance64x128_c, aom_sub_pixel_variance64x16_c,
    aom_sub_pixel_variance64x32_c, aom_sub_pixel_variance64x64_c, aom_sub_pixel_variance8x16_c,
    aom_sub_pixel_variance8x32_c, aom_sub_pixel_variance8x4_c, aom_sub_pixel_variance8x8_c,
};
#[cfg(target_arch = "x86_64")]
use crate::aom_dsp::variance::{
    aom_highbd_10_variance16x4_c, aom_highbd_10_variance4x16_c, aom_highbd_10_variance4x8_c,
    aom_highbd_10_variance8x4_c, aom_highbd_12_variance128x128_c, aom_highbd_12_variance128x64_c,
    aom_highbd_12_variance16x16_c, aom_highbd_12_variance16x32_c, aom_highbd_12_variance16x4_c,
    aom_highbd_12_variance16x64_c, aom_highbd_12_variance16x8_c, aom_highbd_12_variance32x16_c,
    aom_highbd_12_variance32x32_c, aom_highbd_12_variance32x64_c, aom_highbd_12_variance32x8_c,
    aom_highbd_12_variance4x16_c, aom_highbd_12_variance4x8_c, aom_highbd_12_variance64x128_c,
    aom_highbd_12_variance64x16_c, aom_highbd_12_variance64x32_c, aom_highbd_12_variance64x64_c,
    aom_highbd_12_variance8x16_c, aom_highbd_12_variance8x32_c, aom_highbd_12_variance8x4_c,
    aom_highbd_12_variance8x8_c, aom_highbd_8_variance128x128_c, aom_highbd_8_variance128x64_c,
    aom_highbd_8_variance16x16_c, aom_highbd_8_variance16x32_c, aom_highbd_8_variance16x4_c,
    aom_highbd_8_variance16x64_c, aom_highbd_8_variance16x8_c, aom_highbd_8_variance32x16_c,
    aom_highbd_8_variance32x32_c, aom_highbd_8_variance32x64_c, aom_highbd_8_variance32x8_c,
    aom_highbd_8_variance4x16_c, aom_highbd_8_variance4x8_c, aom_highbd_8_variance64x128_c,
    aom_highbd_8_variance64x16_c, aom_highbd_8_variance64x32_c, aom_highbd_8_variance64x64_c,
    aom_highbd_8_variance8x16_c, aom_highbd_8_variance8x32_c, aom_highbd_8_variance8x4_c,
    aom_highbd_8_variance8x8_c,
};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_ports::bitops::get_msb;
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::aom_scale_rtcd::aom_scale_rtcd;
use crate::aom_scale::generic::yv12config::{
    aom_alloc_frame_buffer, aom_calc_y_stride, aom_free_frame_buffer, aom_realloc_frame_buffer,
};
use crate::aom_scale::generic::yv12extend::{
    aom_extend_frame_borders_c, aom_extend_frame_borders_plane_row_c, aom_yv12_copy_frame_c,
    aom_yv12_copy_u_c, aom_yv12_copy_v_c, aom_yv12_copy_y_c,
};
use crate::av1::common::alloccommon::{
    av1_alloc_above_context_buffers, av1_alloc_restoration_buffers, av1_free_above_context_buffers,
    av1_free_cdef_buffers, av1_free_context_buffers, av1_free_restoration_buffers,
    av1_remove_common,
};
use crate::av1::common::av1_common_int::{
    assign_cur_frame_new_fb, assign_frame_buffer_p, av1_num_planes, calc_mi_size, ensure_mv_buffer,
    frame_is_intra_only, frame_might_allow_ref_frame_mvs, frame_might_allow_warped_motion,
    get_primary_ref_frame_buf, get_ref_frame, get_ref_frame_buf, get_ref_frame_map_idx,
    get_ref_scale_factors, get_ref_scale_factors_const, is_valid_seq_level_idx, set_mi_offsets,
    set_sb_size,
};
use crate::av1::common::av1_loopfilter::av1_loop_filter_init;
use crate::av1::common::av1_rtcd::av1_rtcd;
use crate::av1::common::blockd::{
    has_second_ref, is_inter_block, is_motion_variation_allowed_bsize,
};
use crate::av1::common::cdef::{av1_cdef_frame, av1_cdef_init_fb_row};
use crate::av1::common::cfl::cfl_init;
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high, mi_size_high_log2, mi_size_wide,
    mi_size_wide_log2,
};
use crate::av1::common::entropy::{av1_default_coef_probs, av1_reset_cdf_symbol_counters};
use crate::av1::common::entropymode::av1_setup_frame_contexts;
use crate::av1::common::mv::default_warp_params;
use crate::av1::common::quant_common::av1_qm_init;
use crate::av1::common::reconinter::av1_init_wedge_masks;
use crate::av1::common::reconintra::{av1_allow_intrabc, av1_init_intra_predictors};
use crate::av1::common::resize::{
    av1_realloc_and_scale_if_required, av1_superres_scaled, superres_scaled,
};
use crate::av1::common::restoration::{
    av1_loop_restoration_filter_frame, av1_loop_restoration_precal,
    av1_loop_restoration_save_boundary_lines,
};
use crate::av1::common::scale::{
    av1_is_scaled, av1_is_valid_scale, av1_setup_scale_factors_for_frame,
};
use crate::av1::common::seg_common::{av1_calculate_segdata, segfeatures_copy};
use crate::av1::common::thread_common::{
    av1_cdef_frame_mt, av1_cdef_init_fb_row_mt, av1_loop_filter_dealloc, av1_loop_filter_frame_mt,
    av1_loop_restoration_dealloc, av1_loop_restoration_filter_frame_mt,
};
use crate::av1::common::tile_common::{
    av1_calculate_tile_cols, av1_calculate_tile_rows, av1_get_tile_limits,
};
use crate::av1::common::timing::{
    av1_max_level_bitrate, av1_set_aom_dec_model_info, av1_set_dec_model_op_parameters,
    av1_set_resource_availability_parameters,
};
use crate::av1::encoder::allintra_vis::{
    av1_dealloc_mb_wiener_var_pred_buf, av1_init_mb_ur_var_buffer, av1_init_mb_wiener_var_buffer,
    av1_set_mb_ur_variance, av1_set_mb_wiener_variance,
};
use crate::av1::encoder::aq_complexity::av1_setup_in_frame_q_adj;
use crate::av1::encoder::aq_cyclicrefresh::{
    av1_cyclic_refresh_alloc, av1_cyclic_refresh_free, av1_cyclic_refresh_setup,
};
use crate::av1::encoder::aq_variance::av1_vaq_frame_setup;
use crate::av1::encoder::av1_noise_estimate::{av1_noise_estimate_init, av1_update_noise_estimate};
use crate::av1::encoder::av1_quantize::{av1_init_quantizer, av1_set_quantizer};
use crate::av1::encoder::bitstream::{
    av1_pack_bitstream, av1_write_obu_header, av1_write_sequence_header_obu,
};
use crate::av1::encoder::context_tree::{
    av1_alloc_pmc, av1_free_pc_tree_recursive, av1_free_pmc, av1_free_shared_coeff_buffer,
    av1_free_sms_tree, av1_setup_shared_coeff_buffer, av1_setup_sms_tree,
};
use crate::av1::encoder::dwt::av1_haar_ac_sad_mxn_uint8_input;
use crate::av1::encoder::encode_strategy::{
    av1_calc_refresh_idx_for_intnl_arf, av1_encode_strategy, av1_get_ref_frames,
    get_current_frame_ref_type, is_frame_droppable,
};
use crate::av1::encoder::encodeframe::{av1_encode_frame, av1_get_perpixel_variance};
use crate::av1::encoder::encodeframe_utils::av1_dealloc_mb_data;
use crate::av1::encoder::encoder_alloc::{
    alloc_compound_type_rd_buffers, alloc_mb_mode_info_buffers, alloc_obmc_buffers,
    dealloc_context_buffers_ext, free_thread_data, realloc_and_scale_source,
    release_compound_type_rd_buffers, release_obmc_buffers,
};
use crate::av1::encoder::encoder_utils::{
    av1_apply_active_map, av1_apply_roi_map, av1_determine_sc_tools_with_encoding,
    av1_finalize_encoded_frame, av1_get_enc_border_size, av1_is_integer_mv, av1_is_resize_needed,
    av1_save_all_coding_context, av1_scale_references, av1_select_sb_size,
    av1_set_mb_ssim_rdmult_scaling, av1_set_size_dependent_vars, av1_setup_frame,
    av1_setup_interp_filter_search_mask, av1_update_film_grain_parameters,
    av1_update_film_grain_parameters_seq, default_obmc_probs, default_switchable_interp_probs,
    default_tx_type_probs, default_warped_probs, equal_dimensions_and_border,
    release_scaled_references, restore_all_coding_context, size_in_mi,
};
use crate::av1::encoder::encodetxb::{av1_alloc_txb_buf, av1_free_txb_buf};
use crate::av1::encoder::ethread::{
    av1_cdef_mt_dealloc, av1_init_cdef_worker, av1_init_lr_mt_buffers, av1_row_mt_mem_dealloc,
    av1_row_mt_sync_mem_dealloc, av1_terminate_workers, av1_tf_mt_dealloc, av1_tpl_dealloc,
};
use crate::av1::encoder::firstpass::{
    av1_first_pass, av1_firstpass_info_init, av1_firstpass_info_move_cur_index,
    av1_firstpass_info_move_cur_index_and_pop, av1_free_firstpass_data, av1_noop_first_pass_frame,
    get_fp_block_size, is_fp_wavelet_energy_invalid,
};
use crate::av1::encoder::global_motion_facade::gm_dealloc_data;
use crate::av1::encoder::hash_motion::av1_hash_table_destroy;
use crate::av1::encoder::intra_mode_search::{
    av1_count_colors, av1_count_colors_highbd, av1_count_colors_with_threshold,
};
use crate::av1::encoder::intra_mode_search_utils::{
    is_gradient_caching_for_hog_enabled, is_src_var_for_4x4_sub_blocks_caching_enabled,
};
use crate::av1::encoder::level::{
    av1_decoder_model_try_smooth_buf, av1_get_max_bitrate_for_level, av1_get_max_tiles_for_level,
    av1_get_min_cr_for_level, av1_init_level_info, av1_update_level_info,
};
use crate::av1::encoder::lookahead::{
    av1_lookahead_destroy, av1_lookahead_peek, av1_lookahead_pop, av1_lookahead_push,
};
use crate::av1::encoder::mcomp::{
    av1_init_motion_compensation, av1_init_motion_fpf, av1_init_search_range,
};
use crate::av1::encoder::mv_prec::{
    av1_collect_mv_stats, av1_frame_allows_smart_mv, av1_pick_and_set_high_precision_mv,
    av1_set_high_precision_mv,
};
use crate::av1::encoder::pass2_strategy::{
    av1_init_second_pass, av1_init_single_pass_lap, av1_twopass_postencode_update,
};
use crate::av1::encoder::pickcdef::{av1_cdef_dealloc_data, av1_cdef_search};
use crate::av1::encoder::picklpf::av1_pick_filter_level;
use crate::av1::encoder::pickrst::av1_pick_filter_restoration;
use crate::av1::encoder::ratectrl::{
    av1_adjust_gf_refresh_qp_one_pass_rt, av1_convert_qindex_to_q, av1_encodedframe_overshoot_cbr,
    av1_find_qindex, av1_postencode_drop_cbr, av1_primary_rc_init,
    av1_rc_compute_frame_size_bounds, av1_rc_drop_frame, av1_rc_init, av1_rc_init_minq_luts,
    av1_rc_postencode_update, av1_rc_postencode_update_drop_frame, av1_rc_regulate_q,
    av1_rc_update_framerate, av1_rc_update_rate_correction_factors, av1_set_target_rate,
};
use crate::av1::encoder::rc_utils::{check_reset_rc_flag, set_primary_rc_buffer_sizes};
use crate::av1::encoder::rd::{
    av1_compute_rd_mult_based_on_qindex, av1_init_me_luts, av1_set_rd_speed_thresholds,
};
use crate::av1::encoder::rdopt::coded_to_superres_mi;
use crate::av1::encoder::segmentation::{av1_disable_segmentation, av1_reset_segment_features};
use crate::av1::encoder::speed_features::{
    av1_set_speed_features_framesize_dependent, av1_set_speed_features_framesize_independent,
    av1_set_speed_features_qindex_dependent,
};
use crate::av1::encoder::superres_scale::{
    av1_setup_frame_size, av1_superres_in_recode_allowed, av1_superres_post_encode,
};
use crate::av1::encoder::svc_layercontext::{
    av1_free_svc_cyclic_refresh, av1_one_pass_cbr_svc_start_layer, av1_save_layer_context,
    av1_svc_set_reference_was_previous, av1_svc_update_buffer_slot_refreshed,
    av1_update_layer_context_change_config,
};
use crate::av1::encoder::temporal_filter::{
    av1_estimate_noise_level, av1_tf_info_alloc, av1_tf_info_free, tf_dealloc_data,
};
use crate::av1::encoder::tokenize::free_token_info;
use crate::av1::encoder::tpl_model::{av1_tpl_stats_ready, tpl_dealloc_temp_buffers};
use crate::av1::encoder::types::*;
use crate::av1::encoder::var_based_part::av1_set_variance_partition_thresholds;
use crate::platform::c_assert;
use crate::platform::libm::log1p;
use crate::types::*;
use libc::{free, malloc, memset, rand};

pub const kBlockArea: u32 = 256;
pub const CONFIG_INTERNAL_STATS: i32 = 0;
pub const DEFAULT_EXPLICIT_ORDER_HINT_BITS: i32 = 7;

pub(crate) static av1_ref_frame_flag_list: [u8; 8] = [
    0,
    AOM_LAST_FLAG as i32 as u8,
    AOM_LAST2_FLAG as i32 as u8,
    AOM_LAST3_FLAG as i32 as u8,
    AOM_GOLD_FLAG as i32 as u8,
    AOM_BWD_FLAG as i32 as u8,
    AOM_ALT2_FLAG as i32 as u8,
    AOM_ALT_FLAG as i32 as u8,
];

pub(crate) static disable_order: [MV_REFERENCE_FRAME; 4] = [
    LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
    LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
    ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
];

pub(crate) static ref_frame_priority_order: [MV_REFERENCE_FRAME; 7] = [
    LAST_FRAME as i32 as MV_REFERENCE_FRAME,
    ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
    ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
    LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
];

// ---- High-bitdepth SAD bit-shift wrapper macros (10-bit >> 2, 12-bit >> 4) ----
// For 8-bit highbd, `init_highbd_var_fns` uses the `_c` functions directly.

macro_rules! define_highbd_sad_wrappers {
    ($(($bits10:ident, $bits12:ident, $inner:ident)),* $(,)?) => {
        $(
            // SAFETY: Caller supplies valid high-bitdepth source/reference plane pointers and
            // strides satisfying the block dimensions of `$inner`.
            unsafe extern "C-unwind" fn $bits10(
                src_ptr: *const u8,
                source_stride: i32,
                ref_ptr: *const u8,
                ref_stride: i32,
            ) -> u32 {
                $inner(src_ptr, source_stride, ref_ptr, ref_stride) >> 2
            }

            // SAFETY: Caller supplies valid high-bitdepth source/reference plane pointers and
            // strides satisfying the block dimensions of `$inner`.
            unsafe extern "C-unwind" fn $bits12(
                src_ptr: *const u8,
                source_stride: i32,
                ref_ptr: *const u8,
                ref_stride: i32,
            ) -> u32 {
                $inner(src_ptr, source_stride, ref_ptr, ref_stride) >> 4
            }
        )*
    };
}

macro_rules! define_highbd_sad_avg_wrappers {
    ($(($bits10:ident, $bits12:ident, $inner:ident)),* $(,)?) => {
        $(
            // SAFETY: Caller supplies valid high-bitdepth source, reference, and second_pred
            // plane pointers and strides satisfying the block dimensions of `$inner`.
            unsafe extern "C-unwind" fn $bits10(
                src_ptr: *const u8,
                source_stride: i32,
                ref_ptr: *const u8,
                ref_stride: i32,
                second_pred: *const u8,
            ) -> u32 {
                $inner(src_ptr, source_stride, ref_ptr, ref_stride, second_pred) >> 2
            }

            // SAFETY: Caller supplies valid high-bitdepth source, reference, and second_pred
            // plane pointers and strides satisfying the block dimensions of `$inner`.
            unsafe extern "C-unwind" fn $bits12(
                src_ptr: *const u8,
                source_stride: i32,
                ref_ptr: *const u8,
                ref_stride: i32,
                second_pred: *const u8,
            ) -> u32 {
                $inner(src_ptr, source_stride, ref_ptr, ref_stride, second_pred) >> 4
            }
        )*
    };
}

macro_rules! define_highbd_sad_multi_d_wrappers {
    ($(($bits10:ident, $bits12:ident, $inner:ident)),* $(,)?) => {
        $(
            // SAFETY: Caller supplies valid high-bitdepth source/ref pointer arrays and a
            // writable 4-element `sad_array` initialized to valid `u32` values.
            unsafe extern "C-unwind" fn $bits10(
                src_ptr: *const u8,
                source_stride: i32,
                ref_ptr: *const *const u8,
                ref_stride: i32,
                sad_array: *mut u32,
            ) {
                $inner(src_ptr, source_stride, ref_ptr, ref_stride, sad_array);
                for i in 0..4_usize {
                    *sad_array.add(i) >>= 2;
                }
            }

            // SAFETY: Caller supplies valid high-bitdepth source/ref pointer arrays and a
            // writable 4-element `sad_array` initialized to valid `u32` values.
            unsafe extern "C-unwind" fn $bits12(
                src_ptr: *const u8,
                source_stride: i32,
                ref_ptr: *const *const u8,
                ref_stride: i32,
                sad_array: *mut u32,
            ) {
                $inner(src_ptr, source_stride, ref_ptr, ref_stride, sad_array);
                for i in 0..4_usize {
                    *sad_array.add(i) >>= 4;
                }
            }
        )*
    };
}

macro_rules! define_highbd_masked_sad_wrappers {
    ($(($bits10:ident, $bits12:ident, $inner:ident)),* $(,)?) => {
        $(
            // SAFETY: Caller supplies valid high-bitdepth source, reference, second_pred, and
            // mask buffers and strides satisfying the block dimensions of `$inner`.
            unsafe extern "C-unwind" fn $bits10(
                src_ptr: *const u8,
                source_stride: i32,
                ref_ptr: *const u8,
                ref_stride: i32,
                second_pred_ptr: *const u8,
                m: *const u8,
                m_stride: i32,
                invert_mask: i32,
            ) -> u32 {
                $inner(
                    src_ptr,
                    source_stride,
                    ref_ptr,
                    ref_stride,
                    second_pred_ptr,
                    m,
                    m_stride,
                    invert_mask,
                ) >> 2
            }

            // SAFETY: Caller supplies valid high-bitdepth source, reference, second_pred, and
            // mask buffers and strides satisfying the block dimensions of `$inner`.
            unsafe extern "C-unwind" fn $bits12(
                src_ptr: *const u8,
                source_stride: i32,
                ref_ptr: *const u8,
                ref_stride: i32,
                second_pred_ptr: *const u8,
                m: *const u8,
                m_stride: i32,
                invert_mask: i32,
            ) -> u32 {
                $inner(
                    src_ptr,
                    source_stride,
                    ref_ptr,
                    ref_stride,
                    second_pred_ptr,
                    m,
                    m_stride,
                    invert_mask,
                ) >> 4
            }
        )*
    };
}

macro_rules! define_highbd_obmc_sad_wrappers {
    ($(($bits10:ident, $bits12:ident, $inner:ident)),* $(,)?) => {
        $(
            // SAFETY: Caller supplies valid high-bitdepth reference, weighted source, and mask
            // buffers satisfying the block dimensions of `$inner`.
            unsafe extern "C-unwind" fn $bits10(
                ref_0: *const u8,
                ref_stride: i32,
                wsrc: *const i32,
                msk: *const i32,
            ) -> u32 {
                $inner(ref_0, ref_stride, wsrc, msk) >> 2
            }

            // SAFETY: Caller supplies valid high-bitdepth reference, weighted source, and mask
            // buffers satisfying the block dimensions of `$inner`.
            unsafe extern "C-unwind" fn $bits12(
                ref_0: *const u8,
                ref_stride: i32,
                wsrc: *const i32,
                msk: *const i32,
            ) -> u32 {
                $inner(ref_0, ref_stride, wsrc, msk) >> 4
            }
        )*
    };
}

// === HIGHBD SAD WRAPPERS ===
define_highbd_sad_wrappers!(
    (
        aom_highbd_sad128x128_bits10,
        aom_highbd_sad128x128_bits12,
        aom_highbd_sad128x128_c
    ),
    (
        aom_highbd_sad128x64_bits10,
        aom_highbd_sad128x64_bits12,
        aom_highbd_sad128x64_c
    ),
    (
        aom_highbd_sad16x16_bits10,
        aom_highbd_sad16x16_bits12,
        aom_highbd_sad16x16_c
    ),
    (
        aom_highbd_sad16x32_bits10,
        aom_highbd_sad16x32_bits12,
        aom_highbd_sad16x32_c
    ),
    (
        aom_highbd_sad16x4_bits10,
        aom_highbd_sad16x4_bits12,
        aom_highbd_sad16x4_c
    ),
    (
        aom_highbd_sad16x64_bits10,
        aom_highbd_sad16x64_bits12,
        aom_highbd_sad16x64_c
    ),
    (
        aom_highbd_sad16x8_bits10,
        aom_highbd_sad16x8_bits12,
        aom_highbd_sad16x8_c
    ),
    (
        aom_highbd_sad32x16_bits10,
        aom_highbd_sad32x16_bits12,
        aom_highbd_sad32x16_c
    ),
    (
        aom_highbd_sad32x32_bits10,
        aom_highbd_sad32x32_bits12,
        aom_highbd_sad32x32_c
    ),
    (
        aom_highbd_sad32x64_bits10,
        aom_highbd_sad32x64_bits12,
        aom_highbd_sad32x64_c
    ),
    (
        aom_highbd_sad32x8_bits10,
        aom_highbd_sad32x8_bits12,
        aom_highbd_sad32x8_c
    ),
    (
        aom_highbd_sad4x16_bits10,
        aom_highbd_sad4x16_bits12,
        aom_highbd_sad4x16_c
    ),
    (
        aom_highbd_sad4x4_bits10,
        aom_highbd_sad4x4_bits12,
        aom_highbd_sad4x4_c
    ),
    (
        aom_highbd_sad4x8_bits10,
        aom_highbd_sad4x8_bits12,
        aom_highbd_sad4x8_c
    ),
    (
        aom_highbd_sad64x128_bits10,
        aom_highbd_sad64x128_bits12,
        aom_highbd_sad64x128_c
    ),
    (
        aom_highbd_sad64x16_bits10,
        aom_highbd_sad64x16_bits12,
        aom_highbd_sad64x16_c
    ),
    (
        aom_highbd_sad64x32_bits10,
        aom_highbd_sad64x32_bits12,
        aom_highbd_sad64x32_c
    ),
    (
        aom_highbd_sad64x64_bits10,
        aom_highbd_sad64x64_bits12,
        aom_highbd_sad64x64_c
    ),
    (
        aom_highbd_sad8x16_bits10,
        aom_highbd_sad8x16_bits12,
        aom_highbd_sad8x16_c
    ),
    (
        aom_highbd_sad8x32_bits10,
        aom_highbd_sad8x32_bits12,
        aom_highbd_sad8x32_c
    ),
    (
        aom_highbd_sad8x4_bits10,
        aom_highbd_sad8x4_bits12,
        aom_highbd_sad8x4_c
    ),
    (
        aom_highbd_sad8x8_bits10,
        aom_highbd_sad8x8_bits12,
        aom_highbd_sad8x8_c
    ),
    (
        aom_highbd_sad_skip_128x128_bits10,
        aom_highbd_sad_skip_128x128_bits12,
        aom_highbd_sad_skip_128x128_c
    ),
    (
        aom_highbd_sad_skip_128x64_bits10,
        aom_highbd_sad_skip_128x64_bits12,
        aom_highbd_sad_skip_128x64_c
    ),
    (
        aom_highbd_sad_skip_16x16_bits10,
        aom_highbd_sad_skip_16x16_bits12,
        aom_highbd_sad_skip_16x16_c
    ),
    (
        aom_highbd_sad_skip_16x32_bits10,
        aom_highbd_sad_skip_16x32_bits12,
        aom_highbd_sad_skip_16x32_c
    ),
    (
        aom_highbd_sad_skip_16x64_bits10,
        aom_highbd_sad_skip_16x64_bits12,
        aom_highbd_sad_skip_16x64_c
    ),
    (
        aom_highbd_sad_skip_32x16_bits10,
        aom_highbd_sad_skip_32x16_bits12,
        aom_highbd_sad_skip_32x16_c
    ),
    (
        aom_highbd_sad_skip_32x32_bits10,
        aom_highbd_sad_skip_32x32_bits12,
        aom_highbd_sad_skip_32x32_c
    ),
    (
        aom_highbd_sad_skip_32x64_bits10,
        aom_highbd_sad_skip_32x64_bits12,
        aom_highbd_sad_skip_32x64_c
    ),
    (
        aom_highbd_sad_skip_4x16_bits10,
        aom_highbd_sad_skip_4x16_bits12,
        aom_highbd_sad_skip_4x16_c
    ),
    (
        aom_highbd_sad_skip_64x128_bits10,
        aom_highbd_sad_skip_64x128_bits12,
        aom_highbd_sad_skip_64x128_c
    ),
    (
        aom_highbd_sad_skip_64x16_bits10,
        aom_highbd_sad_skip_64x16_bits12,
        aom_highbd_sad_skip_64x16_c
    ),
    (
        aom_highbd_sad_skip_64x32_bits10,
        aom_highbd_sad_skip_64x32_bits12,
        aom_highbd_sad_skip_64x32_c
    ),
    (
        aom_highbd_sad_skip_64x64_bits10,
        aom_highbd_sad_skip_64x64_bits12,
        aom_highbd_sad_skip_64x64_c
    ),
    (
        aom_highbd_sad_skip_8x16_bits10,
        aom_highbd_sad_skip_8x16_bits12,
        aom_highbd_sad_skip_8x16_c
    ),
    (
        aom_highbd_sad_skip_8x32_bits10,
        aom_highbd_sad_skip_8x32_bits12,
        aom_highbd_sad_skip_8x32_c
    ),
);

define_highbd_sad_avg_wrappers!(
    (
        aom_highbd_sad128x128_avg_bits10,
        aom_highbd_sad128x128_avg_bits12,
        aom_highbd_sad128x128_avg_c
    ),
    (
        aom_highbd_sad128x64_avg_bits10,
        aom_highbd_sad128x64_avg_bits12,
        aom_highbd_sad128x64_avg_c
    ),
    (
        aom_highbd_sad16x16_avg_bits10,
        aom_highbd_sad16x16_avg_bits12,
        aom_highbd_sad16x16_avg_c
    ),
    (
        aom_highbd_sad16x32_avg_bits10,
        aom_highbd_sad16x32_avg_bits12,
        aom_highbd_sad16x32_avg_c
    ),
    (
        aom_highbd_sad16x64_avg_bits10,
        aom_highbd_sad16x64_avg_bits12,
        aom_highbd_sad16x64_avg_c
    ),
    (
        aom_highbd_sad16x8_avg_bits10,
        aom_highbd_sad16x8_avg_bits12,
        aom_highbd_sad16x8_avg_c
    ),
    (
        aom_highbd_sad32x16_avg_bits10,
        aom_highbd_sad32x16_avg_bits12,
        aom_highbd_sad32x16_avg_c
    ),
    (
        aom_highbd_sad32x32_avg_bits10,
        aom_highbd_sad32x32_avg_bits12,
        aom_highbd_sad32x32_avg_c
    ),
    (
        aom_highbd_sad32x64_avg_bits10,
        aom_highbd_sad32x64_avg_bits12,
        aom_highbd_sad32x64_avg_c
    ),
    (
        aom_highbd_sad32x8_avg_bits10,
        aom_highbd_sad32x8_avg_bits12,
        aom_highbd_sad32x8_avg_c
    ),
    (
        aom_highbd_sad64x128_avg_bits10,
        aom_highbd_sad64x128_avg_bits12,
        aom_highbd_sad64x128_avg_c
    ),
    (
        aom_highbd_sad64x16_avg_bits10,
        aom_highbd_sad64x16_avg_bits12,
        aom_highbd_sad64x16_avg_c
    ),
    (
        aom_highbd_sad64x32_avg_bits10,
        aom_highbd_sad64x32_avg_bits12,
        aom_highbd_sad64x32_avg_c
    ),
    (
        aom_highbd_sad64x64_avg_bits10,
        aom_highbd_sad64x64_avg_bits12,
        aom_highbd_sad64x64_avg_c
    ),
    (
        aom_highbd_sad8x16_avg_bits10,
        aom_highbd_sad8x16_avg_bits12,
        aom_highbd_sad8x16_avg_c
    ),
    (
        aom_highbd_sad8x32_avg_bits10,
        aom_highbd_sad8x32_avg_bits12,
        aom_highbd_sad8x32_avg_c
    ),
    (
        aom_highbd_sad8x8_avg_bits10,
        aom_highbd_sad8x8_avg_bits12,
        aom_highbd_sad8x8_avg_c
    ),
);

define_highbd_sad_multi_d_wrappers!(
    (
        aom_highbd_sad128x128x3d_bits10,
        aom_highbd_sad128x128x3d_bits12,
        aom_highbd_sad128x128x3d_c
    ),
    (
        aom_highbd_sad128x128x4d_bits10,
        aom_highbd_sad128x128x4d_bits12,
        aom_highbd_sad128x128x4d_c
    ),
    (
        aom_highbd_sad128x64x3d_bits10,
        aom_highbd_sad128x64x3d_bits12,
        aom_highbd_sad128x64x3d_c
    ),
    (
        aom_highbd_sad128x64x4d_bits10,
        aom_highbd_sad128x64x4d_bits12,
        aom_highbd_sad128x64x4d_c
    ),
    (
        aom_highbd_sad16x16x3d_bits10,
        aom_highbd_sad16x16x3d_bits12,
        aom_highbd_sad16x16x3d_c
    ),
    (
        aom_highbd_sad16x16x4d_bits10,
        aom_highbd_sad16x16x4d_bits12,
        aom_highbd_sad16x16x4d_c
    ),
    (
        aom_highbd_sad16x32x3d_bits10,
        aom_highbd_sad16x32x3d_bits12,
        aom_highbd_sad16x32x3d_c
    ),
    (
        aom_highbd_sad16x32x4d_bits10,
        aom_highbd_sad16x32x4d_bits12,
        aom_highbd_sad16x32x4d_c
    ),
    (
        aom_highbd_sad16x4x3d_bits10,
        aom_highbd_sad16x4x3d_bits12,
        aom_highbd_sad16x4x3d_c
    ),
    (
        aom_highbd_sad16x4x4d_bits10,
        aom_highbd_sad16x4x4d_bits12,
        aom_highbd_sad16x4x4d_c
    ),
    (
        aom_highbd_sad16x64x3d_bits10,
        aom_highbd_sad16x64x3d_bits12,
        aom_highbd_sad16x64x3d_c
    ),
    (
        aom_highbd_sad16x64x4d_bits10,
        aom_highbd_sad16x64x4d_bits12,
        aom_highbd_sad16x64x4d_c
    ),
    (
        aom_highbd_sad16x8x3d_bits10,
        aom_highbd_sad16x8x3d_bits12,
        aom_highbd_sad16x8x3d_c
    ),
    (
        aom_highbd_sad16x8x4d_bits10,
        aom_highbd_sad16x8x4d_bits12,
        aom_highbd_sad16x8x4d_c
    ),
    (
        aom_highbd_sad32x16x3d_bits10,
        aom_highbd_sad32x16x3d_bits12,
        aom_highbd_sad32x16x3d_c
    ),
    (
        aom_highbd_sad32x16x4d_bits10,
        aom_highbd_sad32x16x4d_bits12,
        aom_highbd_sad32x16x4d_c
    ),
    (
        aom_highbd_sad32x32x3d_bits10,
        aom_highbd_sad32x32x3d_bits12,
        aom_highbd_sad32x32x3d_c
    ),
    (
        aom_highbd_sad32x32x4d_bits10,
        aom_highbd_sad32x32x4d_bits12,
        aom_highbd_sad32x32x4d_c
    ),
    (
        aom_highbd_sad32x64x3d_bits10,
        aom_highbd_sad32x64x3d_bits12,
        aom_highbd_sad32x64x3d_c
    ),
    (
        aom_highbd_sad32x64x4d_bits10,
        aom_highbd_sad32x64x4d_bits12,
        aom_highbd_sad32x64x4d_c
    ),
    (
        aom_highbd_sad32x8x3d_bits10,
        aom_highbd_sad32x8x3d_bits12,
        aom_highbd_sad32x8x3d_c
    ),
    (
        aom_highbd_sad32x8x4d_bits10,
        aom_highbd_sad32x8x4d_bits12,
        aom_highbd_sad32x8x4d_c
    ),
    (
        aom_highbd_sad4x16x3d_bits10,
        aom_highbd_sad4x16x3d_bits12,
        aom_highbd_sad4x16x3d_c
    ),
    (
        aom_highbd_sad4x16x4d_bits10,
        aom_highbd_sad4x16x4d_bits12,
        aom_highbd_sad4x16x4d_c
    ),
    (
        aom_highbd_sad4x4x3d_bits10,
        aom_highbd_sad4x4x3d_bits12,
        aom_highbd_sad4x4x3d_c
    ),
    (
        aom_highbd_sad4x4x4d_bits10,
        aom_highbd_sad4x4x4d_bits12,
        aom_highbd_sad4x4x4d_c
    ),
    (
        aom_highbd_sad4x8x3d_bits10,
        aom_highbd_sad4x8x3d_bits12,
        aom_highbd_sad4x8x3d_c
    ),
    (
        aom_highbd_sad4x8x4d_bits10,
        aom_highbd_sad4x8x4d_bits12,
        aom_highbd_sad4x8x4d_c
    ),
    (
        aom_highbd_sad64x128x3d_bits10,
        aom_highbd_sad64x128x3d_bits12,
        aom_highbd_sad64x128x3d_c
    ),
    (
        aom_highbd_sad64x128x4d_bits10,
        aom_highbd_sad64x128x4d_bits12,
        aom_highbd_sad64x128x4d_c
    ),
    (
        aom_highbd_sad64x16x3d_bits10,
        aom_highbd_sad64x16x3d_bits12,
        aom_highbd_sad64x16x3d_c
    ),
    (
        aom_highbd_sad64x16x4d_bits10,
        aom_highbd_sad64x16x4d_bits12,
        aom_highbd_sad64x16x4d_c
    ),
    (
        aom_highbd_sad64x32x3d_bits10,
        aom_highbd_sad64x32x3d_bits12,
        aom_highbd_sad64x32x3d_c
    ),
    (
        aom_highbd_sad64x32x4d_bits10,
        aom_highbd_sad64x32x4d_bits12,
        aom_highbd_sad64x32x4d_c
    ),
    (
        aom_highbd_sad64x64x3d_bits10,
        aom_highbd_sad64x64x3d_bits12,
        aom_highbd_sad64x64x3d_c
    ),
    (
        aom_highbd_sad64x64x4d_bits10,
        aom_highbd_sad64x64x4d_bits12,
        aom_highbd_sad64x64x4d_c
    ),
    (
        aom_highbd_sad8x16x3d_bits10,
        aom_highbd_sad8x16x3d_bits12,
        aom_highbd_sad8x16x3d_c
    ),
    (
        aom_highbd_sad8x16x4d_bits10,
        aom_highbd_sad8x16x4d_bits12,
        aom_highbd_sad8x16x4d_c
    ),
    (
        aom_highbd_sad8x32x3d_bits10,
        aom_highbd_sad8x32x3d_bits12,
        aom_highbd_sad8x32x3d_c
    ),
    (
        aom_highbd_sad8x32x4d_bits10,
        aom_highbd_sad8x32x4d_bits12,
        aom_highbd_sad8x32x4d_c
    ),
    (
        aom_highbd_sad8x4x3d_bits10,
        aom_highbd_sad8x4x3d_bits12,
        aom_highbd_sad8x4x3d_c
    ),
    (
        aom_highbd_sad8x4x4d_bits10,
        aom_highbd_sad8x4x4d_bits12,
        aom_highbd_sad8x4x4d_c
    ),
    (
        aom_highbd_sad8x8x3d_bits10,
        aom_highbd_sad8x8x3d_bits12,
        aom_highbd_sad8x8x3d_c
    ),
    (
        aom_highbd_sad8x8x4d_bits10,
        aom_highbd_sad8x8x4d_bits12,
        aom_highbd_sad8x8x4d_c
    ),
    (
        aom_highbd_sad_skip_128x128x4d_bits10,
        aom_highbd_sad_skip_128x128x4d_bits12,
        aom_highbd_sad_skip_128x128x4d_c
    ),
    (
        aom_highbd_sad_skip_128x64x4d_bits10,
        aom_highbd_sad_skip_128x64x4d_bits12,
        aom_highbd_sad_skip_128x64x4d_c
    ),
    (
        aom_highbd_sad_skip_16x16x4d_bits10,
        aom_highbd_sad_skip_16x16x4d_bits12,
        aom_highbd_sad_skip_16x16x4d_c
    ),
    (
        aom_highbd_sad_skip_16x32x4d_bits10,
        aom_highbd_sad_skip_16x32x4d_bits12,
        aom_highbd_sad_skip_16x32x4d_c
    ),
    (
        aom_highbd_sad_skip_16x64x4d_bits10,
        aom_highbd_sad_skip_16x64x4d_bits12,
        aom_highbd_sad_skip_16x64x4d_c
    ),
    (
        aom_highbd_sad_skip_32x16x4d_bits10,
        aom_highbd_sad_skip_32x16x4d_bits12,
        aom_highbd_sad_skip_32x16x4d_c
    ),
    (
        aom_highbd_sad_skip_32x32x4d_bits10,
        aom_highbd_sad_skip_32x32x4d_bits12,
        aom_highbd_sad_skip_32x32x4d_c
    ),
    (
        aom_highbd_sad_skip_32x64x4d_bits10,
        aom_highbd_sad_skip_32x64x4d_bits12,
        aom_highbd_sad_skip_32x64x4d_c
    ),
    (
        aom_highbd_sad_skip_4x16x4d_bits10,
        aom_highbd_sad_skip_4x16x4d_bits12,
        aom_highbd_sad_skip_4x16x4d_c
    ),
    (
        aom_highbd_sad_skip_64x128x4d_bits10,
        aom_highbd_sad_skip_64x128x4d_bits12,
        aom_highbd_sad_skip_64x128x4d_c
    ),
    (
        aom_highbd_sad_skip_64x16x4d_bits10,
        aom_highbd_sad_skip_64x16x4d_bits12,
        aom_highbd_sad_skip_64x16x4d_c
    ),
    (
        aom_highbd_sad_skip_64x32x4d_bits10,
        aom_highbd_sad_skip_64x32x4d_bits12,
        aom_highbd_sad_skip_64x32x4d_c
    ),
    (
        aom_highbd_sad_skip_64x64x4d_bits10,
        aom_highbd_sad_skip_64x64x4d_bits12,
        aom_highbd_sad_skip_64x64x4d_c
    ),
    (
        aom_highbd_sad_skip_8x16x4d_bits10,
        aom_highbd_sad_skip_8x16x4d_bits12,
        aom_highbd_sad_skip_8x16x4d_c
    ),
    (
        aom_highbd_sad_skip_8x32x4d_bits10,
        aom_highbd_sad_skip_8x32x4d_bits12,
        aom_highbd_sad_skip_8x32x4d_c
    ),
);

define_highbd_masked_sad_wrappers!(
    (
        aom_highbd_masked_sad128x128_bits10,
        aom_highbd_masked_sad128x128_bits12,
        aom_highbd_masked_sad128x128_c
    ),
    (
        aom_highbd_masked_sad128x64_bits10,
        aom_highbd_masked_sad128x64_bits12,
        aom_highbd_masked_sad128x64_c
    ),
    (
        aom_highbd_masked_sad16x16_bits10,
        aom_highbd_masked_sad16x16_bits12,
        aom_highbd_masked_sad16x16_c
    ),
    (
        aom_highbd_masked_sad16x32_bits10,
        aom_highbd_masked_sad16x32_bits12,
        aom_highbd_masked_sad16x32_c
    ),
    (
        aom_highbd_masked_sad16x4_bits10,
        aom_highbd_masked_sad16x4_bits12,
        aom_highbd_masked_sad16x4_c
    ),
    (
        aom_highbd_masked_sad16x64_bits10,
        aom_highbd_masked_sad16x64_bits12,
        aom_highbd_masked_sad16x64_c
    ),
    (
        aom_highbd_masked_sad16x8_bits10,
        aom_highbd_masked_sad16x8_bits12,
        aom_highbd_masked_sad16x8_c
    ),
    (
        aom_highbd_masked_sad32x16_bits10,
        aom_highbd_masked_sad32x16_bits12,
        aom_highbd_masked_sad32x16_c
    ),
    (
        aom_highbd_masked_sad32x32_bits10,
        aom_highbd_masked_sad32x32_bits12,
        aom_highbd_masked_sad32x32_c
    ),
    (
        aom_highbd_masked_sad32x64_bits10,
        aom_highbd_masked_sad32x64_bits12,
        aom_highbd_masked_sad32x64_c
    ),
    (
        aom_highbd_masked_sad32x8_bits10,
        aom_highbd_masked_sad32x8_bits12,
        aom_highbd_masked_sad32x8_c
    ),
    (
        aom_highbd_masked_sad4x16_bits10,
        aom_highbd_masked_sad4x16_bits12,
        aom_highbd_masked_sad4x16_c
    ),
    (
        aom_highbd_masked_sad4x4_bits10,
        aom_highbd_masked_sad4x4_bits12,
        aom_highbd_masked_sad4x4_c
    ),
    (
        aom_highbd_masked_sad4x8_bits10,
        aom_highbd_masked_sad4x8_bits12,
        aom_highbd_masked_sad4x8_c
    ),
    (
        aom_highbd_masked_sad64x128_bits10,
        aom_highbd_masked_sad64x128_bits12,
        aom_highbd_masked_sad64x128_c
    ),
    (
        aom_highbd_masked_sad64x16_bits10,
        aom_highbd_masked_sad64x16_bits12,
        aom_highbd_masked_sad64x16_c
    ),
    (
        aom_highbd_masked_sad64x32_bits10,
        aom_highbd_masked_sad64x32_bits12,
        aom_highbd_masked_sad64x32_c
    ),
    (
        aom_highbd_masked_sad64x64_bits10,
        aom_highbd_masked_sad64x64_bits12,
        aom_highbd_masked_sad64x64_c
    ),
    (
        aom_highbd_masked_sad8x16_bits10,
        aom_highbd_masked_sad8x16_bits12,
        aom_highbd_masked_sad8x16_c
    ),
    (
        aom_highbd_masked_sad8x32_bits10,
        aom_highbd_masked_sad8x32_bits12,
        aom_highbd_masked_sad8x32_c
    ),
    (
        aom_highbd_masked_sad8x4_bits10,
        aom_highbd_masked_sad8x4_bits12,
        aom_highbd_masked_sad8x4_c
    ),
    (
        aom_highbd_masked_sad8x8_bits10,
        aom_highbd_masked_sad8x8_bits12,
        aom_highbd_masked_sad8x8_c
    ),
);

define_highbd_obmc_sad_wrappers!(
    (
        aom_highbd_obmc_sad128x128_bits10,
        aom_highbd_obmc_sad128x128_bits12,
        aom_highbd_obmc_sad128x128_c
    ),
    (
        aom_highbd_obmc_sad128x64_bits10,
        aom_highbd_obmc_sad128x64_bits12,
        aom_highbd_obmc_sad128x64_c
    ),
    (
        aom_highbd_obmc_sad16x16_bits10,
        aom_highbd_obmc_sad16x16_bits12,
        aom_highbd_obmc_sad16x16_c
    ),
    (
        aom_highbd_obmc_sad16x32_bits10,
        aom_highbd_obmc_sad16x32_bits12,
        aom_highbd_obmc_sad16x32_c
    ),
    (
        aom_highbd_obmc_sad16x4_bits10,
        aom_highbd_obmc_sad16x4_bits12,
        aom_highbd_obmc_sad16x4_c
    ),
    (
        aom_highbd_obmc_sad16x64_bits10,
        aom_highbd_obmc_sad16x64_bits12,
        aom_highbd_obmc_sad16x64_c
    ),
    (
        aom_highbd_obmc_sad16x8_bits10,
        aom_highbd_obmc_sad16x8_bits12,
        aom_highbd_obmc_sad16x8_c
    ),
    (
        aom_highbd_obmc_sad32x16_bits10,
        aom_highbd_obmc_sad32x16_bits12,
        aom_highbd_obmc_sad32x16_c
    ),
    (
        aom_highbd_obmc_sad32x32_bits10,
        aom_highbd_obmc_sad32x32_bits12,
        aom_highbd_obmc_sad32x32_c
    ),
    (
        aom_highbd_obmc_sad32x64_bits10,
        aom_highbd_obmc_sad32x64_bits12,
        aom_highbd_obmc_sad32x64_c
    ),
    (
        aom_highbd_obmc_sad32x8_bits10,
        aom_highbd_obmc_sad32x8_bits12,
        aom_highbd_obmc_sad32x8_c
    ),
    (
        aom_highbd_obmc_sad4x16_bits10,
        aom_highbd_obmc_sad4x16_bits12,
        aom_highbd_obmc_sad4x16_c
    ),
    (
        aom_highbd_obmc_sad4x4_bits10,
        aom_highbd_obmc_sad4x4_bits12,
        aom_highbd_obmc_sad4x4_c
    ),
    (
        aom_highbd_obmc_sad4x8_bits10,
        aom_highbd_obmc_sad4x8_bits12,
        aom_highbd_obmc_sad4x8_c
    ),
    (
        aom_highbd_obmc_sad64x128_bits10,
        aom_highbd_obmc_sad64x128_bits12,
        aom_highbd_obmc_sad64x128_c
    ),
    (
        aom_highbd_obmc_sad64x16_bits10,
        aom_highbd_obmc_sad64x16_bits12,
        aom_highbd_obmc_sad64x16_c
    ),
    (
        aom_highbd_obmc_sad64x32_bits10,
        aom_highbd_obmc_sad64x32_bits12,
        aom_highbd_obmc_sad64x32_c
    ),
    (
        aom_highbd_obmc_sad64x64_bits10,
        aom_highbd_obmc_sad64x64_bits12,
        aom_highbd_obmc_sad64x64_c
    ),
    (
        aom_highbd_obmc_sad8x16_bits10,
        aom_highbd_obmc_sad8x16_bits12,
        aom_highbd_obmc_sad8x16_c
    ),
    (
        aom_highbd_obmc_sad8x32_bits10,
        aom_highbd_obmc_sad8x32_bits12,
        aom_highbd_obmc_sad8x32_c
    ),
    (
        aom_highbd_obmc_sad8x4_bits10,
        aom_highbd_obmc_sad8x4_bits12,
        aom_highbd_obmc_sad8x4_c
    ),
    (
        aom_highbd_obmc_sad8x8_bits10,
        aom_highbd_obmc_sad8x8_bits12,
        aom_highbd_obmc_sad8x8_c
    ),
);

fn load_lowbd_vf_table() -> [aom_variance_fn_t; 22] {
    let mut vf: [aom_variance_fn_t; 22] = [None; 22];
    vf[BLOCK_4X4 as usize] = *aom_variance4x4;
    vf[BLOCK_4X8 as usize] = *aom_variance4x8;
    vf[BLOCK_8X4 as usize] = *aom_variance8x4;
    vf[BLOCK_8X8 as usize] = *aom_variance8x8;
    vf[BLOCK_8X16 as usize] = *aom_variance8x16;
    vf[BLOCK_16X8 as usize] = *aom_variance16x8;
    vf[BLOCK_16X16 as usize] = *aom_variance16x16;
    vf[BLOCK_16X32 as usize] = *aom_variance16x32;
    vf[BLOCK_32X16 as usize] = *aom_variance32x16;
    vf[BLOCK_32X32 as usize] = *aom_variance32x32;
    vf[BLOCK_32X64 as usize] = *aom_variance32x64;
    vf[BLOCK_64X32 as usize] = *aom_variance64x32;
    vf[BLOCK_64X64 as usize] = *aom_variance64x64;
    vf[BLOCK_64X128 as usize] = *aom_variance64x128;
    vf[BLOCK_128X64 as usize] = *aom_variance128x64;
    vf[BLOCK_128X128 as usize] = *aom_variance128x128;
    vf[BLOCK_4X16 as usize] = *aom_variance4x16;
    vf[BLOCK_16X4 as usize] = *aom_variance16x4;
    vf[BLOCK_8X32 as usize] = *aom_variance8x32;
    vf[BLOCK_32X8 as usize] = *aom_variance32x8;
    vf[BLOCK_16X64 as usize] = *aom_variance16x64;
    vf[BLOCK_64X16 as usize] = *aom_variance64x16;
    vf
}

#[cfg(target_arch = "aarch64")]
fn load_highbd_vf_table(bit_depth: u32) -> [aom_variance_fn_t; 22] {
    let mut vf: [aom_variance_fn_t; 22] = [None; 22];
    match bit_depth {
        8 => {
            vf[BLOCK_4X4 as usize] = *aom_highbd_8_variance4x4;
            vf[BLOCK_4X8 as usize] = *aom_highbd_8_variance4x8;
            vf[BLOCK_8X4 as usize] = *aom_highbd_8_variance8x4;
            vf[BLOCK_8X8 as usize] = *aom_highbd_8_variance8x8;
            vf[BLOCK_8X16 as usize] = *aom_highbd_8_variance8x16;
            vf[BLOCK_16X8 as usize] = *aom_highbd_8_variance16x8;
            vf[BLOCK_16X16 as usize] = *aom_highbd_8_variance16x16;
            vf[BLOCK_16X32 as usize] = *aom_highbd_8_variance16x32;
            vf[BLOCK_32X16 as usize] = *aom_highbd_8_variance32x16;
            vf[BLOCK_32X32 as usize] = *aom_highbd_8_variance32x32;
            vf[BLOCK_32X64 as usize] = *aom_highbd_8_variance32x64;
            vf[BLOCK_64X32 as usize] = *aom_highbd_8_variance64x32;
            vf[BLOCK_64X64 as usize] = *aom_highbd_8_variance64x64;
            vf[BLOCK_64X128 as usize] = *aom_highbd_8_variance64x128;
            vf[BLOCK_128X64 as usize] = *aom_highbd_8_variance128x64;
            vf[BLOCK_128X128 as usize] = *aom_highbd_8_variance128x128;
            vf[BLOCK_4X16 as usize] = *aom_highbd_8_variance4x16;
            vf[BLOCK_16X4 as usize] = *aom_highbd_8_variance16x4;
            vf[BLOCK_8X32 as usize] = *aom_highbd_8_variance8x32;
            vf[BLOCK_32X8 as usize] = *aom_highbd_8_variance32x8;
            vf[BLOCK_16X64 as usize] = *aom_highbd_8_variance16x64;
            vf[BLOCK_64X16 as usize] = *aom_highbd_8_variance64x16;
        }
        10 => {
            vf[BLOCK_4X4 as usize] = *aom_highbd_10_variance4x4;
            vf[BLOCK_4X8 as usize] = *aom_highbd_10_variance4x8;
            vf[BLOCK_8X4 as usize] = *aom_highbd_10_variance8x4;
            vf[BLOCK_8X8 as usize] = *aom_highbd_10_variance8x8;
            vf[BLOCK_8X16 as usize] = *aom_highbd_10_variance8x16;
            vf[BLOCK_16X8 as usize] = *aom_highbd_10_variance16x8;
            vf[BLOCK_16X16 as usize] = *aom_highbd_10_variance16x16;
            vf[BLOCK_16X32 as usize] = *aom_highbd_10_variance16x32;
            vf[BLOCK_32X16 as usize] = *aom_highbd_10_variance32x16;
            vf[BLOCK_32X32 as usize] = *aom_highbd_10_variance32x32;
            vf[BLOCK_32X64 as usize] = *aom_highbd_10_variance32x64;
            vf[BLOCK_64X32 as usize] = *aom_highbd_10_variance64x32;
            vf[BLOCK_64X64 as usize] = *aom_highbd_10_variance64x64;
            vf[BLOCK_64X128 as usize] = *aom_highbd_10_variance64x128;
            vf[BLOCK_128X64 as usize] = *aom_highbd_10_variance128x64;
            vf[BLOCK_128X128 as usize] = *aom_highbd_10_variance128x128;
            vf[BLOCK_4X16 as usize] = *aom_highbd_10_variance4x16;
            vf[BLOCK_16X4 as usize] = *aom_highbd_10_variance16x4;
            vf[BLOCK_8X32 as usize] = *aom_highbd_10_variance8x32;
            vf[BLOCK_32X8 as usize] = *aom_highbd_10_variance32x8;
            vf[BLOCK_16X64 as usize] = *aom_highbd_10_variance16x64;
            vf[BLOCK_64X16 as usize] = *aom_highbd_10_variance64x16;
        }
        12 => {
            vf[BLOCK_4X4 as usize] = *aom_highbd_12_variance4x4;
            vf[BLOCK_4X8 as usize] = *aom_highbd_12_variance4x8;
            vf[BLOCK_8X4 as usize] = *aom_highbd_12_variance8x4;
            vf[BLOCK_8X8 as usize] = *aom_highbd_12_variance8x8;
            vf[BLOCK_8X16 as usize] = *aom_highbd_12_variance8x16;
            vf[BLOCK_16X8 as usize] = *aom_highbd_12_variance16x8;
            vf[BLOCK_16X16 as usize] = *aom_highbd_12_variance16x16;
            vf[BLOCK_16X32 as usize] = *aom_highbd_12_variance16x32;
            vf[BLOCK_32X16 as usize] = *aom_highbd_12_variance32x16;
            vf[BLOCK_32X32 as usize] = *aom_highbd_12_variance32x32;
            vf[BLOCK_32X64 as usize] = *aom_highbd_12_variance32x64;
            vf[BLOCK_64X32 as usize] = *aom_highbd_12_variance64x32;
            vf[BLOCK_64X64 as usize] = *aom_highbd_12_variance64x64;
            vf[BLOCK_64X128 as usize] = *aom_highbd_12_variance64x128;
            vf[BLOCK_128X64 as usize] = *aom_highbd_12_variance128x64;
            vf[BLOCK_128X128 as usize] = *aom_highbd_12_variance128x128;
            vf[BLOCK_4X16 as usize] = *aom_highbd_12_variance4x16;
            vf[BLOCK_16X4 as usize] = *aom_highbd_12_variance16x4;
            vf[BLOCK_8X32 as usize] = *aom_highbd_12_variance8x32;
            vf[BLOCK_32X8 as usize] = *aom_highbd_12_variance32x8;
            vf[BLOCK_16X64 as usize] = *aom_highbd_12_variance16x64;
            vf[BLOCK_64X16 as usize] = *aom_highbd_12_variance64x16;
        }
        _ => {}
    }
    vf
}

#[cfg(target_arch = "x86_64")]
fn load_highbd_vf_table(bit_depth: u32) -> [aom_variance_fn_t; 22] {
    let mut vf: [aom_variance_fn_t; 22] = [None; 22];
    match bit_depth {
        8 => {
            vf[BLOCK_4X4 as usize] = *aom_highbd_8_variance4x4;
            vf[BLOCK_4X8 as usize] = Some(aom_highbd_8_variance4x8_c);
            vf[BLOCK_8X4 as usize] = Some(aom_highbd_8_variance8x4_c);
            vf[BLOCK_8X8 as usize] = Some(aom_highbd_8_variance8x8_c);
            vf[BLOCK_8X16 as usize] = Some(aom_highbd_8_variance8x16_c);
            vf[BLOCK_16X8 as usize] = Some(aom_highbd_8_variance16x8_c);
            vf[BLOCK_16X16 as usize] = Some(aom_highbd_8_variance16x16_c);
            vf[BLOCK_16X32 as usize] = Some(aom_highbd_8_variance16x32_c);
            vf[BLOCK_32X16 as usize] = Some(aom_highbd_8_variance32x16_c);
            vf[BLOCK_32X32 as usize] = Some(aom_highbd_8_variance32x32_c);
            vf[BLOCK_32X64 as usize] = Some(aom_highbd_8_variance32x64_c);
            vf[BLOCK_64X32 as usize] = Some(aom_highbd_8_variance64x32_c);
            vf[BLOCK_64X64 as usize] = Some(aom_highbd_8_variance64x64_c);
            vf[BLOCK_64X128 as usize] = Some(aom_highbd_8_variance64x128_c);
            vf[BLOCK_128X64 as usize] = Some(aom_highbd_8_variance128x64_c);
            vf[BLOCK_128X128 as usize] = Some(aom_highbd_8_variance128x128_c);
            vf[BLOCK_4X16 as usize] = Some(aom_highbd_8_variance4x16_c);
            vf[BLOCK_16X4 as usize] = Some(aom_highbd_8_variance16x4_c);
            vf[BLOCK_8X32 as usize] = Some(aom_highbd_8_variance8x32_c);
            vf[BLOCK_32X8 as usize] = Some(aom_highbd_8_variance32x8_c);
            vf[BLOCK_16X64 as usize] = Some(aom_highbd_8_variance16x64_c);
            vf[BLOCK_64X16 as usize] = Some(aom_highbd_8_variance64x16_c);
        }
        10 => {
            vf[BLOCK_4X4 as usize] = *aom_highbd_10_variance4x4;
            vf[BLOCK_4X8 as usize] = Some(aom_highbd_10_variance4x8_c);
            vf[BLOCK_8X4 as usize] = Some(aom_highbd_10_variance8x4_c);
            vf[BLOCK_8X8 as usize] = *aom_highbd_10_variance8x8;
            vf[BLOCK_8X16 as usize] = *aom_highbd_10_variance8x16;
            vf[BLOCK_16X8 as usize] = *aom_highbd_10_variance16x8;
            vf[BLOCK_16X16 as usize] = *aom_highbd_10_variance16x16;
            vf[BLOCK_16X32 as usize] = *aom_highbd_10_variance16x32;
            vf[BLOCK_32X16 as usize] = *aom_highbd_10_variance32x16;
            vf[BLOCK_32X32 as usize] = *aom_highbd_10_variance32x32;
            vf[BLOCK_32X64 as usize] = *aom_highbd_10_variance32x64;
            vf[BLOCK_64X32 as usize] = *aom_highbd_10_variance64x32;
            vf[BLOCK_64X64 as usize] = *aom_highbd_10_variance64x64;
            vf[BLOCK_64X128 as usize] = *aom_highbd_10_variance64x128;
            vf[BLOCK_128X64 as usize] = *aom_highbd_10_variance128x64;
            vf[BLOCK_128X128 as usize] = *aom_highbd_10_variance128x128;
            vf[BLOCK_4X16 as usize] = Some(aom_highbd_10_variance4x16_c);
            vf[BLOCK_16X4 as usize] = Some(aom_highbd_10_variance16x4_c);
            vf[BLOCK_8X32 as usize] = *aom_highbd_10_variance8x32;
            vf[BLOCK_32X8 as usize] = *aom_highbd_10_variance32x8;
            vf[BLOCK_16X64 as usize] = *aom_highbd_10_variance16x64;
            vf[BLOCK_64X16 as usize] = *aom_highbd_10_variance64x16;
        }
        12 => {
            vf[BLOCK_4X4 as usize] = *aom_highbd_12_variance4x4;
            vf[BLOCK_4X8 as usize] = Some(aom_highbd_12_variance4x8_c);
            vf[BLOCK_8X4 as usize] = Some(aom_highbd_12_variance8x4_c);
            vf[BLOCK_8X8 as usize] = Some(aom_highbd_12_variance8x8_c);
            vf[BLOCK_8X16 as usize] = Some(aom_highbd_12_variance8x16_c);
            vf[BLOCK_16X8 as usize] = Some(aom_highbd_12_variance16x8_c);
            vf[BLOCK_16X16 as usize] = Some(aom_highbd_12_variance16x16_c);
            vf[BLOCK_16X32 as usize] = Some(aom_highbd_12_variance16x32_c);
            vf[BLOCK_32X16 as usize] = Some(aom_highbd_12_variance32x16_c);
            vf[BLOCK_32X32 as usize] = Some(aom_highbd_12_variance32x32_c);
            vf[BLOCK_32X64 as usize] = Some(aom_highbd_12_variance32x64_c);
            vf[BLOCK_64X32 as usize] = Some(aom_highbd_12_variance64x32_c);
            vf[BLOCK_64X64 as usize] = Some(aom_highbd_12_variance64x64_c);
            vf[BLOCK_64X128 as usize] = Some(aom_highbd_12_variance64x128_c);
            vf[BLOCK_128X64 as usize] = Some(aom_highbd_12_variance128x64_c);
            vf[BLOCK_128X128 as usize] = Some(aom_highbd_12_variance128x128_c);
            vf[BLOCK_4X16 as usize] = Some(aom_highbd_12_variance4x16_c);
            vf[BLOCK_16X4 as usize] = Some(aom_highbd_12_variance16x4_c);
            vf[BLOCK_8X32 as usize] = Some(aom_highbd_12_variance8x32_c);
            vf[BLOCK_32X8 as usize] = Some(aom_highbd_12_variance32x8_c);
            vf[BLOCK_16X64 as usize] = Some(aom_highbd_12_variance16x64_c);
            vf[BLOCK_64X16 as usize] = Some(aom_highbd_12_variance64x16_c);
        }
        _ => {}
    }
    vf
}

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use super::*;

    // ---- Predicates, stages, flags, and postproc decisions ----

    #[inline]
    pub(super) fn get_true_pyr_level(
        frame_level: i32,
        frame_order: i32,
        max_layer_depth: i32,
    ) -> i32 {
        if frame_order == 0 {
            return MIN_PYR_LEVEL;
        } else if frame_level == MAX_ARF_LAYERS {
            return max_layer_depth;
        } else if frame_level == MAX_ARF_LAYERS + 1 {
            return MIN_PYR_LEVEL;
        }
        frame_level.max(1)
    }

    #[inline]
    pub(super) fn is_lossless_requested(rc_cfg: &RateControlCfg) -> bool {
        rc_cfg.best_allowed_q == 0 && rc_cfg.worst_allowed_q == 0
    }

    #[inline]
    pub(super) fn frame_is_kf_gf_arf(is_intra_only: bool, update_type: FRAME_UPDATE_TYPE) -> bool {
        is_intra_only
            || update_type as i32 == ARF_UPDATE as i32
            || update_type as i32 == GF_UPDATE as i32
    }

    #[inline]
    pub(super) fn get_num_blocks(frame_length: i32, mb_length: i32) -> i32 {
        (frame_length + mb_length - 1) / mb_length
    }

    #[inline]
    pub(super) fn is_stat_generation_stage(
        pass: aom_enc_pass,
        compressor_stage: COMPRESSOR_STAGE,
        lap_enabled: i32,
    ) -> bool {
        c_assert!(
            !(compressor_stage as i32 == LAP_STAGE as i32)
                || pass as u32 == AOM_RC_ONE_PASS as i32 as u32 && lap_enabled != 0,
            c"IMPLIES(cpi->compressor_stage == LAP_STAGE, cpi->oxcf.pass == AOM_RC_ONE_PASS && cpi->ppi->lap_enabled)",
            c"upstream/aom/av1/encoder/encoder.h",
            4142,
            c"is_stat_generation_stage"
        );
        pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
            || compressor_stage as i32 == LAP_STAGE as i32
    }

    #[inline]
    pub(super) fn is_stat_consumption_stage_twopass(pass: aom_enc_pass) -> bool {
        pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32
    }

    #[inline]
    pub(super) fn is_stat_consumption_stage(
        pass: aom_enc_pass,
        compressor_stage: COMPRESSOR_STAGE,
        lap_enabled: i32,
        mode: MODE,
    ) -> bool {
        is_stat_consumption_stage_twopass(pass)
            || (pass as u32 == AOM_RC_ONE_PASS as i32 as u32
                && compressor_stage as i32 == ENCODE_STAGE as i32
                && lap_enabled != 0
                && mode as i32 != REALTIME as i32)
    }

    #[inline]
    pub(super) fn has_no_stats_stage(
        pass: aom_enc_pass,
        compressor_stage: COMPRESSOR_STAGE,
        lap_enabled: i32,
        mode: MODE,
    ) -> bool {
        c_assert!(
            lap_enabled != 0 || compressor_stage as i32 == ENCODE_STAGE as i32,
            c"IMPLIES(!cpi->ppi->lap_enabled, cpi->compressor_stage == ENCODE_STAGE)",
            c"upstream/aom/av1/encoder/encoder.h",
            4176,
            c"has_no_stats_stage"
        );
        pass as u32 == AOM_RC_ONE_PASS as i32 as u32
            && (lap_enabled == 0 || mode as i32 == REALTIME as i32)
    }

    #[inline]
    pub(super) fn is_one_pass_rt_params(
        no_stats_stage: bool,
        lag_in_frames: i32,
        mode: MODE,
        num_spatial_layers: i32,
    ) -> bool {
        no_stats_stage
            && lag_in_frames == 0
            && (mode as i32 == REALTIME as i32 || num_spatial_layers > 1)
    }

    #[inline]
    pub(super) fn use_rtc_reference_structure_one_layer(
        one_pass_rt: bool,
        num_spatial_layers: u32,
        num_temporal_layers: u32,
        set_ref_frame_config: i32,
    ) -> bool {
        one_pass_rt
            && num_spatial_layers == 1
            && num_temporal_layers == 1
            && set_ref_frame_config == 0
    }

    #[inline]
    pub(super) fn allow_postencode_drop_rtc(
        one_pass_rt: bool,
        rc_mode: aom_rc_mode,
        drop_frames_water_mark: i32,
        rtc_external_ratectrl: i32,
        is_intra_only: bool,
        spatial_layer_id: i32,
    ) -> bool {
        one_pass_rt
            && rc_mode as u32 == AOM_CBR as i32 as u32
            && drop_frames_water_mark > 0
            && rtc_external_ratectrl == 0
            && !is_intra_only
            && spatial_layer_id == 0
    }

    #[inline]
    pub(super) fn clamp_ref_frame(r: MV_REFERENCE_FRAME) -> MV_REFERENCE_FRAME {
        if r as i32 >= LAST_FRAME as i32 {
            r
        } else {
            1 as MV_REFERENCE_FRAME
        }
    }

    #[inline]
    pub(super) fn encode_show_existing_frame(
        show_existing_frame: i32,
        error_resilient_mode: bool,
        frame_type: FRAME_TYPE,
    ) -> bool {
        show_existing_frame != 0 && (!error_resilient_mode || frame_type as i32 == KEY_FRAME as i32)
    }

    #[inline]
    pub(super) fn is_psnr_calc_enabled(
        b_calculate_psnr: i32,
        is_stat_gen: bool,
        show_frame: i32,
        is_dropped_frame: bool,
    ) -> bool {
        b_calculate_psnr != 0 && !is_stat_gen && show_frame != 0 && !is_dropped_frame
    }

    #[inline]
    pub(super) fn is_frame_resize_pending(
        cur_width: i32,
        cur_height: i32,
        pending: &ResizePendingParams,
    ) -> bool {
        pending.width != 0
            && pending.height != 0
            && (cur_width != pending.width || cur_height != pending.height)
    }

    #[inline]
    pub(super) fn is_loopfilter_used(coded_lossless: bool, large_scale: u32) -> bool {
        !coded_lossless && large_scale == 0
    }

    #[inline]
    pub(super) fn is_cdef_used(enable_cdef: u8, coded_lossless: bool, large_scale: u32) -> bool {
        enable_cdef != 0 && !coded_lossless && large_scale == 0
    }

    #[inline]
    pub(super) fn is_restoration_used(
        enable_restoration: u8,
        all_lossless: bool,
        large_scale: u32,
    ) -> bool {
        enable_restoration != 0 && !all_lossless && large_scale == 0
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn derive_skip_apply_postproc_filters(
        non_reference_frame: i32,
        skip_postproc_filtering: bool,
        b_calculate_psnr: i32,
        mode: MODE,
        cdef_pick_method: CDEF_PICK_METHOD,
        use_loopfilter: bool,
        use_cdef: bool,
        use_superres: bool,
        use_restoration: bool,
    ) -> u32 {
        if non_reference_frame != 0 {
            return (SKIP_APPLY_LOOPFILTER as i32 | SKIP_APPLY_CDEF as i32) as u32;
        }
        if !skip_postproc_filtering || b_calculate_psnr != 0 {
            return 0;
        }
        c_assert!(
            mode as i32 == ALLINTRA as i32,
            c"cpi->oxcf.mode == ALLINTRA",
            c"upstream/aom/av1/encoder/encoder.h",
            4490,
            c"derive_skip_apply_postproc_filters"
        );
        if use_restoration {
            return SKIP_APPLY_RESTORATION as i32 as u32;
        }
        if use_superres {
            return SKIP_APPLY_SUPERRES as i32 as u32;
        }
        if use_cdef {
            return if cdef_pick_method as u32 == CDEF_PICK_FROM_Q as i32 as u32 && use_loopfilter {
                (SKIP_APPLY_LOOPFILTER as i32 | SKIP_APPLY_CDEF as i32) as u32
            } else {
                SKIP_APPLY_CDEF as i32 as u32
            };
        }
        if use_loopfilter {
            return SKIP_APPLY_LOOPFILTER as i32 as u32;
        }
        0
    }

    #[inline]
    pub(super) fn set_postproc_filter_default_params(
        lf: &mut loopfilter,
        cdef_info: &mut CdefInfo,
        rst_info: &mut [RestorationInfo; 3],
    ) {
        lf.filter_level[0] = 0;
        lf.filter_level[1] = 0;
        lf.backup_filter_level[0] = 0;
        lf.backup_filter_level[1] = 0;
        cdef_info.cdef_bits = 0;
        cdef_info.cdef_strengths[0] = 0;
        cdef_info.nb_cdef_strengths = 1;
        cdef_info.cdef_uv_strengths[0] = 0;
        rst_info[0].frame_restoration_type = RESTORE_NONE;
        rst_info[1].frame_restoration_type = RESTORE_NONE;
        rst_info[2].frame_restoration_type = RESTORE_NONE;
    }

    #[inline]
    pub(super) fn is_inter_tx_size_search_level_one(tx_sf: &TX_SPEED_FEATURES) -> bool {
        tx_sf.inter_tx_size_search_init_depth_rect >= 1
            && tx_sf.inter_tx_size_search_init_depth_sqr >= 1
    }

    #[inline]
    pub(super) fn get_lpf_opt_level(sf: &SPEED_FEATURES) -> i32 {
        if is_inter_tx_size_search_level_one(&sf.tx_sf) {
            if sf.lpf_sf.lpf_pick as i32 == LPF_PICK_FROM_Q as i32 {
                2
            } else {
                1
            }
        } else {
            0
        }
    }

    #[inline]
    pub(super) fn is_switchable_motion_mode_allowed(
        allow_warped_motion: bool,
        enable_obmc: bool,
    ) -> bool {
        allow_warped_motion || enable_obmc
    }

    #[inline]
    pub(super) fn reduce_num_ref_buffers(
        one_pass_rt: bool,
        rtc_ref_one_layer: bool,
        enable_order_hint: i32,
        rt_reduce_num_ref_buffers: i32,
    ) -> bool {
        one_pass_rt && rtc_ref_one_layer && enable_order_hint == 0 && rt_reduce_num_ref_buffers != 0
    }

    #[inline]
    pub(super) fn need_dv_costs(
        use_nonrd_pick_mode: i32,
        rt_use_intrabc: i32,
        allow_intrabc: bool,
        is_stat_gen: bool,
    ) -> bool {
        (use_nonrd_pick_mode == 0 || rt_use_intrabc != 0) && allow_intrabc && !is_stat_gen
    }

    #[inline]
    pub(super) fn pixels_to_mi(pixels: i32) -> i32 {
        (pixels + ((1 << 3) - 1) & !((1 << 3) - 1)) >> MI_SIZE_LOG2
    }

    #[inline]
    pub(super) fn resize_scaled(
        superres_upscaled_width: i32,
        superres_upscaled_height: i32,
        render_width: i32,
        render_height: i32,
    ) -> bool {
        superres_upscaled_width != render_width || superres_upscaled_height != render_height
    }

    #[inline]
    pub(super) fn use_hash_me(
        allow_screen_content_tools: bool,
        allow_intrabc: bool,
        is_intra_only: bool,
    ) -> bool {
        allow_screen_content_tools && allow_intrabc && is_intra_only
    }

    #[inline]
    pub(super) fn use_fullpel_cost_list(
        subpel_search_method: SUBPEL_SEARCH_METHOD,
        use_fullpel_costlist: i32,
    ) -> bool {
        subpel_search_method as i32 != SUBPEL_TREE as i32 && use_fullpel_costlist != 0
    }

    #[inline]
    pub(super) fn get_chessboard_index(frame_index: i32) -> i32 {
        frame_index & 0x1
    }

    #[inline]
    pub(super) fn get_mi_ext_idx(
        mi_row: i32,
        mi_col: i32,
        mi_alloc_bsize: BLOCK_SIZE,
        mbmi_ext_stride: i32,
    ) -> i32 {
        let mi_ext_size_1d = mi_size_wide[mi_alloc_bsize as usize] as i32;
        let mi_ext_row = mi_row / mi_ext_size_1d;
        let mi_ext_col = mi_col / mi_ext_size_1d;
        mi_ext_row * mbmi_ext_stride + mi_ext_col
    }

    #[inline]
    pub(super) fn is_altref_enabled(lag_in_frames: i32, enable_auto_arf: bool) -> bool {
        lag_in_frames >= ALT_MIN_LAG && enable_auto_arf
    }

    #[inline]
    pub(super) fn is_frame_tpl_eligible(update_type: FRAME_UPDATE_TYPE) -> bool {
        update_type as i32 == ARF_UPDATE as i32
            || update_type as i32 == GF_UPDATE as i32
            || update_type as i32 == KF_UPDATE as i32
    }

    #[inline]
    pub(super) fn is_frame_eligible_for_ref_pruning(
        update_type: FRAME_UPDATE_TYPE,
        selective_ref_frame: i32,
        prune_ref_frames: i32,
    ) -> bool {
        selective_ref_frame > 0 && prune_ref_frames > 0 && !is_frame_tpl_eligible(update_type)
    }

    #[inline]
    pub(super) fn is_one_pass_rt_lag_params(
        pass: aom_enc_pass,
        lag_in_frames: i32,
        mode: MODE,
    ) -> bool {
        pass as u32 == AOM_RC_ONE_PASS as i32 as u32
            && lag_in_frames > 0
            && mode as i32 == REALTIME as i32
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_pixels_to_frame_edge(
        bw: i32,
        bh: i32,
        mi_col: i32,
        mi_row: i32,
        mi_cols: i32,
        mi_rows: i32,
        frame_width: i32,
        frame_height: i32,
        do_border_pad: bool,
    ) -> (i32, i32) {
        let boundary_frame_width = if do_border_pad {
            frame_width
        } else {
            mi_cols << MI_SIZE_LOG2
        };
        let boundary_frame_height = if do_border_pad {
            frame_height
        } else {
            mi_rows << MI_SIZE_LOG2
        };
        let pix_to_bottom = boundary_frame_height - ((mi_row + bh) << MI_SIZE_LOG2);
        let pix_to_right = boundary_frame_width - ((mi_col + bw) << MI_SIZE_LOG2);
        (pix_to_bottom, pix_to_right)
    }

    #[inline]
    pub(super) fn ticks_to_timebase_units(timestamp_ratio: &aom_rational64_t, n: i64) -> i64 {
        let mut round = timestamp_ratio.num / 2;
        if round > 0 {
            round -= 1;
        }
        (n * timestamp_ratio.den as i64 + round) / timestamp_ratio.num
    }

    #[inline]
    pub(super) fn warped_motion_update_num_proj_ref(
        allow_warped_motion: bool,
        is_inter: bool,
        skip_mode: u8,
        motion_var_allowed: bool,
        has_second_ref: bool,
    ) -> bool {
        allow_warped_motion && is_inter && skip_mode == 0 && motion_var_allowed && !has_second_ref
    }

    // ---- Macroblockd / MI / buffer layout / prob / scaling helpers ----

    #[inline]
    pub(super) fn copy_macroblockd_plane_quant(
        plane_type: PLANE_TYPE,
        plane_idx: usize,
        seg_dequant: &mut [[i16; 2]; 8],
        seg_iqmatrix: &mut [[*mut qm_val_t; 19]; 8],
        quant_params: &CommonQuantParams,
    ) {
        let (src_dq, src_iq) = if plane_type as i32 == PLANE_TYPE_Y as i32 {
            (&quant_params.y_dequant_QTX, &quant_params.y_iqmatrix)
        } else if plane_idx == AOM_PLANE_U as usize {
            (&quant_params.u_dequant_QTX, &quant_params.u_iqmatrix)
        } else {
            (&quant_params.v_dequant_QTX, &quant_params.v_iqmatrix)
        };
        *seg_dequant = *src_dq;
        for s in 0..8 {
            for t in 0..19 {
                seg_iqmatrix[s][t] = src_iq[s][t].cast_mut();
            }
        }
    }

    #[inline]
    pub(super) fn set_mb_mi(mi_params: &mut CommonModeInfoParams, width: i32, height: i32) {
        mi_params.mi_cols = size_in_mi(width);
        mi_params.mi_rows = size_in_mi(height);
        mi_params.mi_stride = calc_mi_size(mi_params.mi_cols);
        mi_params.mb_cols = (mi_params.mi_cols + (1 << 2 >> 1)) >> 2;
        mi_params.mb_rows = (mi_params.mi_rows + (1 << 2 >> 1)) >> 2;
        mi_params.MBs = mi_params.mb_rows * mi_params.mb_cols;
        let mi_alloc_size_1d = mi_size_wide[mi_params.mi_alloc_bsize as usize] as i32;
        mi_params.mi_alloc_stride = (mi_params.mi_stride + mi_alloc_size_1d - 1) / mi_alloc_size_1d;
        c_assert!(
            mi_size_wide[mi_params.mi_alloc_bsize as usize] as i32
                == mi_size_high[mi_params.mi_alloc_bsize as usize] as i32,
            c"mi_size_wide[mi_params->mi_alloc_bsize] == mi_size_high[mi_params->mi_alloc_bsize]",
            c"upstream/aom/av1/encoder/encoder_utils.h",
            80,
            c"set_mb_mi"
        );
    }

    #[inline]
    pub(super) fn max_mi_dims(
        mi_cols: i32,
        mi_rows: i32,
        forced_max_frame_width: i32,
        forced_max_frame_height: i32,
    ) -> (i32, i32) {
        let max_mi_cols = if forced_max_frame_width != 0 {
            size_in_mi(forced_max_frame_width)
        } else {
            mi_cols
        };
        let max_mi_rows = if forced_max_frame_height != 0 {
            size_in_mi(forced_max_frame_height)
        } else {
            mi_rows
        };
        (max_mi_cols, max_mi_rows)
    }

    #[inline]
    pub(super) fn num_16x16_blocks(mi_cols: i32, mi_rows: i32) -> (i32, i32) {
        let w = mi_size_wide[BLOCK_16X16 as usize] as i32;
        let h = mi_size_high[BLOCK_16X16 as usize] as i32;
        ((mi_cols + w - 1) / w, (mi_rows + h - 1) / h)
    }

    #[inline]
    pub(super) fn init_buffer_indices(
        force_intpel_info: &mut ForceIntegerMVInfo,
        remapped_ref_idx: &mut [i32; 8],
    ) {
        for (fb_idx, slot) in remapped_ref_idx.iter_mut().enumerate() {
            *slot = fb_idx as i32;
        }
        force_intpel_info.rate_index = 0;
        force_intpel_info.rate_size = 0;
    }

    #[inline]
    pub(super) fn copy_frame_prob_info(sf: &SPEED_FEATURES, frame_probs: &mut FrameProbInfo) {
        if sf.tx_sf.tx_type_search.prune_tx_type_using_stats != 0 {
            frame_probs.tx_type_probs = default_tx_type_probs;
        }
        if sf.inter_sf.prune_obmc_prob_thresh > 0 && sf.inter_sf.prune_obmc_prob_thresh < i32::MAX {
            frame_probs.obmc_probs = default_obmc_probs;
        }
        if sf.inter_sf.prune_warped_prob_thresh > 0 {
            frame_probs.warped_probs = default_warped_probs;
        }
        if sf.interp_sf.adaptive_interp_filter_search == 2 {
            frame_probs.switchable_interp_probs = default_switchable_interp_probs;
        }
    }

    #[inline]
    pub(super) fn init_ref_map_pair(
        is_kf_update: bool,
        ref_entries: [Option<(usize, i32, u32, u32)>; 8],
        out: &mut [MaybeUninit<RefFrameMapPair>; 8],
    ) {
        if is_kf_update {
            for slot in out.iter_mut() {
                slot.write(RefFrameMapPair {
                    pyr_level: -1,
                    disp_order: -1,
                });
            }
            return;
        }
        let mut pairs = [RefFrameMapPair {
            pyr_level: 0,
            disp_order: 0,
        }; 8];
        for map_idx in 0..REF_FRAMES as usize {
            if pairs[map_idx].disp_order == -1 {
                continue;
            }
            match ref_entries[map_idx] {
                None => {
                    pairs[map_idx].disp_order = -1;
                    pairs[map_idx].pyr_level = -1;
                }
                Some((addr, ref_count, display_order_hint, pyramid_level)) => {
                    if ref_count > 1 {
                        for idx2 in (map_idx + 1)..REF_FRAMES as usize {
                            if let Some((addr2, _, _, _)) = ref_entries[idx2] {
                                if addr2 == addr {
                                    pairs[idx2].disp_order = -1;
                                    pairs[idx2].pyr_level = -1;
                                }
                            }
                        }
                    }
                    pairs[map_idx].disp_order = display_order_hint as i32;
                    pairs[map_idx].pyr_level = pyramid_level as i32;
                }
            }
        }
        for (dst, src) in out.iter_mut().zip(pairs.iter()) {
            dst.write(*src);
        }
    }

    // ---- Target level, rate-control recode, scaling, compression ratio ----

    #[inline]
    pub(super) fn apply_target_level_limits(
        rc_cfg: &mut RateControlCfg,
        tile_cfg: &mut TileConfig,
        level_bitrate_limit: f64,
        max_tiles: i32,
        max_tile_cols: i32,
        min_cr: f64,
        total_stats_duration: Option<f64>,
    ) -> Option<i64> {
        let max_bitrate = (level_bitrate_limit * 0.70_f64) as i64;
        if rc_cfg.target_bandwidth > max_bitrate {
            rc_cfg.target_bandwidth = max_bitrate;
        }
        let bits_left = total_stats_duration
            .map(|dur| (dur * rc_cfg.target_bandwidth as f64 / 10_000_000.0_f64) as i64);
        rc_cfg.over_shoot_pct = 0;
        rc_cfg.worst_allowed_q = 255;
        while tile_cfg.tile_columns > 0 && (1 << tile_cfg.tile_columns) > max_tile_cols {
            tile_cfg.tile_columns -= 1;
        }
        let tile_cols = 1 << tile_cfg.tile_columns;
        while tile_cfg.tile_rows > 0 && tile_cols * (1 << tile_cfg.tile_rows) > max_tiles {
            tile_cfg.tile_rows -= 1;
        }
        let level_min_cr_x100 = (min_cr * 100.0_f64) as u32;
        if rc_cfg.min_cr < level_min_cr_x100 {
            rc_cfg.min_cr = level_min_cr_x100;
        }
        bits_left
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn recode_loop_test(
        projected_frame_size: i32,
        max_frame_bandwidth: i32,
        this_frame_target: i32,
        rc_mode: aom_rc_mode,
        cq_level: i32,
        recode_loop_mode: RECODE_LOOP_TYPE,
        frame_is_kfgfarf: bool,
        high_limit: i32,
        low_limit: i32,
        q: i32,
        maxq: i32,
        minq: i32,
    ) -> bool {
        if projected_frame_size >= max_frame_bandwidth
            || recode_loop_mode as i32 == ALLOW_RECODE as i32
            || (frame_is_kfgfarf && recode_loop_mode as i32 == ALLOW_RECODE_KFARFGF as i32)
        {
            if (projected_frame_size > high_limit && q < maxq)
                || (projected_frame_size < low_limit && q > minq)
            {
                return true;
            } else if rc_mode as u32 == AOM_CQ as i32 as u32
                && q > cq_level
                && (projected_frame_size as i64) < ((this_frame_target as i64 * 7) >> 3)
            {
                return true;
            }
        }
        false
    }

    #[inline]
    pub(super) fn recode_update_q_for_min_cr(
        compression_ratio: f64,
        min_cr: i32,
        worst_quality: i32,
        q: &mut i32,
        q_low: &mut i32,
        q_high: &mut i32,
    ) -> (bool, bool) {
        let target_cr = min_cr as f64 / 100.0_f64;
        if compression_ratio < target_cr {
            let mut should_loop = false;
            if *q < worst_quality {
                let cr_ratio = target_cr / compression_ratio;
                let projected_q = (*q + 1).max((*q as f64 * cr_ratio * cr_ratio) as i32);
                *q = projected_q.min(*q + 32).min(worst_quality);
                *q_low = (*q).max(*q_low);
                *q_high = (*q).max(*q_high);
                should_loop = true;
            }
            (true, should_loop)
        } else {
            (false, false)
        }
    }

    #[inline]
    pub(super) fn recode_update_q_for_smooth_buf(
        worst_quality: i32,
        q: &mut i32,
        q_low: &mut i32,
        q_high: &mut i32,
    ) -> bool {
        if *q < worst_quality {
            *q = (*q + 10).min(worst_quality);
            *q_low = (*q).max(*q_low);
            *q_high = (*q).max(*q_high);
            true
        } else {
            false
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn recode_update_q_for_forced_kf(
        kf_err_raw: i64,
        ambient_err: i64,
        projected_frame_size: i32,
        frame_over_shoot_limit: i32,
        frame_under_shoot_limit: i32,
        q: &mut i32,
        q_low: &mut i32,
        q_high: &mut i32,
    ) -> bool {
        let last_q = *q;
        let high_err_target = ambient_err;
        let low_err_target = ambient_err >> 1;
        let kf_err = kf_err_raw + i64::from(kf_err_raw == 0);
        if (kf_err > high_err_target && projected_frame_size <= frame_over_shoot_limit)
            || (kf_err > low_err_target && projected_frame_size <= frame_under_shoot_limit)
        {
            *q_high = (*q - 1).max(*q_low);
            *q = (*q as i64 * high_err_target / kf_err) as i32;
            *q = (*q).min((*q_high + *q_low) >> 1);
        } else if kf_err < low_err_target && projected_frame_size >= frame_under_shoot_limit {
            *q_low = (*q + 1).min(*q_high);
            *q = (*q as i64 * low_err_target / kf_err) as i32;
            *q = (*q).min((*q_high + *q_low + 1) >> 1);
        }
        *q = clamp(*q, *q_low, *q_high);
        *q != last_q
    }

    #[inline]
    pub(super) fn scale_to_ratio(mode: AOM_SCALING_MODE) -> (i32, i32) {
        match mode as u32 {
            0 => (1, 1),
            1 => (4, 5),
            2 => (3, 5),
            3 => (3, 4),
            4 => (1, 4),
            5 => (1, 8),
            6 => (1, 2),
            7 => (2, 3),
            8 => (1, 3),
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/encoder.c",
                    153,
                    c"Scale2Ratio"
                );
                (1, 1)
            }
        }
    }

    #[inline]
    pub(super) fn compute_internal_size(
        width: i32,
        height: i32,
        horiz_mode: AOM_SCALING_MODE,
        vert_mode: AOM_SCALING_MODE,
    ) -> Option<(i32, i32, bool)> {
        if horiz_mode as u32 > AOME_ONETHREE as i32 as u32
            || vert_mode as u32 > AOME_ONETHREE as i32 as u32
        {
            return None;
        }
        let (hr, hs) = scale_to_ratio(horiz_mode);
        let (vr, vs) = scale_to_ratio(vert_mode);
        let new_w = (hs - 1 + width * hr) / hs;
        let new_h = (vs - 1 + height * vr) / vs;
        let is_scaled = horiz_mode as u32 != AOME_NORMAL as i32 as u32
            || vert_mode as u32 != AOME_NORMAL as i32 as u32;
        Some((new_w, new_h, is_scaled))
    }

    #[inline]
    pub(super) fn normalize_framerate(framerate: f64) -> f64 {
        if framerate < 0.1_f64 {
            30.0_f64
        } else {
            framerate
        }
    }

    #[inline]
    pub(super) fn get_compression_ratio(
        upscaled_width: i32,
        height: i32,
        profile: BITSTREAM_PROFILE,
        encoded_frame_size: usize,
    ) -> f64 {
        let luma_pic_size = upscaled_width as i64 * height as i64;
        let pic_size_profile_factor: i32 = if profile as i32 == PROFILE_0 as i32 {
            15
        } else if profile as i32 == PROFILE_1 as i32 {
            30
        } else {
            36
        };
        let adjusted_size = if encoded_frame_size > 129 {
            encoded_frame_size - 128
        } else {
            1
        };
        let uncompressed_frame_size = (luma_pic_size * pic_size_profile_factor as i64) >> 3;
        uncompressed_frame_size as f64 / adjusted_size as f64
    }

    // ---- ROI map & active map ----

    #[inline]
    pub(super) fn check_seg_range(seg_data: &[i32; 8], range: i32) -> bool {
        seg_data.iter().all(|&v| v <= range && v >= -range)
    }

    #[inline]
    pub(super) fn is_roi_map_empty(
        delta_q: &[i32; 8],
        delta_lf: &[i32; 8],
        skip: &[i32; 8],
        ref_frame: &[i32; 8],
    ) -> bool {
        let mut combined = 0_i32;
        for i in 0..8 {
            combined |= delta_q[i] | delta_lf[i] | skip[i];
        }
        combined == 0 && ref_frame.iter().all(|&r| r == -1)
    }

    #[inline]
    pub(super) fn fill_active_map_4x4(
        new_map_16x16: &[u8],
        cols: usize,
        mi_rows: usize,
        mi_cols: usize,
        active_map_4x4: &mut [u8],
    ) -> i32 {
        let mut num_samples: i32 = 0;
        let mut num_blocks_inactive: i32 = 0;
        let mut r = 0;
        while r < mi_rows {
            let mut c = 0;
            while c < mi_cols {
                let val = if new_map_16x16[(r >> 2) * cols + (c >> 2)] != 0 {
                    AM_SEGMENT_ID_ACTIVE as u8
                } else {
                    AM_SEGMENT_ID_INACTIVE as u8
                };
                num_samples += 1;
                if val as i32 == AM_SEGMENT_ID_INACTIVE {
                    num_blocks_inactive += 1;
                }
                let row_max = 4.min(mi_rows - r);
                let col_max = 4.min(mi_cols - c);
                for x in 0..row_max {
                    let row_base = (r + x) * mi_cols + c;
                    for y in 0..col_max {
                        active_map_4x4[row_base + y] = val;
                    }
                }
                c += 4;
            }
            r += 4;
        }
        c_assert!(
            num_samples != 0,
            c"num_samples",
            c"upstream/aom/av1/encoder/encoder.c",
            257,
            c"av1_set_active_map"
        );
        num_blocks_inactive * 100 / num_samples
    }

    #[inline]
    pub(super) fn extract_active_map_16x16(
        seg_map_8x8: Option<&[u8]>,
        rows: usize,
        cols: usize,
        mi_rows: usize,
        mi_cols: usize,
        new_map_16x16: &mut [MaybeUninit<u8>],
    ) {
        let fill_val = u8::from(seg_map_8x8.is_none());
        for slot in new_map_16x16[..rows * cols].iter_mut() {
            slot.write(fill_val);
        }
        if let Some(seg) = seg_map_8x8 {
            let row_scale = mi_size_high_log2[BLOCK_16X16 as usize] as usize;
            let col_scale = mi_size_wide_log2[BLOCK_16X16 as usize] as usize;
            for r in 0..(mi_rows >> row_scale) {
                for c in 0..(mi_cols >> col_scale) {
                    let mut temp: u8 = 0;
                    temp |=
                        u8::from(seg[(2 * r) * mi_cols + (2 * c)] as i32 != AM_SEGMENT_ID_INACTIVE);
                    temp |= u8::from(
                        seg[(2 * r) * mi_cols + (2 * c + 1)] as i32 != AM_SEGMENT_ID_INACTIVE,
                    );
                    temp |= u8::from(
                        seg[(2 * r + 1) * mi_cols + (2 * c)] as i32 != AM_SEGMENT_ID_INACTIVE,
                    );
                    temp |= u8::from(
                        seg[(2 * r + 1) * mi_cols + (2 * c + 1)] as i32 != AM_SEGMENT_ID_INACTIVE,
                    );
                    new_map_16x16[r * cols + c].write(temp);
                }
            }
        }
    }

    // ---- Tile configuration ----

    #[inline]
    pub(super) fn auto_tile_size_balancing(
        tiles: &mut CommonTileParams,
        num_sbs: i32,
        num_tiles_lg: i32,
        is_col: bool,
    ) {
        let mut size_sb = num_sbs >> num_tiles_lg;
        let res_sbs = num_sbs - (size_sb << num_tiles_lg);
        let num_tiles = 1 << num_tiles_lg;
        let inc_index = num_tiles - res_sbs;
        tiles.uniform_spacing = 0;
        let max_size_sb = if is_col {
            tiles.max_width_sb
        } else {
            tiles.max_height_sb
        };
        let mut i = 0;
        let mut start_sb = 0;
        while start_sb < num_sbs && i < MAX_TILE_COLS {
            if i == inc_index {
                size_sb += 1;
            }
            if is_col {
                tiles.col_start_sb[i as usize] = start_sb;
            } else {
                tiles.row_start_sb[i as usize] = start_sb;
            }
            start_sb += size_sb.min(max_size_sb);
            i += 1;
        }
        if is_col {
            tiles.cols = i;
            tiles.col_start_sb[i as usize] = num_sbs;
        } else {
            tiles.rows = i;
            tiles.row_start_sb[i as usize] = num_sbs;
        }
    }

    #[inline]
    pub(super) fn configure_tile_cols(
        tiles: &mut CommonTileParams,
        tile_cfg: &TileConfig,
        mut sb_cols: i32,
        superres_scale_denominator: u8,
    ) {
        if tile_cfg.tile_width_count == 0 || tile_cfg.tile_height_count == 0 {
            tiles.uniform_spacing = 1;
            tiles.log2_cols = tile_cfg.tile_columns.max(tiles.min_log2_cols);
            sb_cols = coded_to_superres_mi(sb_cols, superres_scale_denominator as i32);
            let mut min_log2_cols = 0;
            while (tiles.max_width_sb << min_log2_cols) <= sb_cols {
                min_log2_cols += 1;
            }
            tiles.log2_cols = tiles.log2_cols.max(min_log2_cols).min(tiles.max_log2_cols);
        } else if tile_cfg.tile_widths[0] < 0 {
            auto_tile_size_balancing(tiles, sb_cols, tile_cfg.tile_columns, true);
        } else {
            tiles.uniform_spacing = 0;
            let mut i = 0;
            let mut j = 0;
            let mut start_sb = 0;
            while start_sb < sb_cols && i < MAX_TILE_COLS {
                tiles.col_start_sb[i as usize] = start_sb;
                let size_sb = tile_cfg.tile_widths[j as usize];
                j += 1;
                if j >= tile_cfg.tile_width_count {
                    j = 0;
                }
                start_sb += size_sb.min(tiles.max_width_sb);
                i += 1;
            }
            tiles.cols = i;
            tiles.col_start_sb[i as usize] = sb_cols;
        }
    }

    #[inline]
    pub(super) fn configure_tile_rows(
        tiles: &mut CommonTileParams,
        tile_cfg: &TileConfig,
        sb_rows: i32,
    ) {
        if tiles.uniform_spacing != 0 {
            tiles.log2_rows = tile_cfg
                .tile_rows
                .max(tiles.min_log2_rows)
                .min(tiles.max_log2_rows);
        } else if tile_cfg.tile_heights[0] < 0 {
            auto_tile_size_balancing(tiles, sb_rows, tile_cfg.tile_rows, false);
        } else {
            let mut i = 0;
            let mut j = 0;
            let mut start_sb = 0;
            while start_sb < sb_rows && i < MAX_TILE_ROWS {
                tiles.row_start_sb[i as usize] = start_sb;
                let size_sb = tile_cfg.tile_heights[j as usize];
                j += 1;
                if j >= tile_cfg.tile_height_count {
                    j = 0;
                }
                start_sb += size_sb.min(tiles.max_height_sb);
                i += 1;
            }
            tiles.rows = i;
            tiles.row_start_sb[i as usize] = sb_rows;
        }
    }

    // ---- Bitstream level, tier, and sequence configuration ----

    #[inline]
    pub(super) fn does_level_match(
        width: i32,
        height: i32,
        fps: f64,
        lvl_width: i32,
        lvl_height: i32,
        lvl_fps: f64,
        lvl_dim_mult: i32,
    ) -> bool {
        let lvl_luma_pels = lvl_width as i64 * lvl_height as i64;
        let lvl_display_sample_rate = lvl_luma_pels as f64 * lvl_fps;
        let luma_pels = width as i64 * height as i64;
        let display_sample_rate = luma_pels as f64 * fps;
        luma_pels <= lvl_luma_pels
            && display_sample_rate <= lvl_display_sample_rate
            && width <= lvl_width * lvl_dim_mult
            && height <= lvl_height * lvl_dim_mult
    }

    #[inline]
    pub(super) fn select_base_level(width: i32, height: i32, init_framerate: f64) -> AV1_LEVEL {
        const TABLE: [(i32, i32, f64, i32, AV1_LEVEL); 12] = [
            (512, 288, 30.0, 4, SEQ_LEVEL_2_0 as i32 as AV1_LEVEL),
            (704, 396, 30.0, 4, SEQ_LEVEL_2_1 as i32 as AV1_LEVEL),
            (1088, 612, 30.0, 4, SEQ_LEVEL_3_0 as i32 as AV1_LEVEL),
            (1376, 774, 30.0, 4, SEQ_LEVEL_3_1 as i32 as AV1_LEVEL),
            (2048, 1152, 30.0, 3, SEQ_LEVEL_4_0 as i32 as AV1_LEVEL),
            (2048, 1152, 60.0, 3, SEQ_LEVEL_4_1 as i32 as AV1_LEVEL),
            (4096, 2176, 30.0, 2, SEQ_LEVEL_5_0 as i32 as AV1_LEVEL),
            (4096, 2176, 60.0, 2, SEQ_LEVEL_5_1 as i32 as AV1_LEVEL),
            (4096, 2176, 120.0, 2, SEQ_LEVEL_5_2 as i32 as AV1_LEVEL),
            (8192, 4352, 30.0, 2, SEQ_LEVEL_6_0 as i32 as AV1_LEVEL),
            (8192, 4352, 60.0, 2, SEQ_LEVEL_6_1 as i32 as AV1_LEVEL),
            (8192, 4352, 120.0, 2, SEQ_LEVEL_6_2 as i32 as AV1_LEVEL),
        ];
        for &(lw, lh, lfps, lmult, lvl) in &TABLE {
            if does_level_match(width, height, init_framerate, lw, lh, lfps, lmult) {
                return lvl;
            }
        }
        SEQ_LEVEL_MAX as i32 as AV1_LEVEL
    }

    /// Assigns level/bitrate for each operating point; returns `Err(())` if any
    /// profile/level/tier combination is unsupported (`bitrate == 0`).
    #[inline]
    pub(super) fn assign_bitstream_level_tier(
        seq_params: &mut SequenceHeader,
        target_seq_level_idx: &[AV1_LEVEL; 32],
        width: i32,
        height: i32,
        init_framerate: f64,
    ) -> Result<(), ()> {
        let level = select_base_level(width, height, init_framerate);
        for i in 0..MAX_NUM_OPERATING_POINTS as usize {
            let target = target_seq_level_idx[i];
            c_assert!(
                is_valid_seq_level_idx(target) != 0
                    || target as i32 == SEQ_LEVEL_KEEP_STATS as i32,
                c"is_valid_seq_level_idx(level_params->target_seq_level_idx[i]) || level_params->target_seq_level_idx[i] == SEQ_LEVEL_KEEP_STATS",
                c"upstream/aom/av1/encoder/encoder.c",
                538,
                c"set_bitstream_level_tier"
            );
            seq_params.seq_level_idx[i] =
                if (target as i32) < SEQ_LEVELS as i32 && (target as i32) > level as i32 {
                    target
                } else {
                    level
                };
            let bitrate = av1_max_level_bitrate(
                seq_params.profile,
                seq_params.seq_level_idx[i] as i32,
                seq_params.tier[i] as i32,
            );
            seq_params.op_params[i].bitrate = bitrate;
            if bitrate == 0 {
                return Err(());
            }
            seq_params.op_params[i].buffer_size = bitrate;
        }
        Ok(())
    }

    #[inline]
    pub(super) fn set_svc_seq_params(
        seq: &mut SequenceHeader,
        number_spatial_layers: u32,
        number_temporal_layers: u32,
    ) {
        if seq.operating_points_cnt_minus_1 == 0 {
            seq.operating_point_idc[0] = 0;
            seq.has_nonzero_operating_point_idc = false;
        } else {
            c_assert!(
                seq.operating_points_cnt_minus_1
                    == number_spatial_layers
                        .wrapping_mul(number_temporal_layers)
                        .wrapping_sub(1) as i32,
                c"seq->operating_points_cnt_minus_1 == (int)(ppi->number_spatial_layers * ppi->number_temporal_layers - 1)",
                c"upstream/aom/av1/encoder/encoder.c",
                573,
                c"av1_set_svc_seq_params"
            );
            let mut i = 0_usize;
            for sl in 0..number_spatial_layers {
                for tl in 0..number_temporal_layers {
                    let idc = (!(!0_u32 << (number_spatial_layers - sl)) << 8
                        | !(!0_u32 << (number_temporal_layers - tl)))
                        as i32;
                    seq.operating_point_idc[i] = idc;
                    c_assert!(
                        idc != 0,
                        c"seq->operating_point_idc[i] != 0",
                        c"upstream/aom/av1/encoder/encoder.c",
                        579,
                        c"av1_set_svc_seq_params"
                    );
                    i += 1;
                }
            }
            seq.has_nonzero_operating_point_idc = true;
        }
    }

    #[inline]
    pub(super) fn configure_seq_coding_tools(
        seq: &mut SequenceHeader,
        oxcf: &AV1EncoderConfig,
        disable_frame_id_numbers: bool,
    ) {
        let frm_dim_cfg = &oxcf.frm_dim_cfg;
        let tool_cfg = &oxcf.tool_cfg;
        seq.still_picture = u8::from(!tool_cfg.force_video_mode && oxcf.input_cfg.limit == 1);
        seq.reduced_still_picture_hdr =
            u8::from(seq.still_picture != 0 && !tool_cfg.full_still_picture_hdr);
        seq.force_screen_content_tools = 2;
        seq.force_integer_mv = 2;
        seq.order_hint_info.enable_order_hint = i32::from(tool_cfg.enable_order_hint);
        seq.frame_id_numbers_present_flag = u8::from(
            seq.reduced_still_picture_hdr == 0
                && !oxcf.tile_cfg.enable_large_scale_tile
                && tool_cfg.error_resilient_mode
                && !disable_frame_id_numbers,
        );
        if seq.reduced_still_picture_hdr != 0 {
            seq.order_hint_info.enable_order_hint = 0;
            seq.force_screen_content_tools = 2;
            seq.force_integer_mv = 2;
        }
        seq.order_hint_info.order_hint_bits_minus_1 = if seq.order_hint_info.enable_order_hint != 0
        {
            DEFAULT_EXPLICIT_ORDER_HINT_BITS - 1
        } else {
            -1
        };
        seq.max_frame_width = if frm_dim_cfg.forced_max_frame_width != 0 {
            frm_dim_cfg.forced_max_frame_width
        } else {
            seq.max_frame_width.max(frm_dim_cfg.width)
        };
        seq.max_frame_height = if frm_dim_cfg.forced_max_frame_height != 0 {
            frm_dim_cfg.forced_max_frame_height
        } else {
            seq.max_frame_height.max(frm_dim_cfg.height)
        };
        seq.num_bits_width = if seq.max_frame_width > 1 {
            get_msb((seq.max_frame_width - 1) as u32) + 1
        } else {
            1
        };
        seq.num_bits_height = if seq.max_frame_height > 1 {
            get_msb((seq.max_frame_height - 1) as u32) + 1
        } else {
            1
        };
        c_assert!(
            seq.num_bits_width <= 16,
            c"seq->num_bits_width <= 16",
            c"upstream/aom/av1/encoder/encoder.c",
            626,
            c"init_seq_coding_tools"
        );
        c_assert!(
            seq.num_bits_height <= 16,
            c"seq->num_bits_height <= 16",
            c"upstream/aom/av1/encoder/encoder.c",
            627,
            c"init_seq_coding_tools"
        );
        seq.frame_id_length = FRAME_ID_LENGTH;
        seq.delta_frame_id_length = DELTA_FRAME_ID_LENGTH;
        seq.enable_dual_filter = u8::from(tool_cfg.enable_dual_filter);
        seq.order_hint_info.enable_dist_wtd_comp =
            i32::from(oxcf.comp_type_cfg.enable_dist_wtd_comp)
                & seq.order_hint_info.enable_order_hint;
        seq.order_hint_info.enable_ref_frame_mvs =
            i32::from(tool_cfg.ref_frame_mvs_present) & seq.order_hint_info.enable_order_hint;
        seq.enable_superres = u8::from(oxcf.superres_cfg.enable_superres);
        seq.enable_cdef = u8::from(tool_cfg.cdef_control as u32 != CDEF_NONE as i32 as u32);
        seq.enable_restoration = u8::from(tool_cfg.enable_restoration);
        seq.enable_warped_motion = u8::from(oxcf.motion_mode_cfg.enable_warped_motion);
        seq.enable_interintra_compound = u8::from(tool_cfg.enable_interintra_comp);
        seq.enable_masked_compound = u8::from(oxcf.comp_type_cfg.enable_masked_comp);
        seq.enable_intra_edge_filter = u8::from(oxcf.intra_mode_cfg.enable_intra_edge_filter);
        seq.enable_filter_intra = u8::from(oxcf.intra_mode_cfg.enable_filter_intra);
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) enum SeqTimingInitMode {
        DecoderModel,
        ResourceAvailability,
        DefaultDisplayDelay,
    }

    #[inline]
    pub(super) fn configure_seq_color_and_timing(
        seq_params: &mut SequenceHeader,
        oxcf: &AV1EncoderConfig,
        set_use_highbitdepth: bool,
    ) -> SeqTimingInitMode {
        let dec_model_cfg = &oxcf.dec_model_cfg;
        let color_cfg = &oxcf.color_cfg;
        seq_params.profile = oxcf.profile;
        seq_params.bit_depth = oxcf.tool_cfg.bit_depth;
        if set_use_highbitdepth {
            seq_params.use_highbitdepth = oxcf.use_highbitdepth as u8;
        }
        seq_params.color_primaries = color_cfg.color_primaries;
        seq_params.transfer_characteristics = color_cfg.transfer_characteristics;
        seq_params.matrix_coefficients = color_cfg.matrix_coefficients;
        seq_params.monochrome = u8::from(oxcf.tool_cfg.enable_monochrome);
        seq_params.chroma_sample_position = color_cfg.chroma_sample_position;
        seq_params.color_range = color_cfg.color_range as i32;
        if !set_use_highbitdepth {
            c_assert!(
                !(seq_params.profile as i32 <= PROFILE_1 as i32)
                    || seq_params.bit_depth as u32 <= AOM_BITS_10 as i32 as u32,
                c"IMPLIES(seq_params->profile <= PROFILE_1, seq_params->bit_depth <= AOM_BITS_10)",
                c"upstream/aom/av1/encoder/encoder.c",
                803,
                c"av1_change_config_seq"
            );
        }
        seq_params.timing_info_present = i32::from(dec_model_cfg.timing_info_present);
        seq_params.timing_info.num_units_in_display_tick =
            dec_model_cfg.timing_info.num_units_in_display_tick;
        seq_params.timing_info.time_scale = dec_model_cfg.timing_info.time_scale;
        seq_params.timing_info.equal_picture_interval =
            dec_model_cfg.timing_info.equal_picture_interval;
        seq_params.timing_info.num_ticks_per_picture =
            dec_model_cfg.timing_info.num_ticks_per_picture;
        seq_params.display_model_info_present_flag =
            u8::from(dec_model_cfg.display_model_info_present_flag);
        seq_params.decoder_model_info_present_flag =
            u8::from(dec_model_cfg.decoder_model_info_present_flag);
        if dec_model_cfg.decoder_model_info_present_flag {
            seq_params.decoder_model_info.num_units_in_decoding_tick =
                dec_model_cfg.num_units_in_decoding_tick;
            SeqTimingInitMode::DecoderModel
        } else if seq_params.timing_info_present != 0
            && seq_params.timing_info.equal_picture_interval != 0
            && seq_params.decoder_model_info_present_flag == 0
        {
            SeqTimingInitMode::ResourceAvailability
        } else {
            seq_params.op_params[0].initial_display_delay = 10;
            SeqTimingInitMode::DefaultDisplayDelay
        }
    }

    #[inline]
    pub(super) fn derive_seq_subsampling(
        seq_params: &SequenceHeader,
        oxcf: &AV1EncoderConfig,
    ) -> (i32, i32) {
        if seq_params.monochrome != 0 {
            (1, 1)
        } else if seq_params.color_primaries as u32 == AOM_CICP_CP_BT_709 as i32 as u32
            && seq_params.transfer_characteristics as u32 == AOM_CICP_TC_SRGB as i32 as u32
            && seq_params.matrix_coefficients as u32 == AOM_CICP_MC_IDENTITY as i32 as u32
        {
            (0, 0)
        } else if seq_params.profile as i32 == 0 {
            (1, 1)
        } else if seq_params.profile as i32 == 1 {
            (0, 0)
        } else if seq_params.bit_depth as u32 == AOM_BITS_12 as i32 as u32 {
            (
                oxcf.input_cfg.chroma_subsampling_x as i32,
                oxcf.input_cfg.chroma_subsampling_y as i32,
            )
        } else {
            (1, 0)
        }
    }

    #[inline]
    pub(super) fn configure_seq_tiers(seq_params: &mut SequenceHeader, tier_mask: u32) {
        for i in 0..MAX_NUM_OPERATING_POINTS as usize {
            seq_params.tier[i] = ((tier_mask >> i) & 1) as u8;
        }
    }

    #[inline]
    pub(super) fn operating_points_cnt_minus_1(num_sl: u32, num_tl: u32) -> i32 {
        if num_sl > 1 || num_tl > 1 {
            num_sl.wrapping_mul(num_tl).wrapping_sub(1) as i32
        } else {
            0
        }
    }

    #[inline]
    pub(super) fn derive_refresh_frame_context(
        frame_parallel_decoding_mode: bool,
        enable_large_scale_tile: bool,
    ) -> REFRESH_FRAME_CONTEXT_MODE {
        if enable_large_scale_tile || frame_parallel_decoding_mode {
            REFRESH_FRAME_CONTEXT_DISABLED as i32 as REFRESH_FRAME_CONTEXT_MODE
        } else {
            REFRESH_FRAME_CONTEXT_BACKWARD as i32 as REFRESH_FRAME_CONTEXT_MODE
        }
    }

    #[inline]
    pub(super) fn compute_render_dims(frm_dim_cfg: &FrameDimensionCfg) -> (i32, i32) {
        if frm_dim_cfg.render_width > 0 && frm_dim_cfg.render_height > 0 {
            (frm_dim_cfg.render_width, frm_dim_cfg.render_height)
        } else {
            (frm_dim_cfg.width, frm_dim_cfg.height)
        }
    }

    #[inline]
    pub(super) fn derive_scenecut_mode(lap_enabled: bool, num_lap_buffers: i32) -> i32 {
        if lap_enabled {
            if num_lap_buffers < MAX_GF_LENGTH_LAP + SCENE_CUT_KEY_TEST_INTERVAL + 1
                && num_lap_buffers >= MAX_GF_LENGTH_LAP + 3
            {
                ENABLE_SCENECUT_MODE_1 as i32
            } else if num_lap_buffers < MAX_GF_LENGTH_LAP + 3 {
                DISABLE_SCENECUT as i32
            } else {
                ENABLE_SCENECUT_MODE_2 as i32
            }
        } else {
            ENABLE_SCENECUT_MODE_2 as i32
        }
    }

    #[inline]
    pub(super) fn init_frame_info(
        frame_info: &mut FRAME_INFO,
        width: i32,
        height: i32,
        mi_params: &CommonModeInfoParams,
        seq_params: &SequenceHeader,
    ) {
        frame_info.frame_width = width;
        frame_info.frame_height = height;
        frame_info.mi_cols = mi_params.mi_cols;
        frame_info.mi_rows = mi_params.mi_rows;
        frame_info.mb_cols = mi_params.mb_cols;
        frame_info.mb_rows = mi_params.mb_rows;
        frame_info.num_mbs = mi_params.MBs;
        frame_info.bit_depth = seq_params.bit_depth;
        frame_info.subsampling_x = seq_params.subsampling_x;
        frame_info.subsampling_y = seq_params.subsampling_y;
    }

    // ---- PSNR, MV search, screen content, dilation ----

    #[inline]
    pub(super) fn build_psnr_pkt(psnr: &PSNR_STATS, copy_hbd: bool) -> aom_psnr_pkt {
        let mut pkt = aom_psnr_pkt {
            samples: [0; 4],
            sse: [0; 4],
            psnr: [0.0; 4],
            samples_hbd: [0; 4],
            sse_hbd: [0; 4],
            psnr_hbd: [0.0; 4],
        };
        for i in 0..4 {
            pkt.samples[i] = psnr.samples[i] as u32;
            pkt.sse[i] = psnr.sse[i];
            pkt.psnr[i] = psnr.psnr[i];
        }
        if copy_hbd {
            for i in 0..4 {
                pkt.samples_hbd[i] = psnr.samples_hbd[i] as u32;
                pkt.sse_hbd[i] = psnr.sse_hbd[i];
                pkt.psnr_hbd[i] = psnr.psnr_hbd[i];
            }
        }
        pkt
    }

    #[inline]
    pub(super) fn validate_use_as_reference(ref_frame_flags: i32) -> Option<i32> {
        if ref_frame_flags > (1 << INTER_REFS_PER_FRAME as i32) - 1 {
            None
        } else {
            Some(ref_frame_flags)
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_mv_search_params(
        mv_search_params: &mut MotionVectorSearchParams,
        width: i32,
        height: i32,
        auto_mv_step_size: i32,
        is_intra_only: bool,
        show_frame: i32,
        cur_update_type: FRAME_UPDATE_TYPE,
        do_frame_data_update: bool,
    ) {
        let max_mv_def = width.max(height);
        mv_search_params.mv_step_param = av1_init_search_range(max_mv_def);
        if auto_mv_step_size != 0 {
            if is_intra_only {
                mv_search_params.max_mv_magnitude = max_mv_def;
            } else {
                let use_auto_mv_step = (show_frame != 0
                    || cur_update_type as i32 == INTNL_ARF_UPDATE as i32)
                    && mv_search_params.max_mv_magnitude != -1
                    && auto_mv_step_size >= 2;
                if use_auto_mv_step {
                    mv_search_params.mv_step_param = av1_init_search_range(
                        max_mv_def.min(2 * mv_search_params.max_mv_magnitude),
                    );
                }
                if do_frame_data_update {
                    mv_search_params.max_mv_magnitude = -1;
                }
            }
        }
    }

    #[inline]
    pub(super) fn classify_screen_content_simple(
        counts_1: i64,
        counts_2: i64,
        area: i64,
    ) -> (bool, bool, i32, i32) {
        const BLOCK_AREA: i64 = 16 * 16;
        let allow_sc = counts_1 * BLOCK_AREA * 10 > area;
        let allow_intrabc = allow_sc && counts_2 * BLOCK_AREA * 12 > area;
        let use_sc = i32::from(allow_sc);
        let is_sc_type = i32::from(
            allow_intrabc
                || (counts_1 * BLOCK_AREA * 10 > area * 4 && counts_2 * BLOCK_AREA * 30 > area),
        );
        (allow_sc, allow_intrabc, use_sc, is_sc_type)
    }

    #[inline]
    pub(super) fn find_dominant_value(src: &[u8], stride: usize, rows: usize, cols: usize) -> u8 {
        let mut value_count = [0_u32; 256];
        let mut dominant_value_count: u32 = 0;
        let mut dominant_value: u8 = 0;
        for r in 0..rows {
            let row = &src[r * stride..r * stride + cols];
            for &value in row {
                let count = value_count[value as usize].wrapping_add(1);
                value_count[value as usize] = count;
                if count > dominant_value_count {
                    dominant_value = value;
                    dominant_value_count = count;
                }
            }
        }
        dominant_value
    }

    #[inline]
    pub(super) fn dilate_block(
        src: &[u8],
        src_stride: usize,
        dilated: &mut [MaybeUninit<u8>],
        dilated_stride: usize,
        rows: usize,
        cols: usize,
    ) {
        let dominant_value = find_dominant_value(src, src_stride, rows, cols);
        for r in 0..rows {
            let src_row = &src[r * src_stride..r * src_stride + cols];
            let dst_row = &mut dilated[r * dilated_stride..r * dilated_stride + cols];
            for (d, &s) in dst_row.iter_mut().zip(src_row.iter()) {
                d.write(s);
            }
        }
        for r in 0..rows {
            for c in 0..cols {
                let value = src[r * src_stride + c];
                if value == dominant_value {
                    if r != 0 {
                        dilated[(r - 1) * dilated_stride + c].write(value);
                    }
                    if r + 1 != rows {
                        dilated[(r + 1) * dilated_stride + c].write(value);
                    }
                    if c != 0 {
                        dilated[r * dilated_stride + (c - 1)].write(value);
                    }
                    if c + 1 != cols {
                        dilated[r * dilated_stride + (c + 1)].write(value);
                    }
                    if r != 0 && c != 0 {
                        dilated[(r - 1) * dilated_stride + (c - 1)].write(value);
                    }
                    if r != 0 && c + 1 != cols {
                        dilated[(r - 1) * dilated_stride + (c + 1)].write(value);
                    }
                    if r + 1 != rows && c != 0 {
                        dilated[(r + 1) * dilated_stride + (c - 1)].write(value);
                    }
                    if r + 1 != rows && c + 1 != cols {
                        dilated[(r + 1) * dilated_stride + (c + 1)].write(value);
                    }
                }
            }
        }
    }

    #[inline]
    pub(super) fn downconvert_hbd_block_16x16(
        src_hbd: &[u16],
        stride: usize,
        bd: i32,
        dst: &mut [u8; 256],
    ) {
        let shift = bd - 8;
        for blk_r in 0..kBlockHeight as usize {
            let src_row = &src_hbd[blk_r * stride..blk_r * stride + kBlockWidth as usize];
            let dst_row =
                &mut dst[blk_r * kBlockWidth as usize..(blk_r + 1) * kBlockWidth as usize];
            for (d, &s) in dst_row.iter_mut().zip(src_row.iter()) {
                let downconv_val = (s as i32) >> shift;
                c_assert!(
                    downconv_val < (1 << 8),
                    c"downconv_val < (1 << 8)",
                    c"upstream/aom/av1/encoder/encoder.c",
                    2330,
                    c"estimate_screen_content_antialiasing_aware"
                );
                *d = downconv_val as u8;
            }
        }
    }

    #[inline]
    pub(super) fn classify_screen_content_aa(
        fast_detection: bool,
        mut count_palette: i64,
        mut count_intrabc: i64,
        mut count_photo: i64,
        area: i64,
    ) -> (bool, bool, i32, i32) {
        if fast_detection {
            count_photo *= 2;
            count_palette *= 2;
            count_intrabc *= 2;
        }
        let blk_area = kBlockArea as i32 as i64;
        let allow_sc = (count_palette - count_photo / 16) * blk_area * 10 > area;
        let allow_intrabc = allow_sc && (count_intrabc - count_photo / 16) * blk_area * 12 > area;
        let use_sc = i32::from(allow_sc);
        let is_sc_type = i32::from(
            allow_intrabc
                || (count_palette * blk_area * 15 > area * 4
                    && count_intrabc * blk_area * 30 > area),
        );
        (allow_sc, allow_intrabc, use_sc, is_sc_type)
    }

    #[inline]
    pub(super) fn should_update_motion_estimation(
        search_site_cfg: &[[search_site_config; 6]; 3],
        y_stride: i32,
        y_stride_src: i32,
        fpf_y_stride: i32,
    ) -> bool {
        let src_s = search_site_cfg[SS_CFG_SRC as usize][DIAMOND as usize].stride;
        let la_s = search_site_cfg[SS_CFG_LOOKAHEAD as usize][DIAMOND as usize].stride;
        let fpf_s = search_site_cfg[SS_CFG_FPF as usize][DIAMOND as usize].stride;
        src_s == 0
            || la_s == 0
            || fpf_s == 0
            || y_stride != src_s
            || y_stride_src != la_s
            || fpf_y_stride != fpf_s
    }

    // ---- Postproc / motion / downscale / grain / superres RD / Haar / CDF / OBU ----

    #[inline]
    pub(super) fn extend_borders_mt_decision(
        num_mod_workers: i32,
        stage: MULTI_THREADED_MODULES,
        cdef_used: bool,
        non_reference_frame: i32,
        restoration_used: bool,
        superres_scaled: bool,
        plane_restore_type: RestorationType,
    ) -> bool {
        if num_mod_workers < 2 {
            return false;
        }
        match stage as u32 {
            5 => false,
            7 => cdef_used && non_reference_frame == 0 && !restoration_used && !superres_scaled,
            8 => restoration_used && plane_restore_type as u32 != RESTORE_NONE as i32 as u32,
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/encoder.c",
                    2788,
                    c"extend_borders_mt"
                );
                false
            }
        }
    }

    #[inline]
    pub(super) fn update_motion_stat_avg(
        cur_avg: i32,
        cnt_zeromv: i32,
        mi_rows: i32,
        mi_cols: i32,
    ) -> i32 {
        let avg_cnt_zeromv = 100 * cnt_zeromv / (mi_rows * mi_cols);
        if cur_avg == 0 {
            avg_cnt_zeromv
        } else {
            (3 * cur_avg + avg_cnt_zeromv) / 4
        }
    }

    #[inline]
    pub(super) fn select_non_svc_downscale_filter(
        cm_width: i32,
        cm_height: i32,
        unscaled_crop_w: i32,
        unscaled_crop_h: i32,
        default_filter: InterpFilter,
    ) -> (InterpFilter, i32) {
        let filter = if (cm_width << 1) == unscaled_crop_w && (cm_height << 1) == unscaled_crop_h {
            if cm_width * cm_height <= 320 * 180 {
                EIGHTTAP_SMOOTH
            } else {
                BILINEAR
            }
        } else if (cm_width << 2) == unscaled_crop_w && (cm_height << 2) == unscaled_crop_h {
            EIGHTTAP_SMOOTH
        } else if (cm_width << 2) == 3 * unscaled_crop_w && (cm_height << 2) == 3 * unscaled_crop_h
        {
            EIGHTTAP_REGULAR
        } else {
            default_filter
        };
        (filter, 8)
    }

    #[inline]
    pub(super) fn set_grain_syn_params(
        film_grain_params: &mut aom_film_grain_t,
        monochrome: u8,
        random_seed: u16,
    ) {
        film_grain_params.apply_grain = 1;
        film_grain_params.update_parameters = 1;
        film_grain_params.random_seed = random_seed;
        film_grain_params.num_y_points = 1;
        film_grain_params.scaling_points_y[0][0] = 128;
        film_grain_params.scaling_points_y[0][1] = 100;
        if monochrome == 0 {
            film_grain_params.num_cb_points = 1;
            film_grain_params.scaling_points_cb[0][0] = 128;
            film_grain_params.scaling_points_cb[0][1] = 100;
            film_grain_params.num_cr_points = 1;
            film_grain_params.scaling_points_cr[0][0] = 128;
            film_grain_params.scaling_points_cr[0][1] = 100;
        } else {
            film_grain_params.num_cb_points = 0;
            film_grain_params.num_cr_points = 0;
        }
        film_grain_params.chroma_scaling_from_luma = 0;
        film_grain_params.scaling_shift = 1;
        film_grain_params.ar_coeff_lag = 0;
        film_grain_params.ar_coeff_shift = 1;
        film_grain_params.overlap_flag = 1;
        film_grain_params.grain_scale_shift = 0;
    }

    #[inline]
    pub(super) fn compute_superres_rdcost(
        rate: i64,
        sse: i64,
        rdmult: i64,
        bit_depth: aom_bit_depth_t,
    ) -> f64 {
        let shift = 2_u32.wrapping_mul((bit_depth as u32).wrapping_sub(8));
        rate as f64 * rdmult as f64 / (1 << AV1_PROB_COST_SHIFT) as f64
            + (sse >> shift) as f64 * (1 << RDDIV_BITS) as f64
    }

    #[inline]
    pub(super) fn select_best_superres_denom(
        sses: &[i64; 8],
        rates: &[i64; 8],
        largest_tile_ids: &[i32; 8],
        rdmult: i64,
        bit_depth: aom_bit_depth_t,
    ) -> (i32, i64, i64, i32, f64) {
        let mut best_denom = -1_i32;
        let mut best_sse = i64::MAX;
        let mut best_rate = i64::MAX;
        let mut best_tile_id = 0_i32;
        let mut best_rdcost = f64::MAX;
        for denom in (SCALE_NUMERATOR + 1)..=(2 * SCALE_NUMERATOR) {
            let idx = (denom - (SCALE_NUMERATOR + 1)) as usize;
            let this_sse = sses[idx];
            let this_rate = rates[idx];
            let this_rdcost = compute_superres_rdcost(this_rate, this_sse, rdmult, bit_depth);
            if this_rdcost < best_rdcost {
                best_sse = this_sse;
                best_rate = this_rate;
                best_tile_id = largest_tile_ids[idx];
                best_rdcost = this_rdcost;
                best_denom = denom;
            }
        }
        (best_denom, best_sse, best_rate, best_tile_id, best_rdcost)
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn selective_disable_cdf_rtc(
        num_spatial_layers: i32,
        num_temporal_layers: i32,
        temporal_layer_id: i32,
        is_intra_only: bool,
        resize_pending: bool,
        high_source_sad: i32,
        frames_since_key: i32,
        is_cyclic_refresh_aq: bool,
        cr_counter_encode_maxq_sc: i32,
        frames_since_last_update: i32,
        frame_source_sad: u64,
    ) -> bool {
        if num_spatial_layers == 1 && num_temporal_layers == 1 {
            !(is_intra_only
                || resize_pending
                || high_source_sad != 0
                || frames_since_key < 30
                || (is_cyclic_refresh_aq && cr_counter_encode_maxq_sc < 30)
                || (frames_since_last_update > 8 && frame_source_sad > 0))
        } else if num_temporal_layers > 1 {
            temporal_layer_id == num_temporal_layers - 1
        } else {
            true
        }
    }

    #[inline]
    pub(super) fn subtract_stats(section: &mut FIRSTPASS_STATS, frame: &FIRSTPASS_STATS) {
        section.frame -= frame.frame;
        section.weight -= frame.weight;
        section.intra_error -= frame.intra_error;
        section.frame_avg_wavelet_energy -= frame.frame_avg_wavelet_energy;
        section.coded_error -= frame.coded_error;
        section.sr_coded_error -= frame.sr_coded_error;
        section.lt_coded_error -= frame.lt_coded_error;
        section.pcnt_inter -= frame.pcnt_inter;
        section.pcnt_motion -= frame.pcnt_motion;
        section.pcnt_second_ref -= frame.pcnt_second_ref;
        section.pcnt_neutral -= frame.pcnt_neutral;
        section.intra_skip_pct -= frame.intra_skip_pct;
        section.inactive_zone_rows -= frame.inactive_zone_rows;
        section.inactive_zone_cols -= frame.inactive_zone_cols;
        section.MVr -= frame.MVr;
        section.mvr_abs -= frame.mvr_abs;
        section.MVc -= frame.MVc;
        section.mvc_abs -= frame.mvc_abs;
        section.MVrv -= frame.MVrv;
        section.MVcv -= frame.MVcv;
        section.mv_in_out_count -= frame.mv_in_out_count;
        section.new_mv_count -= frame.new_mv_count;
        section.count -= frame.count;
        section.duration -= frame.duration;
    }

    #[inline]
    pub(super) fn compute_haar_energy_grid(
        y_crop_width: i32,
        y_crop_height: i32,
        is_screen_content_type: i32,
    ) -> (i32, i32) {
        let fp_block_size = get_fp_block_size(is_screen_content_type);
        let fp_w = block_size_wide[fp_block_size as usize] as i32;
        let fp_h = block_size_high[fp_block_size as usize] as i32;
        let num_unit_cols = get_num_blocks(y_crop_width, fp_w);
        let num_unit_rows = get_num_blocks(y_crop_height, fp_h);
        (num_unit_rows * (fp_h / 8), num_unit_cols * (fp_w / 8))
    }

    #[inline]
    pub(super) fn compute_haar_energy_per_mb(wavelet_energy: i64, num_mbs: i32) -> f64 {
        wavelet_energy as f64 / num_mbs as f64
    }

    #[inline]
    pub(super) fn compute_next_frame_id(
        current_frame_id: i32,
        frame_id_length: i32,
        sframe_dist: i32,
        first_two_bytes: Option<(u8, u8)>,
    ) -> i32 {
        let modulus = 1 << frame_id_length;
        if current_frame_id == -1 {
            if sframe_dist != 0 {
                0x37
            } else {
                let (lsb, msb) = first_two_bytes.unwrap_or((0, 0));
                (((msb as i32) << 8) + (lsb as i32)) % modulus
            }
        } else {
            (current_frame_id + 1 + modulus) % modulus
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_disable_cdf_update(
        cdf_update_mode: u8,
        cur_disable_cdf_update: bool,
        mode: MODE,
        is_intra_only: bool,
        show_frame: i32,
        disable_cdf_update_non_ref: bool,
        non_reference_frame: i32,
        frames_since_key: i32,
        selective_cdf_update: i32,
        selective_disable: bool,
    ) -> bool {
        match cdf_update_mode as i32 {
            0 => true,
            1 => {
                if disable_cdf_update_non_ref && non_reference_frame != 0 && frames_since_key > 2 {
                    true
                } else if selective_cdf_update != 0 {
                    selective_disable
                } else {
                    false
                }
            }
            2 => {
                if mode as i32 == GOOD as i32 || mode as i32 == ALLINTRA as i32 {
                    !(is_intra_only || show_frame == 0)
                } else {
                    selective_disable
                }
            }
            _ => cur_disable_cdf_update,
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_do_border_pad(
        mode: MODE,
        deltaq_mode: DELTAQ_MODE,
        enable_tpl_model: bool,
        aq_mode: AQ_MODE,
        seg_enabled: u8,
        roi_enabled: u8,
        sb_qp_sweep: i32,
        use_ducky_encode: i32,
        sharpness: i32,
    ) -> bool {
        mode as i32 == GOOD as i32
            && deltaq_mode as i32 == DELTA_Q_OBJECTIVE as i32
            && enable_tpl_model
            && aq_mode as i32 == NO_AQ as i32
            && seg_enabled == 0
            && roi_enabled == 0
            && sb_qp_sweep == 0
            && use_ducky_encode == 0
            && sharpness != 3
    }

    #[inline]
    pub(super) fn compute_order_hint_and_pyramid(
        frame_number: u32,
        order_offset: i32,
        order_hint_bits_minus_1: i32,
        layer_depth: i32,
        max_layer_depth: i32,
    ) -> (u32, u32, u32) {
        let display_order_hint = frame_number.wrapping_add(order_offset as u32);
        let order_hint =
            display_order_hint.wrapping_rem((1 << (order_hint_bits_minus_1 + 1)) as u32);
        let pyramid_level =
            get_true_pyr_level(layer_depth, display_order_hint as i32, max_layer_depth) as u32;
        (display_order_hint, order_hint, pyramid_level)
    }

    #[inline]
    pub(super) fn is_last_display_in_gf_group(
        display_idx: &[i32],
        size: i32,
        gf_frame_index: usize,
    ) -> bool {
        let cur = display_idx[gf_frame_index];
        for i in 0..size as usize {
            if display_idx[i] > cur {
                return false;
            }
        }
        true
    }

    #[inline]
    pub(super) fn validate_raw_frame_profile(
        profile: BITSTREAM_PROFILE,
        monochrome: u8,
        bit_depth: aom_bit_depth_t,
        subsampling_x: i32,
        subsampling_y: i32,
    ) -> Result<(), &'static [u8]> {
        if profile as i32 == PROFILE_0 as i32
            && monochrome == 0
            && (subsampling_x != 1 || subsampling_y != 1)
        {
            return Err(b"Non-4:2:0 color format requires profile 1 or 2\0");
        }
        if profile as i32 == PROFILE_1 as i32 && !(subsampling_x == 0 && subsampling_y == 0) {
            return Err(b"Profile 1 requires 4:4:4 color format\0");
        }
        if profile as i32 == PROFILE_2 as i32
            && bit_depth as u32 <= AOM_BITS_10 as i32 as u32
            && !(subsampling_x == 1 && subsampling_y == 0)
        {
            return Err(b"Profile 2 bit-depth <= 10 requires 4:2:2 color format\0");
        }
        Ok(())
    }

    #[inline]
    pub(super) fn adjust_allintra_noise_level(y_noise_level: f64) -> f32 {
        let mut level = (y_noise_level - 0.1_f64) as f32;
        level = (if 0.0_f64 > level as f64 {
            0.0_f64
        } else {
            level as f64
        }) as f32;
        if level as f64 > 0.0_f64 {
            level += 0.5_f64 as f32;
        }
        (if 5.0_f64 < level as f64 {
            5.0_f64
        } else {
            level as f64
        }) as f32
    }

    #[inline]
    pub(super) fn update_gf_group_index(gf_frame_index: &mut u8) {
        *gf_frame_index = gf_frame_index.wrapping_add(1);
        if *gf_frame_index as i32 == MAX_STATIC_GF_GROUP_LENGTH {
            *gf_frame_index = 0;
        }
    }

    #[inline]
    pub(super) fn update_fb_of_context_type(
        fb_of_context_type: &mut [i32; 8],
        current_frame_ref_type: usize,
        reset_all: bool,
        init_slot: i32,
        encode_show_existing: bool,
        is_key_frame: bool,
        refresh_frame_flags: i32,
    ) {
        if reset_all {
            fb_of_context_type.fill(-1);
            fb_of_context_type[current_frame_ref_type] = init_slot;
        }
        if !encode_show_existing {
            if is_key_frame {
                fb_of_context_type[current_frame_ref_type] = 0;
            } else {
                for i in 0..REF_FRAMES as i32 {
                    if refresh_frame_flags & (1 << i) != 0 {
                        fb_of_context_type[current_frame_ref_type] = i;
                        break;
                    }
                }
            }
        }
    }

    #[inline]
    pub(super) fn update_gm_stats(
        global_motion: &[WarpedMotionParams; 8],
        valid_gm_model_found: &mut [i32; 7],
        update_type: FRAME_UPDATE_TYPE,
    ) {
        let is_gm_present = i32::from(
            global_motion
                .iter()
                .any(|gm| gm.wmtype as i32 != IDENTITY as i32),
        );
        let slot = &mut valid_gm_model_found[update_type as usize];
        if *slot == i32::MAX {
            *slot = is_gm_present;
        } else {
            *slot |= is_gm_present;
        }
    }

    #[inline]
    pub(super) fn should_stop_parallel_frame_scan(gf_group: &GF_GROUP, i: usize) -> bool {
        i as i32 == gf_group.size - 1
            || (gf_group.frame_parallel_level[i + 1] == 0
                && (gf_group.update_type[i + 1] as i32 == ARF_UPDATE as i32
                    || gf_group.update_type[i + 1] as i32 == INTNL_ARF_UPDATE as i32))
            || gf_group.frame_parallel_level[i + 1] == 1
    }

    // ---- Section 5 OBU -> Annex B & Global Headers ----

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct AnnexBObuPlan {
        pub obu_header_size: usize,
        pub saved_obu_header: [u8; 2],
        pub obu_header_and_len_bytes: usize,
        pub total_obu_bytes_read: usize,
        pub length_of_obu_size: usize,
        pub encoded_obu_size: [u8; 8],
        pub out_advance: usize,
        pub move_tail_len: usize,
    }

    #[inline]
    pub(super) fn plan_annexb_obu_rewrite(
        initialized_remaining: &[u8],
        avail_capacity: usize,
    ) -> Option<AnnexBObuPlan> {
        let remaining_size = initialized_remaining.len();
        if remaining_size == 0 {
            return None;
        }
        let obu_header_size = if ((initialized_remaining[0] >> 2) & 0x1) != 0 {
            2_usize
        } else {
            1_usize
        };
        if remaining_size < obu_header_size {
            return None;
        }
        let mut saved_obu_header = [0_u8; 2];
        saved_obu_header[..obu_header_size]
            .copy_from_slice(&initialized_remaining[..obu_header_size]);
        saved_obu_header[0] &= !0x2;

        let (obu_payload_size, length_of_payload_size) =
            aom_uleb_decode(&initialized_remaining[obu_header_size..])?;
        let obu_header_and_len_bytes = obu_header_size.checked_add(length_of_payload_size)?;
        let move_tail_len = remaining_size.checked_sub(obu_header_and_len_bytes)?;
        let payload_len = usize::try_from(obu_payload_size).ok()?;
        let total_obu_bytes_read = obu_header_and_len_bytes.checked_add(payload_len)?;
        if total_obu_bytes_read > remaining_size {
            return None;
        }

        let obu_size = (obu_header_size as u64).checked_add(obu_payload_size)?;
        let length_of_obu_size = aom_uleb_size_in_bytes(obu_size);
        let new_prefix_len = length_of_obu_size.checked_add(obu_header_size)?;
        if move_tail_len > avail_capacity || new_prefix_len > avail_capacity - move_tail_len {
            return None;
        }

        let mut encoded_obu_size = [0_u8; 8];
        if length_of_obu_size > 8
            || aom_uleb_encode(obu_size, &mut encoded_obu_size[..length_of_obu_size])
                != Some(length_of_obu_size)
        {
            return None;
        }
        let out_advance = length_of_obu_size.checked_add(usize::try_from(obu_size).ok()?)?;
        Some(AnnexBObuPlan {
            obu_header_size,
            saved_obu_header,
            obu_header_and_len_bytes,
            total_obu_bytes_read,
            length_of_obu_size,
            encoded_obu_size,
            out_advance,
            move_tail_len,
        })
    }

    #[inline]
    pub(super) fn pack_global_header_obu(
        header_buf: &mut [u8; 512],
        sequence_header_size: u32,
        write_obu_header: impl FnOnce(&mut [u8; 512]) -> usize,
    ) -> Option<usize> {
        let seq_sz = sequence_header_size as usize;
        c_assert!(
            seq_sz <= header_buf.len(),
            c"sequence_header_size <= sizeof(header_buf)",
            c"upstream/aom/av1/encoder/encoder.c",
            6081,
            c"av1_get_global_headers"
        );
        if seq_sz == 0 {
            return None;
        }
        let obu_header_size = 1_usize;
        let size_field_size = aom_uleb_size_in_bytes(sequence_header_size as u64);
        let payload_offset = obu_header_size.checked_add(size_field_size)?;
        let total_size = payload_offset.checked_add(seq_sz)?;
        if total_size > header_buf.len() {
            return None;
        }
        header_buf.copy_within(0..seq_sz, payload_offset);
        if write_obu_header(header_buf) != obu_header_size {
            return None;
        }
        let coded_size_field_size = aom_uleb_encode(
            sequence_header_size as u64,
            &mut header_buf[obu_header_size..obu_header_size + size_field_size],
        )?;
        c_assert!(
            coded_size_field_size == size_field_size,
            c"coded_size_field_size == size_field_size",
            c"upstream/aom/av1/encoder/encoder.c",
            6105,
            c"av1_get_global_headers"
        );
        Some(total_size)
    }

    // ---- Encoding flags & RTC reference config ----

    #[inline]
    pub(super) fn rtc_set_updates_ref_frame_config(
        ext_refresh_frame_flags: &mut ExtRefreshFrameFlagsInfo,
        rtc_ref: &mut RTC_REF,
    ) {
        ext_refresh_frame_flags.update_pending = true;
        ext_refresh_frame_flags.last_frame = rtc_ref.refresh[rtc_ref.ref_idx[0] as usize] != 0;
        ext_refresh_frame_flags.golden_frame = rtc_ref.refresh[rtc_ref.ref_idx[3] as usize] != 0;
        ext_refresh_frame_flags.bwd_ref_frame = rtc_ref.refresh[rtc_ref.ref_idx[4] as usize] != 0;
        ext_refresh_frame_flags.alt2_ref_frame = rtc_ref.refresh[rtc_ref.ref_idx[5] as usize] != 0;
        ext_refresh_frame_flags.alt_ref_frame = rtc_ref.refresh[rtc_ref.ref_idx[6] as usize] != 0;
        rtc_ref.non_reference_frame = i32::from(!rtc_ref.refresh.iter().any(|&r| r == 1));
    }

    #[inline]
    pub(super) fn rtc_set_references_external_ref_frame_config(reference: &[i32; 7]) -> i32 {
        let mut ref_flags = AOM_REFFRAME_ALL as i32;
        for (i, &r) in reference.iter().enumerate() {
            if r == 0 {
                ref_flags ^= 1 << i;
            }
        }
        ref_flags
    }

    #[inline]
    pub(super) fn apply_encoding_flags(
        flags: aom_enc_frame_flags_t,
        tool_cfg: &ToolCfg,
        kf_cfg: &KeyFrameCfg,
        rtc_ref: &mut RTC_REF,
        ext_flags: &mut ExternalFlags,
    ) {
        ext_flags.ref_frame_flags = AOM_REFFRAME_ALL as i32;
        let no_ref_mask = (AOM_EFLAG_NO_REF_LAST
            | AOM_EFLAG_NO_REF_LAST2
            | AOM_EFLAG_NO_REF_LAST3
            | AOM_EFLAG_NO_REF_GF
            | AOM_EFLAG_NO_REF_ARF
            | AOM_EFLAG_NO_REF_BWD
            | AOM_EFLAG_NO_REF_ARF2) as aom_enc_frame_flags_t;
        if flags & no_ref_mask != 0 {
            let mut ref_0 = AOM_REFFRAME_ALL as i32;
            if flags & AOM_EFLAG_NO_REF_LAST as aom_enc_frame_flags_t != 0 {
                ref_0 ^= AOM_LAST_FLAG as i32;
            }
            if flags & AOM_EFLAG_NO_REF_LAST2 as aom_enc_frame_flags_t != 0 {
                ref_0 ^= AOM_LAST2_FLAG as i32;
            }
            if flags & AOM_EFLAG_NO_REF_LAST3 as aom_enc_frame_flags_t != 0 {
                ref_0 ^= AOM_LAST3_FLAG as i32;
            }
            if flags & AOM_EFLAG_NO_REF_GF as aom_enc_frame_flags_t != 0 {
                ref_0 ^= AOM_GOLD_FLAG as i32;
            }
            if flags & AOM_EFLAG_NO_REF_ARF as aom_enc_frame_flags_t != 0 {
                ref_0 ^= AOM_ALT_FLAG as i32;
                ref_0 ^= AOM_BWD_FLAG as i32;
                ref_0 ^= AOM_ALT2_FLAG as i32;
            } else {
                if flags & AOM_EFLAG_NO_REF_BWD as aom_enc_frame_flags_t != 0 {
                    ref_0 ^= AOM_BWD_FLAG as i32;
                }
                if flags & AOM_EFLAG_NO_REF_ARF2 as aom_enc_frame_flags_t != 0 {
                    ref_0 ^= AOM_ALT2_FLAG as i32;
                }
            }
            if let Some(valid) = validate_use_as_reference(ref_0) {
                ext_flags.ref_frame_flags = valid;
            }
        } else if rtc_ref.set_ref_frame_config != 0 {
            let ref_1 = rtc_set_references_external_ref_frame_config(&rtc_ref.reference);
            if let Some(valid) = validate_use_as_reference(ref_1) {
                ext_flags.ref_frame_flags = valid;
            }
        }

        let no_upd_mask = (AOM_EFLAG_NO_UPD_LAST | AOM_EFLAG_NO_UPD_GF | AOM_EFLAG_NO_UPD_ARF)
            as aom_enc_frame_flags_t;
        if flags & no_upd_mask != 0 {
            let mut upd = AOM_REFFRAME_ALL as i32;
            if flags & AOM_EFLAG_NO_UPD_LAST as aom_enc_frame_flags_t != 0 {
                upd ^= AOM_LAST_FLAG as i32;
            }
            if flags & AOM_EFLAG_NO_UPD_GF as aom_enc_frame_flags_t != 0 {
                upd ^= AOM_GOLD_FLAG as i32;
            }
            if flags & AOM_EFLAG_NO_UPD_ARF as aom_enc_frame_flags_t != 0 {
                upd ^= AOM_ALT_FLAG as i32;
                upd ^= AOM_BWD_FLAG as i32;
                upd ^= AOM_ALT2_FLAG as i32;
            }
            ext_flags.refresh_frame.last_frame = upd & AOM_LAST_FLAG as i32 != 0;
            ext_flags.refresh_frame.golden_frame = upd & AOM_GOLD_FLAG as i32 != 0;
            ext_flags.refresh_frame.alt_ref_frame = upd & AOM_ALT_FLAG as i32 != 0;
            ext_flags.refresh_frame.bwd_ref_frame = upd & AOM_BWD_FLAG as i32 != 0;
            ext_flags.refresh_frame.alt2_ref_frame = upd & AOM_ALT2_FLAG as i32 != 0;
            ext_flags.refresh_frame.update_pending = true;
        } else if rtc_ref.set_ref_frame_config != 0 {
            rtc_set_updates_ref_frame_config(&mut ext_flags.refresh_frame, rtc_ref);
        } else {
            ext_flags.refresh_frame.update_pending = false;
        }

        ext_flags.use_ref_frame_mvs = tool_cfg.enable_ref_frame_mvs
            && (flags & AOM_EFLAG_NO_REF_FRAME_MVS as aom_enc_frame_flags_t == 0);
        ext_flags.use_error_resilient = tool_cfg.error_resilient_mode
            || (flags & AOM_EFLAG_ERROR_RESILIENT as aom_enc_frame_flags_t != 0);
        ext_flags.use_s_frame =
            kf_cfg.enable_sframe || (flags & AOM_EFLAG_SET_S_FRAME as aom_enc_frame_flags_t != 0);
        ext_flags.use_primary_ref_none =
            flags & AOM_EFLAG_SET_PRIMARY_REF_NONE as aom_enc_frame_flags_t != 0;
        if flags & AOM_EFLAG_NO_UPD_ENTROPY as aom_enc_frame_flags_t != 0 {
            ext_flags.refresh_frame_context = false;
            ext_flags.refresh_frame_context_pending = true;
        }
    }

    #[inline]
    pub(super) fn get_ref_frame_flags(
        use_one_pass_rt_params: bool,
        use_nonrd_altref_frame: i32,
        ref_frame_addrs: &[usize; 7],
        ext_ref_frame_flags: i32,
    ) -> i32 {
        let mut flags = ext_ref_frame_flags;
        for i in 1..INTER_REFS_PER_FRAME as usize {
            let this_ref = ref_frame_addrs[i];
            let index = if use_one_pass_rt_params
                && ref_frame_priority_order[i] as i32 == GOLDEN_FRAME as i32
            {
                (1 + use_nonrd_altref_frame) as usize
            } else {
                i
            };
            for j in 0..index {
                if this_ref == ref_frame_addrs[j]
                    && (flags & (1 << (ref_frame_priority_order[j] as i32 - 1))) != 0
                {
                    flags &= !(1 << (ref_frame_priority_order[i] as i32 - 1));
                    break;
                }
            }
        }
        flags
    }

    // ---- Variance/SAD vtable initializers ----

    pub(super) fn init_lowbd_var_fns(
        fn_ptr: &mut [aom_variance_fn_ptr_t; 22],
        vf: &[aom_variance_fn_t; 22],
    ) {
        fn_ptr[BLOCK_4X4 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad4x4_c),
            sdsf: None,
            sdaf: None,
            vf: vf[BLOCK_4X4 as usize],
            svf: Some(aom_sub_pixel_variance4x4_c),
            svaf: Some(aom_sub_pixel_avg_variance4x4_c),
            sdx4df: Some(aom_sad4x4x4d_c),
            sdx3df: Some(aom_sad4x4x3d_c),
            sdsx4df: None,
            msdf: Some(aom_masked_sad4x4_c),
            msvf: Some(aom_masked_sub_pixel_variance4x4_c),
            osdf: Some(aom_obmc_sad4x4_c),
            ovf: Some(aom_obmc_variance4x4_c),
            osvf: Some(aom_obmc_sub_pixel_variance4x4_c),
        };
        fn_ptr[BLOCK_4X8 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad4x8_c),
            sdsf: None,
            sdaf: None,
            vf: vf[BLOCK_4X8 as usize],
            svf: Some(aom_sub_pixel_variance4x8_c),
            svaf: Some(aom_sub_pixel_avg_variance4x8_c),
            sdx4df: Some(aom_sad4x8x4d_c),
            sdx3df: Some(aom_sad4x8x3d_c),
            sdsx4df: None,
            msdf: Some(aom_masked_sad4x8_c),
            msvf: Some(aom_masked_sub_pixel_variance4x8_c),
            osdf: Some(aom_obmc_sad4x8_c),
            ovf: Some(aom_obmc_variance4x8_c),
            osvf: Some(aom_obmc_sub_pixel_variance4x8_c),
        };
        fn_ptr[BLOCK_8X4 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad8x4_c),
            sdsf: None,
            sdaf: None,
            vf: vf[BLOCK_8X4 as usize],
            svf: Some(aom_sub_pixel_variance8x4_c),
            svaf: Some(aom_sub_pixel_avg_variance8x4_c),
            sdx4df: Some(aom_sad8x4x4d_c),
            sdx3df: Some(aom_sad8x4x3d_c),
            sdsx4df: None,
            msdf: Some(aom_masked_sad8x4_c),
            msvf: Some(aom_masked_sub_pixel_variance8x4_c),
            osdf: Some(aom_obmc_sad8x4_c),
            ovf: Some(aom_obmc_variance8x4_c),
            osvf: Some(aom_obmc_sub_pixel_variance8x4_c),
        };
        fn_ptr[BLOCK_8X8 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad8x8_c),
            sdsf: None,
            sdaf: Some(aom_sad8x8_avg_c),
            vf: vf[BLOCK_8X8 as usize],
            svf: Some(aom_sub_pixel_variance8x8_c),
            svaf: Some(aom_sub_pixel_avg_variance8x8_c),
            sdx4df: Some(aom_sad8x8x4d_c),
            sdx3df: Some(aom_sad8x8x3d_c),
            sdsx4df: None,
            msdf: Some(aom_masked_sad8x8_c),
            msvf: Some(aom_masked_sub_pixel_variance8x8_c),
            osdf: Some(aom_obmc_sad8x8_c),
            ovf: Some(aom_obmc_variance8x8_c),
            osvf: Some(aom_obmc_sub_pixel_variance8x8_c),
        };
        fn_ptr[BLOCK_8X16 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad8x16_c),
            sdsf: Some(aom_sad_skip_8x16_c),
            sdaf: Some(aom_sad8x16_avg_c),
            vf: vf[BLOCK_8X16 as usize],
            svf: Some(aom_sub_pixel_variance8x16_c),
            svaf: Some(aom_sub_pixel_avg_variance8x16_c),
            sdx4df: Some(aom_sad8x16x4d_c),
            sdx3df: Some(aom_sad8x16x3d_c),
            sdsx4df: Some(aom_sad_skip_8x16x4d_c),
            msdf: Some(aom_masked_sad8x16_c),
            msvf: Some(aom_masked_sub_pixel_variance8x16_c),
            osdf: Some(aom_obmc_sad8x16_c),
            ovf: Some(aom_obmc_variance8x16_c),
            osvf: Some(aom_obmc_sub_pixel_variance8x16_c),
        };
        fn_ptr[BLOCK_16X8 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad16x8_c),
            sdsf: None,
            sdaf: Some(aom_sad16x8_avg_c),
            vf: vf[BLOCK_16X8 as usize],
            svf: Some(aom_sub_pixel_variance16x8_c),
            svaf: Some(aom_sub_pixel_avg_variance16x8_c),
            sdx4df: Some(aom_sad16x8x4d_c),
            sdx3df: Some(aom_sad16x8x3d_c),
            sdsx4df: None,
            msdf: Some(aom_masked_sad16x8_c),
            msvf: Some(aom_masked_sub_pixel_variance16x8_c),
            osdf: Some(aom_obmc_sad16x8_c),
            ovf: Some(aom_obmc_variance16x8_c),
            osvf: Some(aom_obmc_sub_pixel_variance16x8_c),
        };
        fn_ptr[BLOCK_16X16 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad16x16_c),
            sdsf: Some(aom_sad_skip_16x16_c),
            sdaf: Some(aom_sad16x16_avg_c),
            vf: vf[BLOCK_16X16 as usize],
            svf: Some(aom_sub_pixel_variance16x16_c),
            svaf: Some(aom_sub_pixel_avg_variance16x16_c),
            sdx4df: Some(aom_sad16x16x4d_c),
            sdx3df: Some(aom_sad16x16x3d_c),
            sdsx4df: Some(aom_sad_skip_16x16x4d_c),
            msdf: Some(aom_masked_sad16x16_c),
            msvf: Some(aom_masked_sub_pixel_variance16x16_c),
            osdf: Some(aom_obmc_sad16x16_c),
            ovf: Some(aom_obmc_variance16x16_c),
            osvf: Some(aom_obmc_sub_pixel_variance16x16_c),
        };
        fn_ptr[BLOCK_16X32 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad16x32_c),
            sdsf: Some(aom_sad_skip_16x32_c),
            sdaf: Some(aom_sad16x32_avg_c),
            vf: vf[BLOCK_16X32 as usize],
            svf: Some(aom_sub_pixel_variance16x32_c),
            svaf: Some(aom_sub_pixel_avg_variance16x32_c),
            sdx4df: Some(aom_sad16x32x4d_c),
            sdx3df: Some(aom_sad16x32x3d_c),
            sdsx4df: Some(aom_sad_skip_16x32x4d_c),
            msdf: Some(aom_masked_sad16x32_c),
            msvf: Some(aom_masked_sub_pixel_variance16x32_c),
            osdf: Some(aom_obmc_sad16x32_c),
            ovf: Some(aom_obmc_variance16x32_c),
            osvf: Some(aom_obmc_sub_pixel_variance16x32_c),
        };
        fn_ptr[BLOCK_32X16 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad32x16_c),
            sdsf: Some(aom_sad_skip_32x16_c),
            sdaf: Some(aom_sad32x16_avg_c),
            vf: vf[BLOCK_32X16 as usize],
            svf: Some(aom_sub_pixel_variance32x16_c),
            svaf: Some(aom_sub_pixel_avg_variance32x16_c),
            sdx4df: Some(aom_sad32x16x4d_c),
            sdx3df: Some(aom_sad32x16x3d_c),
            sdsx4df: Some(aom_sad_skip_32x16x4d_c),
            msdf: Some(aom_masked_sad32x16_c),
            msvf: Some(aom_masked_sub_pixel_variance32x16_c),
            osdf: Some(aom_obmc_sad32x16_c),
            ovf: Some(aom_obmc_variance32x16_c),
            osvf: Some(aom_obmc_sub_pixel_variance32x16_c),
        };
        fn_ptr[BLOCK_32X32 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad32x32_c),
            sdsf: Some(aom_sad_skip_32x32_c),
            sdaf: Some(aom_sad32x32_avg_c),
            vf: vf[BLOCK_32X32 as usize],
            svf: Some(aom_sub_pixel_variance32x32_c),
            svaf: Some(aom_sub_pixel_avg_variance32x32_c),
            sdx4df: Some(aom_sad32x32x4d_c),
            sdx3df: Some(aom_sad32x32x3d_c),
            sdsx4df: Some(aom_sad_skip_32x32x4d_c),
            msdf: Some(aom_masked_sad32x32_c),
            msvf: Some(aom_masked_sub_pixel_variance32x32_c),
            osdf: Some(aom_obmc_sad32x32_c),
            ovf: Some(aom_obmc_variance32x32_c),
            osvf: Some(aom_obmc_sub_pixel_variance32x32_c),
        };
        fn_ptr[BLOCK_32X64 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad32x64_c),
            sdsf: Some(aom_sad_skip_32x64_c),
            sdaf: Some(aom_sad32x64_avg_c),
            vf: vf[BLOCK_32X64 as usize],
            svf: Some(aom_sub_pixel_variance32x64_c),
            svaf: Some(aom_sub_pixel_avg_variance32x64_c),
            sdx4df: Some(aom_sad32x64x4d_c),
            sdx3df: Some(aom_sad32x64x3d_c),
            sdsx4df: Some(aom_sad_skip_32x64x4d_c),
            msdf: Some(aom_masked_sad32x64_c),
            msvf: Some(aom_masked_sub_pixel_variance32x64_c),
            osdf: Some(aom_obmc_sad32x64_c),
            ovf: Some(aom_obmc_variance32x64_c),
            osvf: Some(aom_obmc_sub_pixel_variance32x64_c),
        };
        fn_ptr[BLOCK_64X32 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad64x32_c),
            sdsf: Some(aom_sad_skip_64x32_c),
            sdaf: Some(aom_sad64x32_avg_c),
            vf: vf[BLOCK_64X32 as usize],
            svf: Some(aom_sub_pixel_variance64x32_c),
            svaf: Some(aom_sub_pixel_avg_variance64x32_c),
            sdx4df: Some(aom_sad64x32x4d_c),
            sdx3df: Some(aom_sad64x32x3d_c),
            sdsx4df: Some(aom_sad_skip_64x32x4d_c),
            msdf: Some(aom_masked_sad64x32_c),
            msvf: Some(aom_masked_sub_pixel_variance64x32_c),
            osdf: Some(aom_obmc_sad64x32_c),
            ovf: Some(aom_obmc_variance64x32_c),
            osvf: Some(aom_obmc_sub_pixel_variance64x32_c),
        };
        fn_ptr[BLOCK_64X64 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad64x64_c),
            sdsf: Some(aom_sad_skip_64x64_c),
            sdaf: Some(aom_sad64x64_avg_c),
            vf: vf[BLOCK_64X64 as usize],
            svf: Some(aom_sub_pixel_variance64x64_c),
            svaf: Some(aom_sub_pixel_avg_variance64x64_c),
            sdx4df: Some(aom_sad64x64x4d_c),
            sdx3df: Some(aom_sad64x64x3d_c),
            sdsx4df: Some(aom_sad_skip_64x64x4d_c),
            msdf: Some(aom_masked_sad64x64_c),
            msvf: Some(aom_masked_sub_pixel_variance64x64_c),
            osdf: Some(aom_obmc_sad64x64_c),
            ovf: Some(aom_obmc_variance64x64_c),
            osvf: Some(aom_obmc_sub_pixel_variance64x64_c),
        };
        fn_ptr[BLOCK_64X128 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad64x128_c),
            sdsf: Some(aom_sad_skip_64x128_c),
            sdaf: Some(aom_sad64x128_avg_c),
            vf: vf[BLOCK_64X128 as usize],
            svf: Some(aom_sub_pixel_variance64x128_c),
            svaf: Some(aom_sub_pixel_avg_variance64x128_c),
            sdx4df: Some(aom_sad64x128x4d_c),
            sdx3df: Some(aom_sad64x128x3d_c),
            sdsx4df: Some(aom_sad_skip_64x128x4d_c),
            msdf: Some(aom_masked_sad64x128_c),
            msvf: Some(aom_masked_sub_pixel_variance64x128_c),
            osdf: Some(aom_obmc_sad64x128_c),
            ovf: Some(aom_obmc_variance64x128_c),
            osvf: Some(aom_obmc_sub_pixel_variance64x128_c),
        };
        fn_ptr[BLOCK_128X64 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad128x64_c),
            sdsf: Some(aom_sad_skip_128x64_c),
            sdaf: Some(aom_sad128x64_avg_c),
            vf: vf[BLOCK_128X64 as usize],
            svf: Some(aom_sub_pixel_variance128x64_c),
            svaf: Some(aom_sub_pixel_avg_variance128x64_c),
            sdx4df: Some(aom_sad128x64x4d_c),
            sdx3df: Some(aom_sad128x64x3d_c),
            sdsx4df: Some(aom_sad_skip_128x64x4d_c),
            msdf: Some(aom_masked_sad128x64_c),
            msvf: Some(aom_masked_sub_pixel_variance128x64_c),
            osdf: Some(aom_obmc_sad128x64_c),
            ovf: Some(aom_obmc_variance128x64_c),
            osvf: Some(aom_obmc_sub_pixel_variance128x64_c),
        };
        fn_ptr[BLOCK_128X128 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad128x128_c),
            sdsf: Some(aom_sad_skip_128x128_c),
            sdaf: Some(aom_sad128x128_avg_c),
            vf: vf[BLOCK_128X128 as usize],
            svf: Some(aom_sub_pixel_variance128x128_c),
            svaf: Some(aom_sub_pixel_avg_variance128x128_c),
            sdx4df: Some(aom_sad128x128x4d_c),
            sdx3df: Some(aom_sad128x128x3d_c),
            sdsx4df: Some(aom_sad_skip_128x128x4d_c),
            msdf: Some(aom_masked_sad128x128_c),
            msvf: Some(aom_masked_sub_pixel_variance128x128_c),
            osdf: Some(aom_obmc_sad128x128_c),
            ovf: Some(aom_obmc_variance128x128_c),
            osvf: Some(aom_obmc_sub_pixel_variance128x128_c),
        };
        fn_ptr[BLOCK_4X16 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad4x16_c),
            sdsf: Some(aom_sad_skip_4x16_c),
            sdaf: None,
            vf: vf[BLOCK_4X16 as usize],
            svf: Some(aom_sub_pixel_variance4x16_c),
            svaf: Some(aom_sub_pixel_avg_variance4x16_c),
            sdx4df: Some(aom_sad4x16x4d_c),
            sdx3df: Some(aom_sad4x16x3d_c),
            sdsx4df: Some(aom_sad_skip_4x16x4d_c),
            msdf: Some(aom_masked_sad4x16_c),
            msvf: Some(aom_masked_sub_pixel_variance4x16_c),
            osdf: Some(aom_obmc_sad4x16_c),
            ovf: Some(aom_obmc_variance4x16_c),
            osvf: Some(aom_obmc_sub_pixel_variance4x16_c),
        };
        fn_ptr[BLOCK_16X4 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad16x4_c),
            sdsf: None,
            sdaf: None,
            vf: vf[BLOCK_16X4 as usize],
            svf: Some(aom_sub_pixel_variance16x4_c),
            svaf: Some(aom_sub_pixel_avg_variance16x4_c),
            sdx4df: Some(aom_sad16x4x4d_c),
            sdx3df: Some(aom_sad16x4x3d_c),
            sdsx4df: None,
            msdf: Some(aom_masked_sad16x4_c),
            msvf: Some(aom_masked_sub_pixel_variance16x4_c),
            osdf: Some(aom_obmc_sad16x4_c),
            ovf: Some(aom_obmc_variance16x4_c),
            osvf: Some(aom_obmc_sub_pixel_variance16x4_c),
        };
        fn_ptr[BLOCK_8X32 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad8x32_c),
            sdsf: Some(aom_sad_skip_8x32_c),
            sdaf: Some(aom_sad8x32_avg_c),
            vf: vf[BLOCK_8X32 as usize],
            svf: Some(aom_sub_pixel_variance8x32_c),
            svaf: Some(aom_sub_pixel_avg_variance8x32_c),
            sdx4df: Some(aom_sad8x32x4d_c),
            sdx3df: Some(aom_sad8x32x3d_c),
            sdsx4df: Some(aom_sad_skip_8x32x4d_c),
            msdf: Some(aom_masked_sad8x32_c),
            msvf: Some(aom_masked_sub_pixel_variance8x32_c),
            osdf: Some(aom_obmc_sad8x32_c),
            ovf: Some(aom_obmc_variance8x32_c),
            osvf: Some(aom_obmc_sub_pixel_variance8x32_c),
        };
        fn_ptr[BLOCK_32X8 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad32x8_c),
            sdsf: None,
            sdaf: Some(aom_sad32x8_avg_c),
            vf: vf[BLOCK_32X8 as usize],
            svf: Some(aom_sub_pixel_variance32x8_c),
            svaf: Some(aom_sub_pixel_avg_variance32x8_c),
            sdx4df: Some(aom_sad32x8x4d_c),
            sdx3df: Some(aom_sad32x8x3d_c),
            sdsx4df: None,
            msdf: Some(aom_masked_sad32x8_c),
            msvf: Some(aom_masked_sub_pixel_variance32x8_c),
            osdf: Some(aom_obmc_sad32x8_c),
            ovf: Some(aom_obmc_variance32x8_c),
            osvf: Some(aom_obmc_sub_pixel_variance32x8_c),
        };
        fn_ptr[BLOCK_16X64 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad16x64_c),
            sdsf: Some(aom_sad_skip_16x64_c),
            sdaf: Some(aom_sad16x64_avg_c),
            vf: vf[BLOCK_16X64 as usize],
            svf: Some(aom_sub_pixel_variance16x64_c),
            svaf: Some(aom_sub_pixel_avg_variance16x64_c),
            sdx4df: Some(aom_sad16x64x4d_c),
            sdx3df: Some(aom_sad16x64x3d_c),
            sdsx4df: Some(aom_sad_skip_16x64x4d_c),
            msdf: Some(aom_masked_sad16x64_c),
            msvf: Some(aom_masked_sub_pixel_variance16x64_c),
            osdf: Some(aom_obmc_sad16x64_c),
            ovf: Some(aom_obmc_variance16x64_c),
            osvf: Some(aom_obmc_sub_pixel_variance16x64_c),
        };
        fn_ptr[BLOCK_64X16 as usize] = aom_variance_fn_ptr_t {
            sdf: Some(aom_sad64x16_c),
            sdsf: Some(aom_sad_skip_64x16_c),
            sdaf: Some(aom_sad64x16_avg_c),
            vf: vf[BLOCK_64X16 as usize],
            svf: Some(aom_sub_pixel_variance64x16_c),
            svaf: Some(aom_sub_pixel_avg_variance64x16_c),
            sdx4df: Some(aom_sad64x16x4d_c),
            sdx3df: Some(aom_sad64x16x3d_c),
            sdsx4df: Some(aom_sad_skip_64x16x4d_c),
            msdf: Some(aom_masked_sad64x16_c),
            msvf: Some(aom_masked_sub_pixel_variance64x16_c),
            osdf: Some(aom_obmc_sad64x16_c),
            ovf: Some(aom_obmc_variance64x16_c),
            osvf: Some(aom_obmc_sub_pixel_variance64x16_c),
        };
    }

    // === SAFE INIT_HIGHBD_VAR_FNS ===
    pub(super) fn init_highbd_var_fns(
        fn_ptr: &mut [aom_variance_fn_ptr_t; 22],
        bit_depth: u32,
        vf: &[aom_variance_fn_t; 22],
    ) {
        match bit_depth {
            8 => {
                fn_ptr[BLOCK_4X4 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad4x4_c),
                    sdsf: None,
                    sdaf: None,
                    vf: vf[BLOCK_4X4 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance4x4_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance4x4_c),
                    sdx4df: Some(aom_highbd_sad4x4x4d_c),
                    sdx3df: Some(aom_highbd_sad4x4x3d_c),
                    sdsx4df: None,
                    msdf: Some(aom_highbd_masked_sad4x4_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance4x4_c),
                    osdf: Some(aom_highbd_obmc_sad4x4_c),
                    ovf: Some(aom_highbd_8_obmc_variance4x4_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance4x4_c),
                };
                fn_ptr[BLOCK_4X8 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad4x8_c),
                    sdsf: None,
                    sdaf: None,
                    vf: vf[BLOCK_4X8 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance4x8_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance4x8_c),
                    sdx4df: Some(aom_highbd_sad4x8x4d_c),
                    sdx3df: Some(aom_highbd_sad4x8x3d_c),
                    sdsx4df: None,
                    msdf: Some(aom_highbd_masked_sad4x8_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance4x8_c),
                    osdf: Some(aom_highbd_obmc_sad4x8_c),
                    ovf: Some(aom_highbd_8_obmc_variance4x8_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance4x8_c),
                };
                fn_ptr[BLOCK_8X4 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad8x4_c),
                    sdsf: None,
                    sdaf: None,
                    vf: vf[BLOCK_8X4 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance8x4_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance8x4_c),
                    sdx4df: Some(aom_highbd_sad8x4x4d_c),
                    sdx3df: Some(aom_highbd_sad8x4x3d_c),
                    sdsx4df: None,
                    msdf: Some(aom_highbd_masked_sad8x4_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance8x4_c),
                    osdf: Some(aom_highbd_obmc_sad8x4_c),
                    ovf: Some(aom_highbd_8_obmc_variance8x4_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance8x4_c),
                };
                fn_ptr[BLOCK_8X8 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad8x8_c),
                    sdsf: None,
                    sdaf: Some(aom_highbd_sad8x8_avg_c),
                    vf: vf[BLOCK_8X8 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance8x8_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance8x8_c),
                    sdx4df: Some(aom_highbd_sad8x8x4d_c),
                    sdx3df: Some(aom_highbd_sad8x8x3d_c),
                    sdsx4df: None,
                    msdf: Some(aom_highbd_masked_sad8x8_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance8x8_c),
                    osdf: Some(aom_highbd_obmc_sad8x8_c),
                    ovf: Some(aom_highbd_8_obmc_variance8x8_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance8x8_c),
                };
                fn_ptr[BLOCK_8X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad8x16_c),
                    sdsf: Some(aom_highbd_sad_skip_8x16_c),
                    sdaf: Some(aom_highbd_sad8x16_avg_c),
                    vf: vf[BLOCK_8X16 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance8x16_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance8x16_c),
                    sdx4df: Some(aom_highbd_sad8x16x4d_c),
                    sdx3df: Some(aom_highbd_sad8x16x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_8x16x4d_c),
                    msdf: Some(aom_highbd_masked_sad8x16_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance8x16_c),
                    osdf: Some(aom_highbd_obmc_sad8x16_c),
                    ovf: Some(aom_highbd_8_obmc_variance8x16_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance8x16_c),
                };
                fn_ptr[BLOCK_16X8 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad16x8_c),
                    sdsf: None,
                    sdaf: Some(aom_highbd_sad16x8_avg_c),
                    vf: vf[BLOCK_16X8 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance16x8_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance16x8_c),
                    sdx4df: Some(aom_highbd_sad16x8x4d_c),
                    sdx3df: Some(aom_highbd_sad16x8x3d_c),
                    sdsx4df: None,
                    msdf: Some(aom_highbd_masked_sad16x8_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance16x8_c),
                    osdf: Some(aom_highbd_obmc_sad16x8_c),
                    ovf: Some(aom_highbd_8_obmc_variance16x8_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance16x8_c),
                };
                fn_ptr[BLOCK_16X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad16x16_c),
                    sdsf: Some(aom_highbd_sad_skip_16x16_c),
                    sdaf: Some(aom_highbd_sad16x16_avg_c),
                    vf: vf[BLOCK_16X16 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance16x16_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance16x16_c),
                    sdx4df: Some(aom_highbd_sad16x16x4d_c),
                    sdx3df: Some(aom_highbd_sad16x16x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_16x16x4d_c),
                    msdf: Some(aom_highbd_masked_sad16x16_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance16x16_c),
                    osdf: Some(aom_highbd_obmc_sad16x16_c),
                    ovf: Some(aom_highbd_8_obmc_variance16x16_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance16x16_c),
                };
                fn_ptr[BLOCK_16X32 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad16x32_c),
                    sdsf: Some(aom_highbd_sad_skip_16x32_c),
                    sdaf: Some(aom_highbd_sad16x32_avg_c),
                    vf: vf[BLOCK_16X32 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance16x32_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance16x32_c),
                    sdx4df: Some(aom_highbd_sad16x32x4d_c),
                    sdx3df: Some(aom_highbd_sad16x32x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_16x32x4d_c),
                    msdf: Some(aom_highbd_masked_sad16x32_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance16x32_c),
                    osdf: Some(aom_highbd_obmc_sad16x32_c),
                    ovf: Some(aom_highbd_8_obmc_variance16x32_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance16x32_c),
                };
                fn_ptr[BLOCK_32X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad32x16_c),
                    sdsf: Some(aom_highbd_sad_skip_32x16_c),
                    sdaf: Some(aom_highbd_sad32x16_avg_c),
                    vf: vf[BLOCK_32X16 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance32x16_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance32x16_c),
                    sdx4df: Some(aom_highbd_sad32x16x4d_c),
                    sdx3df: Some(aom_highbd_sad32x16x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_32x16x4d_c),
                    msdf: Some(aom_highbd_masked_sad32x16_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance32x16_c),
                    osdf: Some(aom_highbd_obmc_sad32x16_c),
                    ovf: Some(aom_highbd_8_obmc_variance32x16_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance32x16_c),
                };
                fn_ptr[BLOCK_32X32 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad32x32_c),
                    sdsf: Some(aom_highbd_sad_skip_32x32_c),
                    sdaf: Some(aom_highbd_sad32x32_avg_c),
                    vf: vf[BLOCK_32X32 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance32x32_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance32x32_c),
                    sdx4df: Some(aom_highbd_sad32x32x4d_c),
                    sdx3df: Some(aom_highbd_sad32x32x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_32x32x4d_c),
                    msdf: Some(aom_highbd_masked_sad32x32_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance32x32_c),
                    osdf: Some(aom_highbd_obmc_sad32x32_c),
                    ovf: Some(aom_highbd_8_obmc_variance32x32_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance32x32_c),
                };
                fn_ptr[BLOCK_32X64 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad32x64_c),
                    sdsf: Some(aom_highbd_sad_skip_32x64_c),
                    sdaf: Some(aom_highbd_sad32x64_avg_c),
                    vf: vf[BLOCK_32X64 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance32x64_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance32x64_c),
                    sdx4df: Some(aom_highbd_sad32x64x4d_c),
                    sdx3df: Some(aom_highbd_sad32x64x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_32x64x4d_c),
                    msdf: Some(aom_highbd_masked_sad32x64_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance32x64_c),
                    osdf: Some(aom_highbd_obmc_sad32x64_c),
                    ovf: Some(aom_highbd_8_obmc_variance32x64_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance32x64_c),
                };
                fn_ptr[BLOCK_64X32 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad64x32_c),
                    sdsf: Some(aom_highbd_sad_skip_64x32_c),
                    sdaf: Some(aom_highbd_sad64x32_avg_c),
                    vf: vf[BLOCK_64X32 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance64x32_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance64x32_c),
                    sdx4df: Some(aom_highbd_sad64x32x4d_c),
                    sdx3df: Some(aom_highbd_sad64x32x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_64x32x4d_c),
                    msdf: Some(aom_highbd_masked_sad64x32_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance64x32_c),
                    osdf: Some(aom_highbd_obmc_sad64x32_c),
                    ovf: Some(aom_highbd_8_obmc_variance64x32_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance64x32_c),
                };
                fn_ptr[BLOCK_64X64 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad64x64_c),
                    sdsf: Some(aom_highbd_sad_skip_64x64_c),
                    sdaf: Some(aom_highbd_sad64x64_avg_c),
                    vf: vf[BLOCK_64X64 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance64x64_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance64x64_c),
                    sdx4df: Some(aom_highbd_sad64x64x4d_c),
                    sdx3df: Some(aom_highbd_sad64x64x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_64x64x4d_c),
                    msdf: Some(aom_highbd_masked_sad64x64_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance64x64_c),
                    osdf: Some(aom_highbd_obmc_sad64x64_c),
                    ovf: Some(aom_highbd_8_obmc_variance64x64_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance64x64_c),
                };
                fn_ptr[BLOCK_64X128 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad64x128_c),
                    sdsf: Some(aom_highbd_sad_skip_64x128_c),
                    sdaf: Some(aom_highbd_sad64x128_avg_c),
                    vf: vf[BLOCK_64X128 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance64x128_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance64x128_c),
                    sdx4df: Some(aom_highbd_sad64x128x4d_c),
                    sdx3df: Some(aom_highbd_sad64x128x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_64x128x4d_c),
                    msdf: Some(aom_highbd_masked_sad64x128_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance64x128_c),
                    osdf: Some(aom_highbd_obmc_sad64x128_c),
                    ovf: Some(aom_highbd_8_obmc_variance64x128_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance64x128_c),
                };
                fn_ptr[BLOCK_128X64 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad128x64_c),
                    sdsf: Some(aom_highbd_sad_skip_128x64_c),
                    sdaf: Some(aom_highbd_sad128x64_avg_c),
                    vf: vf[BLOCK_128X64 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance128x64_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance128x64_c),
                    sdx4df: Some(aom_highbd_sad128x64x4d_c),
                    sdx3df: Some(aom_highbd_sad128x64x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_128x64x4d_c),
                    msdf: Some(aom_highbd_masked_sad128x64_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance128x64_c),
                    osdf: Some(aom_highbd_obmc_sad128x64_c),
                    ovf: Some(aom_highbd_8_obmc_variance128x64_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance128x64_c),
                };
                fn_ptr[BLOCK_128X128 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad128x128_c),
                    sdsf: Some(aom_highbd_sad_skip_128x128_c),
                    sdaf: Some(aom_highbd_sad128x128_avg_c),
                    vf: vf[BLOCK_128X128 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance128x128_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance128x128_c),
                    sdx4df: Some(aom_highbd_sad128x128x4d_c),
                    sdx3df: Some(aom_highbd_sad128x128x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_128x128x4d_c),
                    msdf: Some(aom_highbd_masked_sad128x128_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance128x128_c),
                    osdf: Some(aom_highbd_obmc_sad128x128_c),
                    ovf: Some(aom_highbd_8_obmc_variance128x128_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance128x128_c),
                };
                fn_ptr[BLOCK_4X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad4x16_c),
                    sdsf: Some(aom_highbd_sad_skip_4x16_c),
                    sdaf: None,
                    vf: vf[BLOCK_4X16 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance4x16_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance4x16_c),
                    sdx4df: Some(aom_highbd_sad4x16x4d_c),
                    sdx3df: Some(aom_highbd_sad4x16x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_4x16x4d_c),
                    msdf: Some(aom_highbd_masked_sad4x16_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance4x16_c),
                    osdf: Some(aom_highbd_obmc_sad4x16_c),
                    ovf: Some(aom_highbd_8_obmc_variance4x16_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance4x16_c),
                };
                fn_ptr[BLOCK_16X4 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad16x4_c),
                    sdsf: None,
                    sdaf: None,
                    vf: vf[BLOCK_16X4 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance16x4_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance16x4_c),
                    sdx4df: Some(aom_highbd_sad16x4x4d_c),
                    sdx3df: Some(aom_highbd_sad16x4x3d_c),
                    sdsx4df: None,
                    msdf: Some(aom_highbd_masked_sad16x4_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance16x4_c),
                    osdf: Some(aom_highbd_obmc_sad16x4_c),
                    ovf: Some(aom_highbd_8_obmc_variance16x4_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance16x4_c),
                };
                fn_ptr[BLOCK_8X32 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad8x32_c),
                    sdsf: Some(aom_highbd_sad_skip_8x32_c),
                    sdaf: Some(aom_highbd_sad8x32_avg_c),
                    vf: vf[BLOCK_8X32 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance8x32_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance8x32_c),
                    sdx4df: Some(aom_highbd_sad8x32x4d_c),
                    sdx3df: Some(aom_highbd_sad8x32x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_8x32x4d_c),
                    msdf: Some(aom_highbd_masked_sad8x32_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance8x32_c),
                    osdf: Some(aom_highbd_obmc_sad8x32_c),
                    ovf: Some(aom_highbd_8_obmc_variance8x32_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance8x32_c),
                };
                fn_ptr[BLOCK_32X8 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad32x8_c),
                    sdsf: None,
                    sdaf: Some(aom_highbd_sad32x8_avg_c),
                    vf: vf[BLOCK_32X8 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance32x8_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance32x8_c),
                    sdx4df: Some(aom_highbd_sad32x8x4d_c),
                    sdx3df: Some(aom_highbd_sad32x8x3d_c),
                    sdsx4df: None,
                    msdf: Some(aom_highbd_masked_sad32x8_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance32x8_c),
                    osdf: Some(aom_highbd_obmc_sad32x8_c),
                    ovf: Some(aom_highbd_8_obmc_variance32x8_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance32x8_c),
                };
                fn_ptr[BLOCK_16X64 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad16x64_c),
                    sdsf: Some(aom_highbd_sad_skip_16x64_c),
                    sdaf: Some(aom_highbd_sad16x64_avg_c),
                    vf: vf[BLOCK_16X64 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance16x64_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance16x64_c),
                    sdx4df: Some(aom_highbd_sad16x64x4d_c),
                    sdx3df: Some(aom_highbd_sad16x64x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_16x64x4d_c),
                    msdf: Some(aom_highbd_masked_sad16x64_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance16x64_c),
                    osdf: Some(aom_highbd_obmc_sad16x64_c),
                    ovf: Some(aom_highbd_8_obmc_variance16x64_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance16x64_c),
                };
                fn_ptr[BLOCK_64X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(aom_highbd_sad64x16_c),
                    sdsf: Some(aom_highbd_sad_skip_64x16_c),
                    sdaf: Some(aom_highbd_sad64x16_avg_c),
                    vf: vf[BLOCK_64X16 as usize],
                    svf: Some(aom_highbd_8_sub_pixel_variance64x16_c),
                    svaf: Some(aom_highbd_8_sub_pixel_avg_variance64x16_c),
                    sdx4df: Some(aom_highbd_sad64x16x4d_c),
                    sdx3df: Some(aom_highbd_sad64x16x3d_c),
                    sdsx4df: Some(aom_highbd_sad_skip_64x16x4d_c),
                    msdf: Some(aom_highbd_masked_sad64x16_c),
                    msvf: Some(aom_highbd_8_masked_sub_pixel_variance64x16_c),
                    osdf: Some(aom_highbd_obmc_sad64x16_c),
                    ovf: Some(aom_highbd_8_obmc_variance64x16_c),
                    osvf: Some(aom_highbd_8_obmc_sub_pixel_variance64x16_c),
                };
            }
            10 => {
                fn_ptr[BLOCK_4X4 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad4x4_bits10),
                    sdsf: None,
                    sdaf: None,
                    vf: vf[BLOCK_4X4 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance4x4_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance4x4_c),
                    sdx4df: Some(super::aom_highbd_sad4x4x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad4x4x3d_bits10),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad4x4_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance4x4_c),
                    osdf: Some(super::aom_highbd_obmc_sad4x4_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance4x4_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance4x4_c),
                };
                fn_ptr[BLOCK_4X8 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad4x8_bits10),
                    sdsf: None,
                    sdaf: None,
                    vf: vf[BLOCK_4X8 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance4x8_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance4x8_c),
                    sdx4df: Some(super::aom_highbd_sad4x8x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad4x8x3d_bits10),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad4x8_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance4x8_c),
                    osdf: Some(super::aom_highbd_obmc_sad4x8_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance4x8_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance4x8_c),
                };
                fn_ptr[BLOCK_8X4 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad8x4_bits10),
                    sdsf: None,
                    sdaf: None,
                    vf: vf[BLOCK_8X4 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance8x4_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance8x4_c),
                    sdx4df: Some(super::aom_highbd_sad8x4x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad8x4x3d_bits10),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad8x4_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance8x4_c),
                    osdf: Some(super::aom_highbd_obmc_sad8x4_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance8x4_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance8x4_c),
                };
                fn_ptr[BLOCK_8X8 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad8x8_bits10),
                    sdsf: None,
                    sdaf: Some(super::aom_highbd_sad8x8_avg_bits10),
                    vf: vf[BLOCK_8X8 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance8x8_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance8x8_c),
                    sdx4df: Some(super::aom_highbd_sad8x8x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad8x8x3d_bits10),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad8x8_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance8x8_c),
                    osdf: Some(super::aom_highbd_obmc_sad8x8_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance8x8_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance8x8_c),
                };
                fn_ptr[BLOCK_8X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad8x16_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_8x16_bits10),
                    sdaf: Some(super::aom_highbd_sad8x16_avg_bits10),
                    vf: vf[BLOCK_8X16 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance8x16_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance8x16_c),
                    sdx4df: Some(super::aom_highbd_sad8x16x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad8x16x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_8x16x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad8x16_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance8x16_c),
                    osdf: Some(super::aom_highbd_obmc_sad8x16_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance8x16_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance8x16_c),
                };
                fn_ptr[BLOCK_16X8 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad16x8_bits10),
                    sdsf: None,
                    sdaf: Some(super::aom_highbd_sad16x8_avg_bits10),
                    vf: vf[BLOCK_16X8 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance16x8_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance16x8_c),
                    sdx4df: Some(super::aom_highbd_sad16x8x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad16x8x3d_bits10),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad16x8_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance16x8_c),
                    osdf: Some(super::aom_highbd_obmc_sad16x8_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance16x8_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance16x8_c),
                };
                fn_ptr[BLOCK_16X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad16x16_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_16x16_bits10),
                    sdaf: Some(super::aom_highbd_sad16x16_avg_bits10),
                    vf: vf[BLOCK_16X16 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance16x16_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance16x16_c),
                    sdx4df: Some(super::aom_highbd_sad16x16x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad16x16x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_16x16x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad16x16_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance16x16_c),
                    osdf: Some(super::aom_highbd_obmc_sad16x16_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance16x16_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance16x16_c),
                };
                fn_ptr[BLOCK_16X32 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad16x32_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_16x32_bits10),
                    sdaf: Some(super::aom_highbd_sad16x32_avg_bits10),
                    vf: vf[BLOCK_16X32 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance16x32_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance16x32_c),
                    sdx4df: Some(super::aom_highbd_sad16x32x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad16x32x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_16x32x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad16x32_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance16x32_c),
                    osdf: Some(super::aom_highbd_obmc_sad16x32_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance16x32_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance16x32_c),
                };
                fn_ptr[BLOCK_32X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad32x16_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_32x16_bits10),
                    sdaf: Some(super::aom_highbd_sad32x16_avg_bits10),
                    vf: vf[BLOCK_32X16 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance32x16_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance32x16_c),
                    sdx4df: Some(super::aom_highbd_sad32x16x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad32x16x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_32x16x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad32x16_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance32x16_c),
                    osdf: Some(super::aom_highbd_obmc_sad32x16_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance32x16_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance32x16_c),
                };
                fn_ptr[BLOCK_32X32 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad32x32_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_32x32_bits10),
                    sdaf: Some(super::aom_highbd_sad32x32_avg_bits10),
                    vf: vf[BLOCK_32X32 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance32x32_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance32x32_c),
                    sdx4df: Some(super::aom_highbd_sad32x32x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad32x32x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_32x32x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad32x32_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance32x32_c),
                    osdf: Some(super::aom_highbd_obmc_sad32x32_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance32x32_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance32x32_c),
                };
                fn_ptr[BLOCK_32X64 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad32x64_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_32x64_bits10),
                    sdaf: Some(super::aom_highbd_sad32x64_avg_bits10),
                    vf: vf[BLOCK_32X64 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance32x64_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance32x64_c),
                    sdx4df: Some(super::aom_highbd_sad32x64x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad32x64x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_32x64x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad32x64_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance32x64_c),
                    osdf: Some(super::aom_highbd_obmc_sad32x64_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance32x64_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance32x64_c),
                };
                fn_ptr[BLOCK_64X32 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad64x32_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_64x32_bits10),
                    sdaf: Some(super::aom_highbd_sad64x32_avg_bits10),
                    vf: vf[BLOCK_64X32 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance64x32_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance64x32_c),
                    sdx4df: Some(super::aom_highbd_sad64x32x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad64x32x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_64x32x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad64x32_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance64x32_c),
                    osdf: Some(super::aom_highbd_obmc_sad64x32_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance64x32_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance64x32_c),
                };
                fn_ptr[BLOCK_64X64 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad64x64_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_64x64_bits10),
                    sdaf: Some(super::aom_highbd_sad64x64_avg_bits10),
                    vf: vf[BLOCK_64X64 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance64x64_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance64x64_c),
                    sdx4df: Some(super::aom_highbd_sad64x64x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad64x64x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_64x64x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad64x64_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance64x64_c),
                    osdf: Some(super::aom_highbd_obmc_sad64x64_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance64x64_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance64x64_c),
                };
                fn_ptr[BLOCK_64X128 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad64x128_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_64x128_bits10),
                    sdaf: Some(super::aom_highbd_sad64x128_avg_bits10),
                    vf: vf[BLOCK_64X128 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance64x128_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance64x128_c),
                    sdx4df: Some(super::aom_highbd_sad64x128x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad64x128x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_64x128x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad64x128_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance64x128_c),
                    osdf: Some(super::aom_highbd_obmc_sad64x128_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance64x128_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance64x128_c),
                };
                fn_ptr[BLOCK_128X64 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad128x64_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_128x64_bits10),
                    sdaf: Some(super::aom_highbd_sad128x64_avg_bits10),
                    vf: vf[BLOCK_128X64 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance128x64_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance128x64_c),
                    sdx4df: Some(super::aom_highbd_sad128x64x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad128x64x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_128x64x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad128x64_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance128x64_c),
                    osdf: Some(super::aom_highbd_obmc_sad128x64_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance128x64_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance128x64_c),
                };
                fn_ptr[BLOCK_128X128 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad128x128_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_128x128_bits10),
                    sdaf: Some(super::aom_highbd_sad128x128_avg_bits10),
                    vf: vf[BLOCK_128X128 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance128x128_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance128x128_c),
                    sdx4df: Some(super::aom_highbd_sad128x128x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad128x128x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_128x128x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad128x128_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance128x128_c),
                    osdf: Some(super::aom_highbd_obmc_sad128x128_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance128x128_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance128x128_c),
                };
                fn_ptr[BLOCK_4X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad4x16_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_4x16_bits10),
                    sdaf: None,
                    vf: vf[BLOCK_4X16 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance4x16_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance4x16_c),
                    sdx4df: Some(super::aom_highbd_sad4x16x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad4x16x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_4x16x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad4x16_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance4x16_c),
                    osdf: Some(super::aom_highbd_obmc_sad4x16_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance4x16_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance4x16_c),
                };
                fn_ptr[BLOCK_16X4 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad16x4_bits10),
                    sdsf: None,
                    sdaf: None,
                    vf: vf[BLOCK_16X4 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance16x4_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance16x4_c),
                    sdx4df: Some(super::aom_highbd_sad16x4x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad16x4x3d_bits10),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad16x4_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance16x4_c),
                    osdf: Some(super::aom_highbd_obmc_sad16x4_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance16x4_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance16x4_c),
                };
                fn_ptr[BLOCK_8X32 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad8x32_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_8x32_bits10),
                    sdaf: Some(super::aom_highbd_sad8x32_avg_bits10),
                    vf: vf[BLOCK_8X32 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance8x32_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance8x32_c),
                    sdx4df: Some(super::aom_highbd_sad8x32x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad8x32x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_8x32x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad8x32_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance8x32_c),
                    osdf: Some(super::aom_highbd_obmc_sad8x32_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance8x32_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance8x32_c),
                };
                fn_ptr[BLOCK_32X8 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad32x8_bits10),
                    sdsf: None,
                    sdaf: Some(super::aom_highbd_sad32x8_avg_bits10),
                    vf: vf[BLOCK_32X8 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance32x8_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance32x8_c),
                    sdx4df: Some(super::aom_highbd_sad32x8x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad32x8x3d_bits10),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad32x8_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance32x8_c),
                    osdf: Some(super::aom_highbd_obmc_sad32x8_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance32x8_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance32x8_c),
                };
                fn_ptr[BLOCK_16X64 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad16x64_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_16x64_bits10),
                    sdaf: Some(super::aom_highbd_sad16x64_avg_bits10),
                    vf: vf[BLOCK_16X64 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance16x64_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance16x64_c),
                    sdx4df: Some(super::aom_highbd_sad16x64x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad16x64x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_16x64x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad16x64_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance16x64_c),
                    osdf: Some(super::aom_highbd_obmc_sad16x64_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance16x64_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance16x64_c),
                };
                fn_ptr[BLOCK_64X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad64x16_bits10),
                    sdsf: Some(super::aom_highbd_sad_skip_64x16_bits10),
                    sdaf: Some(super::aom_highbd_sad64x16_avg_bits10),
                    vf: vf[BLOCK_64X16 as usize],
                    svf: Some(aom_highbd_10_sub_pixel_variance64x16_c),
                    svaf: Some(aom_highbd_10_sub_pixel_avg_variance64x16_c),
                    sdx4df: Some(super::aom_highbd_sad64x16x4d_bits10),
                    sdx3df: Some(super::aom_highbd_sad64x16x3d_bits10),
                    sdsx4df: Some(super::aom_highbd_sad_skip_64x16x4d_bits10),
                    msdf: Some(super::aom_highbd_masked_sad64x16_bits10),
                    msvf: Some(aom_highbd_10_masked_sub_pixel_variance64x16_c),
                    osdf: Some(super::aom_highbd_obmc_sad64x16_bits10),
                    ovf: Some(aom_highbd_10_obmc_variance64x16_c),
                    osvf: Some(aom_highbd_10_obmc_sub_pixel_variance64x16_c),
                };
            }
            12 => {
                fn_ptr[BLOCK_4X4 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad4x4_bits12),
                    sdsf: None,
                    sdaf: None,
                    vf: vf[BLOCK_4X4 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance4x4_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance4x4_c),
                    sdx4df: Some(super::aom_highbd_sad4x4x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad4x4x3d_bits12),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad4x4_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance4x4_c),
                    osdf: Some(super::aom_highbd_obmc_sad4x4_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance4x4_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance4x4_c),
                };
                fn_ptr[BLOCK_4X8 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad4x8_bits12),
                    sdsf: None,
                    sdaf: None,
                    vf: vf[BLOCK_4X8 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance4x8_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance4x8_c),
                    sdx4df: Some(super::aom_highbd_sad4x8x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad4x8x3d_bits12),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad4x8_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance4x8_c),
                    osdf: Some(super::aom_highbd_obmc_sad4x8_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance4x8_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance4x8_c),
                };
                fn_ptr[BLOCK_8X4 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad8x4_bits12),
                    sdsf: None,
                    sdaf: None,
                    vf: vf[BLOCK_8X4 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance8x4_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance8x4_c),
                    sdx4df: Some(super::aom_highbd_sad8x4x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad8x4x3d_bits12),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad8x4_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance8x4_c),
                    osdf: Some(super::aom_highbd_obmc_sad8x4_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance8x4_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance8x4_c),
                };
                fn_ptr[BLOCK_8X8 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad8x8_bits12),
                    sdsf: None,
                    sdaf: Some(super::aom_highbd_sad8x8_avg_bits12),
                    vf: vf[BLOCK_8X8 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance8x8_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance8x8_c),
                    sdx4df: Some(super::aom_highbd_sad8x8x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad8x8x3d_bits12),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad8x8_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance8x8_c),
                    osdf: Some(super::aom_highbd_obmc_sad8x8_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance8x8_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance8x8_c),
                };
                fn_ptr[BLOCK_8X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad8x16_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_8x16_bits12),
                    sdaf: Some(super::aom_highbd_sad8x16_avg_bits12),
                    vf: vf[BLOCK_8X16 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance8x16_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance8x16_c),
                    sdx4df: Some(super::aom_highbd_sad8x16x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad8x16x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_8x16x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad8x16_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance8x16_c),
                    osdf: Some(super::aom_highbd_obmc_sad8x16_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance8x16_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance8x16_c),
                };
                fn_ptr[BLOCK_16X8 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad16x8_bits12),
                    sdsf: None,
                    sdaf: Some(super::aom_highbd_sad16x8_avg_bits12),
                    vf: vf[BLOCK_16X8 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance16x8_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance16x8_c),
                    sdx4df: Some(super::aom_highbd_sad16x8x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad16x8x3d_bits12),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad16x8_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance16x8_c),
                    osdf: Some(super::aom_highbd_obmc_sad16x8_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance16x8_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance16x8_c),
                };
                fn_ptr[BLOCK_16X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad16x16_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_16x16_bits12),
                    sdaf: Some(super::aom_highbd_sad16x16_avg_bits12),
                    vf: vf[BLOCK_16X16 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance16x16_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance16x16_c),
                    sdx4df: Some(super::aom_highbd_sad16x16x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad16x16x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_16x16x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad16x16_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance16x16_c),
                    osdf: Some(super::aom_highbd_obmc_sad16x16_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance16x16_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance16x16_c),
                };
                fn_ptr[BLOCK_16X32 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad16x32_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_16x32_bits12),
                    sdaf: Some(super::aom_highbd_sad16x32_avg_bits12),
                    vf: vf[BLOCK_16X32 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance16x32_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance16x32_c),
                    sdx4df: Some(super::aom_highbd_sad16x32x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad16x32x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_16x32x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad16x32_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance16x32_c),
                    osdf: Some(super::aom_highbd_obmc_sad16x32_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance16x32_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance16x32_c),
                };
                fn_ptr[BLOCK_32X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad32x16_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_32x16_bits12),
                    sdaf: Some(super::aom_highbd_sad32x16_avg_bits12),
                    vf: vf[BLOCK_32X16 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance32x16_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance32x16_c),
                    sdx4df: Some(super::aom_highbd_sad32x16x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad32x16x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_32x16x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad32x16_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance32x16_c),
                    osdf: Some(super::aom_highbd_obmc_sad32x16_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance32x16_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance32x16_c),
                };
                fn_ptr[BLOCK_32X32 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad32x32_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_32x32_bits12),
                    sdaf: Some(super::aom_highbd_sad32x32_avg_bits12),
                    vf: vf[BLOCK_32X32 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance32x32_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance32x32_c),
                    sdx4df: Some(super::aom_highbd_sad32x32x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad32x32x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_32x32x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad32x32_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance32x32_c),
                    osdf: Some(super::aom_highbd_obmc_sad32x32_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance32x32_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance32x32_c),
                };
                fn_ptr[BLOCK_32X64 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad32x64_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_32x64_bits12),
                    sdaf: Some(super::aom_highbd_sad32x64_avg_bits12),
                    vf: vf[BLOCK_32X64 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance32x64_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance32x64_c),
                    sdx4df: Some(super::aom_highbd_sad32x64x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad32x64x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_32x64x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad32x64_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance32x64_c),
                    osdf: Some(super::aom_highbd_obmc_sad32x64_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance32x64_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance32x64_c),
                };
                fn_ptr[BLOCK_64X32 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad64x32_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_64x32_bits12),
                    sdaf: Some(super::aom_highbd_sad64x32_avg_bits12),
                    vf: vf[BLOCK_64X32 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance64x32_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance64x32_c),
                    sdx4df: Some(super::aom_highbd_sad64x32x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad64x32x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_64x32x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad64x32_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance64x32_c),
                    osdf: Some(super::aom_highbd_obmc_sad64x32_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance64x32_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance64x32_c),
                };
                fn_ptr[BLOCK_64X64 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad64x64_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_64x64_bits12),
                    sdaf: Some(super::aom_highbd_sad64x64_avg_bits12),
                    vf: vf[BLOCK_64X64 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance64x64_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance64x64_c),
                    sdx4df: Some(super::aom_highbd_sad64x64x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad64x64x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_64x64x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad64x64_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance64x64_c),
                    osdf: Some(super::aom_highbd_obmc_sad64x64_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance64x64_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance64x64_c),
                };
                fn_ptr[BLOCK_64X128 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad64x128_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_64x128_bits12),
                    sdaf: Some(super::aom_highbd_sad64x128_avg_bits12),
                    vf: vf[BLOCK_64X128 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance64x128_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance64x128_c),
                    sdx4df: Some(super::aom_highbd_sad64x128x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad64x128x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_64x128x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad64x128_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance64x128_c),
                    osdf: Some(super::aom_highbd_obmc_sad64x128_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance64x128_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance64x128_c),
                };
                fn_ptr[BLOCK_128X64 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad128x64_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_128x64_bits12),
                    sdaf: Some(super::aom_highbd_sad128x64_avg_bits12),
                    vf: vf[BLOCK_128X64 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance128x64_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance128x64_c),
                    sdx4df: Some(super::aom_highbd_sad128x64x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad128x64x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_128x64x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad128x64_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance128x64_c),
                    osdf: Some(super::aom_highbd_obmc_sad128x64_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance128x64_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance128x64_c),
                };
                fn_ptr[BLOCK_128X128 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad128x128_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_128x128_bits12),
                    sdaf: Some(super::aom_highbd_sad128x128_avg_bits12),
                    vf: vf[BLOCK_128X128 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance128x128_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance128x128_c),
                    sdx4df: Some(super::aom_highbd_sad128x128x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad128x128x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_128x128x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad128x128_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance128x128_c),
                    osdf: Some(super::aom_highbd_obmc_sad128x128_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance128x128_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance128x128_c),
                };
                fn_ptr[BLOCK_4X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad4x16_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_4x16_bits12),
                    sdaf: None,
                    vf: vf[BLOCK_4X16 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance4x16_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance4x16_c),
                    sdx4df: Some(super::aom_highbd_sad4x16x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad4x16x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_4x16x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad4x16_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance4x16_c),
                    osdf: Some(super::aom_highbd_obmc_sad4x16_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance4x16_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance4x16_c),
                };
                fn_ptr[BLOCK_16X4 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad16x4_bits12),
                    sdsf: None,
                    sdaf: None,
                    vf: vf[BLOCK_16X4 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance16x4_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance16x4_c),
                    sdx4df: Some(super::aom_highbd_sad16x4x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad16x4x3d_bits12),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad16x4_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance16x4_c),
                    osdf: Some(super::aom_highbd_obmc_sad16x4_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance16x4_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance16x4_c),
                };
                fn_ptr[BLOCK_8X32 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad8x32_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_8x32_bits12),
                    sdaf: Some(super::aom_highbd_sad8x32_avg_bits12),
                    vf: vf[BLOCK_8X32 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance8x32_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance8x32_c),
                    sdx4df: Some(super::aom_highbd_sad8x32x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad8x32x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_8x32x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad8x32_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance8x32_c),
                    osdf: Some(super::aom_highbd_obmc_sad8x32_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance8x32_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance8x32_c),
                };
                fn_ptr[BLOCK_32X8 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad32x8_bits12),
                    sdsf: None,
                    sdaf: Some(super::aom_highbd_sad32x8_avg_bits12),
                    vf: vf[BLOCK_32X8 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance32x8_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance32x8_c),
                    sdx4df: Some(super::aom_highbd_sad32x8x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad32x8x3d_bits12),
                    sdsx4df: None,
                    msdf: Some(super::aom_highbd_masked_sad32x8_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance32x8_c),
                    osdf: Some(super::aom_highbd_obmc_sad32x8_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance32x8_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance32x8_c),
                };
                fn_ptr[BLOCK_16X64 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad16x64_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_16x64_bits12),
                    sdaf: Some(super::aom_highbd_sad16x64_avg_bits12),
                    vf: vf[BLOCK_16X64 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance16x64_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance16x64_c),
                    sdx4df: Some(super::aom_highbd_sad16x64x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad16x64x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_16x64x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad16x64_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance16x64_c),
                    osdf: Some(super::aom_highbd_obmc_sad16x64_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance16x64_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance16x64_c),
                };
                fn_ptr[BLOCK_64X16 as usize] = aom_variance_fn_ptr_t {
                    sdf: Some(super::aom_highbd_sad64x16_bits12),
                    sdsf: Some(super::aom_highbd_sad_skip_64x16_bits12),
                    sdaf: Some(super::aom_highbd_sad64x16_avg_bits12),
                    vf: vf[BLOCK_64X16 as usize],
                    svf: Some(aom_highbd_12_sub_pixel_variance64x16_c),
                    svaf: Some(aom_highbd_12_sub_pixel_avg_variance64x16_c),
                    sdx4df: Some(super::aom_highbd_sad64x16x4d_bits12),
                    sdx3df: Some(super::aom_highbd_sad64x16x3d_bits12),
                    sdsx4df: Some(super::aom_highbd_sad_skip_64x16x4d_bits12),
                    msdf: Some(super::aom_highbd_masked_sad64x16_bits12),
                    msvf: Some(aom_highbd_12_masked_sub_pixel_variance64x16_c),
                    osdf: Some(super::aom_highbd_obmc_sad64x16_bits12),
                    ovf: Some(aom_highbd_12_obmc_variance64x16_c),
                    osvf: Some(aom_highbd_12_obmc_sub_pixel_variance64x16_c),
                };
            }
            _ => {
                c_assert!(
                    false,
                    c"0 && \"cm->seq_params->bit_depth should be AOM_BITS_8, \" \"AOM_BITS_10 or AOM_BITS_12\"",
                    c"upstream/aom/av1/encoder/encoder_utils.h",
                    811,
                    c"highbd_set_var_fns"
                );
            }
        }
    }

    // ---- Safe orchestration for encoder config, lifecycle, framing, and encode loops ----

    #[inline]
    pub(super) fn is_stat_gen_p(p: &super::EncParts<'_>) -> bool {
        let lap = *p.ppi.as_ref().expect("with_cpi_ppi").lap_enabled;
        is_stat_generation_stage(p.oxcf.pass, *p.compressor_stage, lap)
    }

    #[inline]
    pub(super) fn is_stat_cons_p(p: &super::EncParts<'_>) -> bool {
        let lap = *p.ppi.as_ref().expect("with_cpi_ppi").lap_enabled;
        is_stat_consumption_stage(p.oxcf.pass, *p.compressor_stage, lap, p.oxcf.mode)
    }

    #[inline]
    pub(super) fn has_no_stats_p(p: &super::EncParts<'_>) -> bool {
        let lap = *p.ppi.as_ref().expect("with_cpi_ppi").lap_enabled;
        has_no_stats_stage(p.oxcf.pass, *p.compressor_stage, lap, p.oxcf.mode)
    }

    #[inline]
    pub(super) fn is_one_pass_rt_p(p: &super::EncParts<'_>) -> bool {
        is_one_pass_rt_params(
            has_no_stats_p(p),
            p.oxcf.gf_cfg.lag_in_frames,
            p.oxcf.mode,
            p.svc.number_spatial_layers,
        )
    }

    #[inline]
    pub(super) fn is_intra_only_p(p: &super::EncParts<'_>) -> bool {
        let ft = p.current_frame.frame_type as u32;
        ft == KEY_FRAME as i32 as u32 || ft == INTRA_ONLY_FRAME as i32 as u32
    }

    #[inline]
    pub(super) fn is_sframe_p(p: &super::EncParts<'_>) -> bool {
        p.current_frame.frame_type as u32 == S_FRAME as i32 as u32
    }

    #[inline]
    pub(super) fn is_superres_scaled_p(p: &super::EncParts<'_>) -> bool {
        superres_scaled(*p.width, *p.superres_upscaled_width)
    }

    #[inline]
    pub(super) fn num_planes_p(p: &super::EncParts<'_>) -> i32 {
        let mono = p.ppi.as_ref().expect("with_cpi_ppi").seq_params.monochrome;
        if mono != 0 {
            1
        } else {
            MAX_MB_PLANE as i32
        }
    }

    #[inline]
    pub(super) fn allow_postencode_drop_p(p: &super::EncParts<'_>) -> bool {
        allow_postencode_drop_rtc(
            is_one_pass_rt_p(p),
            p.oxcf.rc_cfg.mode,
            p.oxcf.rc_cfg.drop_frames_water_mark,
            p.rc.rtc_external_ratectrl,
            is_intra_only_p(p),
            p.svc.spatial_layer_id,
        )
    }

    #[inline]
    pub(super) fn is_cdef_used_p(p: &super::EncParts<'_>) -> bool {
        let en = p.ppi.as_ref().expect("with_cpi_ppi").seq_params.enable_cdef;
        is_cdef_used(en, p.features.coded_lossless, p.tiles.large_scale)
    }

    #[inline]
    pub(super) fn is_restoration_used_p(p: &super::EncParts<'_>) -> bool {
        let en = p
            .ppi
            .as_ref()
            .expect("with_cpi_ppi")
            .seq_params
            .enable_restoration;
        is_restoration_used(en, p.features.all_lossless, p.tiles.large_scale)
    }

    #[inline]
    pub(super) fn use_rtc_ref_one_layer_p(p: &super::EncParts<'_>) -> bool {
        let q = p.ppi.as_ref().expect("with_cpi_ppi");
        use_rtc_reference_structure_one_layer(
            is_one_pass_rt_p(p),
            *q.number_spatial_layers,
            *q.number_temporal_layers,
            q.rtc_ref.set_ref_frame_config,
        )
    }

    pub(super) fn set_bitstream_level_tier(
        ppi: &mut super::PpiEnv<'_>,
        width: i32,
        height: i32,
        init_framerate: f64,
    ) {
        let ok = ppi.with_ppi(|q| {
            assign_bitstream_level_tier(
                q.seq_params,
                &q.level_params.target_seq_level_idx,
                width,
                height,
                init_framerate,
            )
            .is_ok()
        });
        if !ok {
            ppi.call(super::PpiCall::InternalError(
                AOM_CODEC_UNSUP_BITSTREAM,
                b"AV1 does not support this combination of profile, level, and tier.\0",
            ));
        }
    }

    pub(super) fn init_seq_coding_tools(
        ppi: &mut super::PpiEnv<'_>,
        oxcf: &AV1EncoderConfig,
        disable_frame_id_numbers: bool,
    ) {
        let (max_w, max_h) = ppi.with_ppi(|q| {
            configure_seq_coding_tools(q.seq_params, oxcf, disable_frame_id_numbers);
            (q.seq_params.max_frame_width, q.seq_params.max_frame_height)
        });
        set_bitstream_level_tier(ppi, max_w, max_h, oxcf.input_cfg.init_framerate);
        ppi.with_ppi(|q| {
            set_svc_seq_params(
                q.seq_params,
                *q.number_spatial_layers,
                *q.number_temporal_layers,
            );
        });
    }

    pub(super) fn apply_seq_timing_mode(ppi: &mut super::PpiEnv<'_>, mode: SeqTimingInitMode) {
        match mode {
            SeqTimingInitMode::DecoderModel => {
                ppi.with_ppi(|q| *q.buffer_removal_time_present = true);
                ppi.call(super::PpiCall::InitDecModelTiming);
            }
            SeqTimingInitMode::ResourceAvailability => {
                ppi.call(super::PpiCall::InitResourceAvailTiming);
            }
            SeqTimingInitMode::DefaultDisplayDelay => {}
        }
    }

    pub(super) fn highbd_set_var_fns_ppi(ppi: &mut super::PpiEnv<'_>) {
        let hbd_bd = ppi.with_ppi(|q| {
            (q.seq_params.use_highbitdepth != 0).then_some(q.seq_params.bit_depth as u32)
        });
        if let Some(bd) = hbd_bd {
            let vf = super::load_highbd_vf_table(bd);
            ppi.with_ppi(|q| init_highbd_var_fns(q.fn_ptr, bd, &vf));
        }
    }

    pub(super) fn change_config_seq(
        ppi: &mut super::PpiEnv<'_>,
        oxcf: &AV1EncoderConfig,
        is_sb_size_changed: Option<&mut bool>,
    ) {
        let tm = ppi.with_ppi(|q| configure_seq_color_and_timing(q.seq_params, oxcf, false));
        apply_seq_timing_mode(ppi, tm);
        ppi.call(super::PpiCall::UpdateFgSeq(oxcf));
        let (sb_before, locked) =
            ppi.with_ppi(|q| (q.seq_params.sb_size as i32, *q.seq_params_locked));
        if locked == 0 {
            ppi.call(super::PpiCall::SelectAndSetSbSize(oxcf));
            ppi.with_ppi(|q| configure_seq_tiers(q.seq_params, oxcf.tier_mask));
        }
        let sb_after = ppi.with_ppi(|q| q.seq_params.sb_size as i32);
        if let Some(changed) = is_sb_size_changed {
            if sb_before != sb_after {
                *changed = true;
            }
        }
        if locked == 0 {
            let disable_fid = ppi.with_ppi(|q| {
                q.seq_params.operating_points_cnt_minus_1 = operating_points_cnt_minus_1(
                    *q.number_spatial_layers,
                    *q.number_temporal_layers,
                );
                *q.use_svc != 0 || q.rtc_ref.set_ref_frame_config != 0
            });
            init_seq_coding_tools(ppi, oxcf, disable_fid);
        }
        ppi.with_ppi(|q| {
            q.seq_params.timing_info_present &=
                i32::from(q.seq_params.reduced_still_picture_hdr == 0);
        });
        highbd_set_var_fns_ppi(ppi);
        ppi.call(super::PpiCall::SetPrimaryRcBufSizes(oxcf));
    }

    pub(super) fn init_config_sequence(ppi: &mut super::PpiEnv<'_>, oxcf: &AV1EncoderConfig) {
        let tm = ppi.with_ppi(|q| {
            *q.use_svc = 0;
            *q.number_spatial_layers = 1;
            *q.number_temporal_layers = 1;
            configure_seq_color_and_timing(q.seq_params, oxcf, true)
        });
        apply_seq_timing_mode(ppi, tm);
        ppi.with_ppi(|q| {
            let (sx, sy) = derive_seq_subsampling(q.seq_params, oxcf);
            q.seq_params.subsampling_x = sx;
            q.seq_params.subsampling_y = sy;
        });
        change_config_seq(ppi, oxcf, None);
    }

    pub(super) fn create_primary_compressor_inner(
        ppi: &mut super::PpiEnv<'_>,
        num_lap_buffers: i32,
        oxcf: &AV1EncoderConfig,
    ) {
        let lap_enabled = num_lap_buffers > 0;
        ppi.with_ppi(|q| {
            *q.seq_params_locked = 0;
            *q.lap_enabled = i32::from(lap_enabled);
            *q.b_calculate_psnr = CONFIG_INTERNAL_STATS;
            *q.frames_left = oxcf.input_cfg.limit as i32;
            *q.num_fp_contexts = 1;
        });
        init_config_sequence(ppi, oxcf);
        ppi.call(super::PpiCall::PrimaryRcInit(oxcf));
        let scenecut = derive_scenecut_mode(lap_enabled, num_lap_buffers);
        let lowbd_vf = super::load_lowbd_vf_table();
        ppi.with_ppi(|q| {
            q.p_rc.enable_scenecut_detection = scenecut;
            init_lowbd_var_fns(q.fn_ptr, &lowbd_vf);
        });
        highbd_set_var_fns_ppi(ppi);
        let (num_cols, num_rows) = num_16x16_blocks(
            size_in_mi(oxcf.frm_dim_cfg.width),
            size_in_mi(oxcf.frm_dim_cfg.height),
        );
        ppi.call(super::PpiCall::AllocTplSbRdmult(
            (num_rows * num_cols) as usize,
        ));
    }

    pub(super) fn set_tile_info(env: &mut super::EncEnv<'_>) {
        env.call_cfg(super::CfgCall::GetTileLimits);
        env.with_cpi_ppi(|p| {
            let l2 = p.ppi.as_ref().expect("ppi").seq_params.mib_size_log2;
            let sb_cols = (p.mi_params.mi_cols + (1 << l2) - 1) >> l2;
            configure_tile_cols(
                p.tiles,
                &p.oxcf.tile_cfg,
                sb_cols,
                *p.superres_scale_denominator,
            );
        });
        env.call_cfg(super::CfgCall::CalcTileCols);
        env.with_cpi_ppi(|p| {
            let l2 = p.ppi.as_ref().expect("ppi").seq_params.mib_size_log2;
            let sb_rows = (p.mi_params.mi_rows + (1 << l2) - 1) >> l2;
            configure_tile_rows(p.tiles, &p.oxcf.tile_cfg, sb_rows);
        });
        env.call_cfg(super::CfgCall::CalcTileRows);
    }

    pub(super) fn update_frame_size(env: &mut super::EncEnv<'_>) {
        env.call_cfg(super::CfgCall::UpdateFrameSizePre);
        set_tile_info(env);
    }

    pub(super) fn realloc_segmentation_maps(env: &mut super::EncEnv<'_>) {
        let (max_c, max_r) = env.with_cpi(|p| {
            max_mi_dims(
                p.mi_params.mi_cols,
                p.mi_params.mi_rows,
                p.oxcf.frm_dim_cfg.forced_max_frame_width,
                p.oxcf.frm_dim_cfg.forced_max_frame_height,
            )
        });
        env.call_cfg(super::CfgCall::ReallocSegMaps(max_r, max_c));
    }

    /// Lets the SSIM factors grow with the frame. The original allocates them once, when the
    /// compressor is created, and writes past them afterwards.
    pub(super) fn grow_ssim_factors(env: &mut super::EncEnv<'_>) {
        let (need, have) = env.with_cpi(|p| {
            let (mc, mr) = max_mi_dims(
                p.mi_params.mi_cols,
                p.mi_params.mi_rows,
                p.oxcf.frm_dim_cfg.forced_max_frame_width,
                p.oxcf.frm_dim_cfg.forced_max_frame_height,
            );
            let (nc, nr) = num_16x16_blocks(mc, mr);
            ((nr * nc) as usize, *p.ssim_rdmult_alloc_len)
        });
        if need > have {
            env.call_cfg(super::CfgCall::AllocSsimFactors(need));
        }
    }

    pub(super) fn config_target_level(
        env: &mut super::EncEnv<'_>,
        target_level: AV1_LEVEL,
        tier: i32,
    ) {
        let (br, mt, mtc, mcr, dur) = env.query_target_level_limits(target_level, tier);
        env.with_cpi_ppi_mut(|p, ppi| {
            if let Some(bl) = apply_target_level_limits(
                &mut p.oxcf.rc_cfg,
                &mut p.oxcf.tile_cfg,
                br,
                mt,
                mtc,
                mcr,
                dur,
            ) {
                ppi.expect("ppi").twopass_bits_left(bl);
            }
        });
    }

    pub(super) fn change_config(
        env: &mut super::EncEnv<'_>,
        oxcf: &AV1EncoderConfig,
        is_sb_size_changed: bool,
    ) {
        let lap_lag = env.with_cpi_ppi(|p| {
            let lap = p.ppi.as_ref().expect("ppi");
            if *lap.lap_enabled != 0 && *p.compressor_stage as i32 == LAP_STAGE as i32 {
                p.oxcf.gf_cfg.lag_in_frames
            } else {
                -1
            }
        });
        env.with_cpi(|p| *p.oxcf = *oxcf);
        env.call_cfg(super::CfgCall::UpdateFg(oxcf));
        let (target_lvl0, tier0) = env.with_cpi_ppi_mut(|p, ppi| {
            *p.superres_mode =
                if oxcf.superres_cfg.superres_mode as u32 == AOM_SUPERRES_AUTO as i32 as u32 {
                    AOM_SUPERRES_NONE
                } else {
                    oxcf.superres_cfg.superres_mode
                };
            let q = ppi.expect("ppi");
            q.level_params.target_seq_level_idx = p.oxcf.target_seq_level_idx;
            q.level_params.keep_level_stats = 0;
            for i in 0..MAX_NUM_OPERATING_POINTS as usize {
                let lv = q.level_params.target_seq_level_idx[i] as i32;
                if lv < SEQ_LEVELS as i32 || lv == SEQ_LEVEL_KEEP_STATS as i32 {
                    q.level_params.keep_level_stats |= 1_u32 << i;
                }
            }
            (
                q.level_params.target_seq_level_idx[0],
                q.seq_params.tier[0] as i32,
            )
        });
        env.call_cfg(super::CfgCall::ChangeConfigInitBufs);
        if (target_lvl0 as i32) < SEQ_LEVELS as i32 {
            config_target_level(env, target_lvl0, tier0);
        }
        env.with_cpi_ppi_mut(|p, ppi| {
            let q = ppi.expect("ppi");
            let no_stats = has_no_stats_stage(
                p.oxcf.pass,
                *p.compressor_stage,
                *q.lap_enabled,
                p.oxcf.mode,
            );
            let one_pass_rt = is_one_pass_rt_params(
                no_stats,
                p.oxcf.gf_cfg.lag_in_frames,
                p.oxcf.mode,
                p.svc.number_spatial_layers,
            );
            let fn0 = p.current_frame.frame_number == 0;
            if no_stats && oxcf.rc_cfg.mode as u32 == AOM_Q as i32 as u32 {
                q.p_rc.baseline_gf_interval = FIXED_GF_INTERVAL;
            } else if !one_pass_rt || fn0 {
                q.p_rc.baseline_gf_interval = (MIN_GF_INTERVAL + MAX_GF_INTERVAL) / 2;
            }
            p.refresh_frame.golden_frame = false;
            p.refresh_frame.bwd_ref_frame = false;
            p.features.refresh_frame_context = derive_refresh_frame_context(
                oxcf.tool_cfg.frame_parallel_decoding_mode,
                oxcf.tile_cfg.enable_large_scale_tile,
            );
            q.p_rc.bits_off_target = q.p_rc.bits_off_target.min(q.p_rc.maximum_buffer_size);
            q.p_rc.buffer_level = q.p_rc.buffer_level.min(q.p_rc.maximum_buffer_size);
        });
        env.call_cfg(super::CfgCall::ResetSegHpAndFramerate);
        let (last_w, last_h, need_realloc) = env.with_cpi_ppi_mut(|p, ppi| {
            p.rc.worst_quality = oxcf.rc_cfg.worst_allowed_q;
            p.rc.best_quality = oxcf.rc_cfg.best_allowed_q;
            if is_lossless_requested(&p.oxcf.rc_cfg) {
                ppi.expect("ppi").p_rc.avg_frame_qindex = [0; FRAME_TYPES as usize];
            }
            p.features.interp_filter = if oxcf.tile_cfg.enable_large_scale_tile {
                EIGHTTAP_REGULAR
            } else {
                SWITCHABLE
            };
            p.features.switchable_motion_mode = is_switchable_motion_mode_allowed(
                p.features.allow_warped_motion,
                oxcf.motion_mode_cfg.enable_obmc,
            );
            let (rw, rh) = compute_render_dims(&p.oxcf.frm_dim_cfg);
            *p.render_width = rw;
            *p.render_height = rh;
            let (lw, lh) = (*p.width, *p.height);
            *p.width = p.oxcf.frm_dim_cfg.width;
            *p.height = p.oxcf.frm_dim_cfg.height;
            let nr = *p.width > *p.data_alloc_width
                || *p.height > *p.data_alloc_height
                || is_sb_size_changed;
            (lw, lh, nr)
        });
        if need_realloc {
            env.call_cfg(super::CfgCall::FreeBeforeResizeRealloc);
            env.call_cfg(super::CfgCall::AllocCompressorData);
            realloc_segmentation_maps(env);
            grow_ssim_factors(env);
            env.with_cpi(|p| {
                *p.data_alloc_width = if oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
                    oxcf.frm_dim_cfg.forced_max_frame_width
                } else {
                    *p.width
                };
                *p.data_alloc_height = if oxcf.frm_dim_cfg.forced_max_frame_height != 0 {
                    oxcf.frm_dim_cfg.forced_max_frame_height
                } else {
                    *p.height
                };
                *p.frame_size_related_setup_done = false;
            });
        }
        update_frame_size(env);
        let need_cr_realloc = env.with_cpi(|p| {
            (*p.width != last_w || *p.height != last_h)
                && p.oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        });
        if need_cr_realloc {
            let (mc, mr) = env.with_cpi(|p| {
                max_mi_dims(
                    p.mi_params.mi_cols,
                    p.mi_params.mi_rows,
                    p.oxcf.frm_dim_cfg.forced_max_frame_width,
                    p.oxcf.frm_dim_cfg.forced_max_frame_height,
                )
            });
            env.call_cfg(super::CfgCall::ReallocCyclicRefreshMaps(mr, mc));
        }
        let use_svc = env.with_cpi_ppi(|p| {
            p.rc.is_src_frame_alt_ref = 0;
            let q = p.ppi.as_ref().expect("ppi");
            if q.rtc_ref.set_ref_frame_config == 0 {
                p.ext_flags.refresh_frame.update_pending = false;
            }
            p.ext_flags.refresh_frame_context_pending = false;
            *q.use_svc != 0
        });
        if use_svc {
            env.call_cfg(super::CfgCall::UpdateLayerCtxChangeConfig(
                oxcf.rc_cfg.target_bandwidth,
            ));
        }
        env.call_cfg(super::CfgCall::CheckResetRcFlag);
        env.with_cpi(|p| {
            if lap_lag != -1 {
                p.oxcf.gf_cfg.lag_in_frames = lap_lag;
            }
            *p.alloc_pyramid = oxcf.tool_cfg.enable_global_motion;
        });
    }

    pub(super) fn init_config(env: &mut super::EncEnv<'_>, oxcf: &AV1EncoderConfig) {
        env.with_cpi(|p| {
            *p.oxcf = *oxcf;
            *p.framerate = oxcf.input_cfg.init_framerate;
            *p.width = oxcf.frm_dim_cfg.width;
            *p.height = oxcf.frm_dim_cfg.height;
            *p.is_dropped_frame = false;
        });
        env.call_cfg(super::CfgCall::AllocCompressorData);
        env.with_cpi_ppi_mut(|p, ppi| {
            *p.data_alloc_width = if oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
                oxcf.frm_dim_cfg.forced_max_frame_width
            } else {
                *p.width
            };
            *p.data_alloc_height = if oxcf.frm_dim_cfg.forced_max_frame_height != 0 {
                oxcf.frm_dim_cfg.forced_max_frame_height
            } else {
                *p.height
            };
            *p.frame_size_related_setup_done = false;
            p.svc.number_spatial_layers = 1;
            p.svc.number_temporal_layers = 1;
            *p.spatial_layer_id = 0;
            *p.temporal_layer_id = 0;
            *p.src_sad_blk_alloc_size = 0;
            let q = ppi.expect("ppi");
            q.rtc_ref.set_ref_frame_config = 0;
            q.rtc_ref.non_reference_frame = 0;
            q.rtc_ref.ref_frame_comp = [0; 3];
        });
        env.call_cfg(super::CfgCall::LinkTdCounts);
        change_config(env, oxcf, false);
        env.with_cpi(|p| {
            *p.ref_frame_flags = 0;
            *p.resize_pending_params = ResizePendingParams {
                width: 0,
                height: 0,
            };
            init_buffer_indices(p.force_intpel_info, p.remapped_ref_idx);
        });
        env.call_cfg(super::CfgCall::InitSfIdentityAndNoise);
    }

    pub(super) fn create_compressor_inner(
        env: &mut super::EncEnv<'_>,
        oxcf: &AV1EncoderConfig,
        stage: COMPRESSOR_STAGE,
        lap_lag_in_frames: i32,
    ) {
        let use_stat_mi =
            oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32 || stage as i32 == LAP_STAGE as i32;
        env.with_cpi(|p| {
            *p.compressor_stage = stage;
            *p.do_frame_data_update = true;
            p.mi_params.mi_alloc_bsize = BLOCK_4X4;
        });
        env.call_cfg(super::CfgCall::CreateCompAllocFc(use_stat_mi));
        init_config(env, oxcf);
        env.with_cpi(|p| {
            if stage as i32 == LAP_STAGE as i32 {
                p.oxcf.gf_cfg.lag_in_frames = lap_lag_in_frames;
            }
        });
        env.call_cfg(super::CfgCall::RcInit);
        env.with_cpi_ppi(|p| {
            let seq = p.ppi.as_ref().expect("ppi").seq_params;
            init_frame_info(p.frame_info, *p.width, *p.height, p.mi_params, seq);
            p.frame_index_set.show_frame_count = 0;
            p.current_frame.frame_number = 0;
            p.rc.frame_number_encoded = 0;
            p.rc.prev_frame_is_dropped = 0;
            p.rc.max_consec_drop = i32::MAX;
            p.rc.drop_count_consec = 0;
            *p.current_frame_id = -1;
            p.refresh_frame.alt_ref_frame = false;
            p.time_stamps.first_ts_start = i64::MAX;
        });
        realloc_segmentation_maps(env);
        let (cz_sz, ssim_n) = env.with_cpi(|p| {
            let (mc, mr) = max_mi_dims(
                p.mi_params.mi_cols,
                p.mi_params.mi_rows,
                oxcf.frm_dim_cfg.forced_max_frame_width,
                oxcf.frm_dim_cfg.forced_max_frame_height,
            );
            let (nc, nr) = num_16x16_blocks(mc, mr);
            ((mr * mc) >> 2, (nr * nc) as usize)
        });
        env.call_cfg(super::CfgCall::CreateCompFinish(oxcf, cz_sz, ssim_n));
        env.with_cpi(|p| {
            *p.palette_pixel_num = 0;
            *p.scaled_last_source_available = 0;
            let prev_dq = &mut p.enc_quant_dequant_params.prev_deltaq_params;
            prev_dq.y_dc_delta_q = i32::MAX;
            prev_dq.u_dc_delta_q = i32::MAX;
            prev_dq.v_dc_delta_q = i32::MAX;
            prev_dq.u_ac_delta_q = i32::MAX;
            prev_dq.v_ac_delta_q = i32::MAX;
            *p.superres_scale_denominator = SCALE_NUMERATOR as u8;
            *p.superres_upscaled_width = oxcf.frm_dim_cfg.width;
            *p.superres_upscaled_height = oxcf.frm_dim_cfg.height;
            *p.use_ducky_encode = 0;
        });
        env.call_cfg(super::CfgCall::CreateCompInitQuantLpfLr);
    }

    pub(super) fn check_initial_width(
        env: &mut super::EncEnv<'_>,
        use_highbitdepth: i32,
        subsampling_x: i32,
        subsampling_y: i32,
    ) -> aom_codec_err_t {
        let need_setup = env.with_cpi_ppi_mut(|p, ppi| {
            let seq = &mut ppi.expect("ppi").seq_params;
            let need = !*p.frame_size_related_setup_done
                || seq.use_highbitdepth as i32 != use_highbitdepth
                || seq.subsampling_x != subsampling_x
                || seq.subsampling_y != subsampling_y;
            if need {
                seq.subsampling_x = subsampling_x;
                seq.subsampling_y = subsampling_y;
                seq.use_highbitdepth = use_highbitdepth as u8;
            }
            need
        });
        if need_setup {
            if env.call_cfg(super::CfgCall::SetupInitialWidth) != 0 {
                return AOM_CODEC_MEM_ERROR;
            }
            env.with_cpi(|p| {
                *p.initial_mbs = p.mi_params.MBs;
                *p.frame_size_related_setup_done = true;
            });
        }
        AOM_CODEC_OK
    }

    pub(super) fn set_size_literal(env: &mut super::EncEnv<'_>, width: i32, height: i32) -> i32 {
        let (hbd, sx, sy) = env.with_cpi_ppi(|p| {
            let seq = p.ppi.as_ref().expect("ppi").seq_params;
            (
                seq.use_highbitdepth as i32,
                seq.subsampling_x,
                seq.subsampling_y,
            )
        });
        let err = check_initial_width(env, hbd, sx, sy);
        if err as u32 != AOM_CODEC_OK as i32 as u32 {
            env.call_cfg(super::CfgCall::InternalError(
                err,
                b"av1_check_initial_width() failed\0",
            ));
        }
        if width <= 0 || height <= 0 {
            return 1;
        }
        let need_realloc = env.with_cpi(|p| {
            *p.width = width;
            *p.height = height;
            width > *p.data_alloc_width || height > *p.data_alloc_height
        });
        if need_realloc {
            env.call_cfg(super::CfgCall::FreeBeforeResizeRealloc);
            env.call_cfg(super::CfgCall::AllocCompressorData);
            realloc_segmentation_maps(env);
            grow_ssim_factors(env);
            env.with_cpi(|p| {
                *p.data_alloc_width = if p.oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
                    p.oxcf.frm_dim_cfg.forced_max_frame_width
                } else {
                    *p.width
                };
                *p.data_alloc_height = if p.oxcf.frm_dim_cfg.forced_max_frame_height != 0 {
                    p.oxcf.frm_dim_cfg.forced_max_frame_height
                } else {
                    *p.height
                };
                *p.frame_size_related_setup_done = false;
            });
        }
        env.call_cfg(super::CfgCall::AllocMbModeInfo);
        update_frame_size(env);
        0
    }

    pub(super) fn set_frame_size(env: &mut super::EncEnv<'_>, width: i32, height: i32) {
        let (cur_w, cur_h, stat_cons) =
            env.with_cpi_ppi(|p| (*p.width, *p.height, is_stat_cons_p(p)));
        if width != cur_w || height != cur_h {
            set_size_literal(env, width, height);
            env.with_cpi(|p| {
                let sr = is_superres_scaled_p(p);
                p.features.all_lossless = p.features.coded_lossless && !sr;
            });
            env.call_cfg(super::CfgCall::InitNoiseEstimate);
        }
        if stat_cons {
            env.call_enc(super::EncCall::SetTargetRate);
        }
        env.call_cfg(super::CfgCall::SetFrameSizeBuffersAndRefs);
    }

    pub(super) fn set_screen_content_options(env: &mut super::EncEnv<'_>) {
        let action = env.with_cpi_ppi(|p| {
            let fsc = p
                .ppi
                .as_ref()
                .expect("ppi")
                .seq_params
                .force_screen_content_tools;
            if fsc != 2 {
                let en = fsc != 0;
                p.features.allow_intrabc = en;
                p.features.allow_screen_content_tools = en;
                return 0;
            }
            if p.oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32 {
                p.features.allow_screen_content_tools = true;
                p.features.allow_intrabc =
                    !(p.oxcf.mode as i32 == REALTIME as i32 && p.sf.rt_sf.rt_use_intrabc == 0);
                *p.is_screen_content_type = 1;
                *p.use_screen_content_tools = 1;
                return 0;
            }
            if p.oxcf.mode as i32 == REALTIME as i32
                || (p.sf.rt_sf.use_nonrd_pick_mode != 0 && p.sf.rt_sf.hybrid_intra_pickmode == 0)
            {
                p.features.allow_intrabc = false;
                p.features.allow_screen_content_tools = false;
                return 0;
            }
            if p.oxcf.algo_cfg.screen_detection_mode as u32
                == AOM_SCREEN_DETECTION_ANTIALIASING_AWARE as i32 as u32
            {
                2
            } else {
                1
            }
        });
        if action == 0 {
            return;
        }
        let (width, height, fast_det) = env.sc_src_dims_and_fast();
        let area = width as i64 * height as i64;
        let (allow_sc, allow_intrabc, use_sc, is_sc_type) = if action == 1 {
            let (mut c1, mut c2) = (0_i64, 0_i64);
            let mut r = 0_i32;
            while r + 16 <= height {
                let mut c = 0_i32;
                while c + 16 <= width {
                    let (nc, _, var) = env.sc_eval_block(r, c, false, 4);
                    if nc > 1 && nc <= 4 {
                        c1 += 1;
                        if var > 0 {
                            c2 += 1;
                        }
                    }
                    c += 16;
                }
                r += 16;
            }
            classify_screen_content_simple(c1, c2, area)
        } else {
            let (mut pal, mut ibc, mut photo) = (0_i64, 0_i64, 0_i64);
            let mult = if fast_det { 2 } else { 1 };
            let mut r = 0_i32;
            while r + kBlockHeight as i32 <= height {
                let init_c = if fast_det && (r / kBlockHeight as i32) % 2 != 0 {
                    kBlockWidth as i32
                } else {
                    0
                };
                let mut c = init_c;
                while c + kBlockWidth as i32 <= width {
                    let (nc, ut, var) = env.sc_eval_block(r, c, true, 40);
                    if nc > 1 && ut {
                        if nc <= 4 {
                            pal += 1;
                            if var > 5 {
                                ibc += 1;
                            }
                        } else if var > 5 {
                            pal += 1;
                            ibc += 1;
                        }
                    } else if nc > 40 {
                        photo += 1;
                    }
                    c += kBlockWidth as i32 * mult;
                }
                r += kBlockHeight as i32;
            }
            classify_screen_content_aa(fast_det, pal, ibc, photo, area)
        };
        env.with_cpi(|p| {
            p.features.allow_screen_content_tools = allow_sc;
            p.features.allow_intrabc = allow_intrabc;
            *p.use_screen_content_tools = use_sc;
            *p.is_screen_content_type = is_sc_type;
        });
    }

    pub(super) fn extend_borders_mt_p(
        p: &super::EncParts<'_>,
        stage: MULTI_THREADED_MODULES,
        plane: i32,
    ) -> bool {
        let non_ref = p.ppi.as_ref().expect("ppi").rtc_ref.non_reference_frame;
        extend_borders_mt_decision(
            p.mt_info.num_mod_workers[stage as usize],
            stage,
            is_cdef_used_p(p),
            non_ref,
            is_restoration_used_p(p),
            is_superres_scaled_p(p),
            p.rst_info[plane as usize].frame_restoration_type,
        )
    }

    pub(super) fn loopfilter_frame(env: &mut super::EncEnv<'_>) {
        env.call_enc(super::EncCall::SyncRdmult);
        let (lossless_req, coded_all, use_lpf, use_cdef, use_sr, use_lr, skip_flags, non_ref) = env
            .with_cpi_ppi(|p| {
                let lr = is_lossless_requested(&p.oxcf.rc_cfg);
                let ca = p.features.coded_lossless && p.features.all_lossless;
                let ul = is_loopfilter_used(p.features.coded_lossless, p.tiles.large_scale)
                    && p.mt_info.pipeline_lpf_mt_with_enc == 0;
                let uc = is_cdef_used_p(p);
                let us = is_superres_scaled_p(p);
                let ur = is_restoration_used_p(p);
                let q = p.ppi.as_ref().expect("ppi");
                let sf = derive_skip_apply_postproc_filters(
                    q.rtc_ref.non_reference_frame,
                    p.oxcf.algo_cfg.skip_postproc_filtering,
                    *q.b_calculate_psnr,
                    p.oxcf.mode,
                    p.sf.lpf_sf.cdef_pick_method,
                    ul,
                    uc,
                    us,
                    ur,
                );
                (lr, ca, ul, uc, us, ur, sf, q.rtc_ref.non_reference_frame)
            });
        c_assert!(
            !lossless_req || coded_all,
            c"IMPLIES(is_lossless_requested(&cpi->oxcf.rc_cfg), cm->features.coded_lossless && cm->features.all_lossless)",
            c"upstream/aom/av1/encoder/encoder.c",
            2902,
            c"loopfilter_frame"
        );
        if use_lpf {
            env.call_enc(super::EncCall::PickFilterLevel);
            let nonzero = env.with_cpi(|p| p.lf.filter_level[0] != 0 || p.lf.filter_level[1] != 0);
            if nonzero && skip_flags & SKIP_APPLY_LOOPFILTER as i32 as u32 == 0 {
                c_assert!(
                    non_ref == 0,
                    c"!cpi->ppi->rtc_ref.non_reference_frame",
                    c"upstream/aom/av1/encoder/encoder.c",
                    2922,
                    c"loopfilter_frame"
                );
                env.call_enc(super::EncCall::ApplyLpfMt);
            }
        }
        if use_lr {
            env.call_enc(super::EncCall::SaveLrBoundary(0));
        }
        if use_cdef {
            env.call_enc(super::EncCall::CdefSearch);
            if skip_flags & SKIP_APPLY_CDEF as i32 as u32 == 0 {
                c_assert!(
                    non_ref == 0,
                    c"!cpi->ppi->rtc_ref.non_reference_frame",
                    c"upstream/aom/av1/encoder/encoder.c",
                    2818,
                    c"cdef_restoration_frame"
                );
                let (nw, do_ext) = env.with_cpi_ppi(|p| {
                    let nw = p.mt_info.num_mod_workers[MOD_CDEF as usize];
                    let ext = if nw > 1 {
                        i32::from(extend_borders_mt_p(p, MOD_CDEF, 0))
                    } else {
                        0
                    };
                    (nw, ext)
                });
                env.call_enc(super::EncCall::CdefApply(nw, do_ext));
            }
        }
        if use_sr && skip_flags & SKIP_APPLY_SUPERRES as i32 as u32 == 0 {
            env.call_enc(super::EncCall::SuperresPostEncode);
        }
        if use_lr {
            env.call_enc(super::EncCall::SaveLrBoundary(1));
            env.call_enc(super::EncCall::PickLr);
            let (nw, any_lr) = env.with_cpi(|p| {
                let any = (0..3).any(|i| {
                    p.rst_info[i].frame_restoration_type as u32 != RESTORE_NONE as i32 as u32
                });
                (p.mt_info.num_mod_workers[MOD_LR as usize], any)
            });
            if skip_flags & SKIP_APPLY_RESTORATION as i32 as u32 == 0 && any_lr {
                env.call_enc(super::EncCall::ApplyLr(nw));
            }
        }
    }

    pub(super) fn extend_frame_borders(env: &mut super::EncEnv<'_>) {
        let (np, mask) = env.with_cpi_ppi(|p| {
            let np = num_planes_p(p);
            let mut m = 0_u32;
            for plane in 0..np {
                if !extend_borders_mt_p(p, MOD_CDEF, plane)
                    && !extend_borders_mt_p(p, MOD_LR, plane)
                {
                    m |= 1_u32 << plane;
                }
            }
            (np, m)
        });
        for plane in 0..np {
            if (mask >> plane) & 1 != 0 {
                env.call_enc(super::EncCall::ExtendPlaneRow(plane));
            }
        }
    }

    pub(super) fn get_regulated_q_overshoot(
        env: &mut super::EncEnv<'_>,
        is_encode_stage: i32,
        q_low: i32,
        q_high: i32,
        top_index: i32,
        bottom_index: i32,
    ) -> i32 {
        let max_q = q_high.max(top_index);
        env.call_enc(super::EncCall::UpdateRateCorr(is_encode_stage));
        let mut q_reg = env.call_enc(super::EncCall::RegulateQ(bottom_index, max_q));
        let mut retries = 0_i32;
        while q_reg < q_low && retries < 10 {
            env.call_enc(super::EncCall::UpdateRateCorr(is_encode_stage));
            q_reg = env.call_enc(super::EncCall::RegulateQ(bottom_index, max_q));
            retries += 1;
        }
        q_reg
    }

    pub(super) fn get_regulated_q_undershoot(
        env: &mut super::EncEnv<'_>,
        is_encode_stage: i32,
        q_high: i32,
        top_index: i32,
        bottom_index: i32,
    ) -> i32 {
        env.call_enc(super::EncCall::UpdateRateCorr(is_encode_stage));
        let mut q_reg = env.call_enc(super::EncCall::RegulateQ(bottom_index, top_index));
        let mut retries = 0_i32;
        while q_reg > q_high && retries < 10 {
            env.call_enc(super::EncCall::UpdateRateCorr(is_encode_stage));
            q_reg = env.call_enc(super::EncCall::RegulateQ(bottom_index, top_index));
            retries += 1;
        }
        q_reg
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn recode_loop_update_q(
        env: &mut super::EncEnv<'_>,
        loop_0: &mut i32,
        q: &mut i32,
        q_low: &mut i32,
        q_high: &mut i32,
        top_index: i32,
        bottom_index: i32,
        undershoot_seen: &mut i32,
        overshoot_seen: &mut i32,
        low_cr_seen: &mut i32,
        loop_count: i32,
    ) {
        *loop_0 = 0;
        let (
            is_alt_ref,
            proj_sz,
            max_bw,
            target,
            min_cr,
            worst_q,
            cr_ratio,
            keep_lvl,
            stat_gen,
            need_init_lvl,
            rc_mode,
            cq_lvl,
            rec_loop,
            is_forced_kf,
            amb_err,
            is_kfgfarf,
            is_intra,
        ) = env.with_cpi_ppi(|p| {
            let q_ppi = p.ppi.as_ref().expect("ppi");
            let intra = is_intra_only_p(p);
            let gi = *p.gf_frame_index as usize;
            let cr = if p.oxcf.rc_cfg.min_cr > 0 {
                get_compression_ratio(
                    *p.superres_upscaled_width,
                    *p.height,
                    q_ppi.seq_params.profile,
                    (p.rc.projected_frame_size >> 3) as usize,
                )
            } else {
                0.0
            };
            (
                p.rc.is_src_frame_alt_ref,
                p.rc.projected_frame_size,
                p.rc.max_frame_bandwidth,
                p.rc.this_frame_target,
                p.oxcf.rc_cfg.min_cr as i32,
                p.rc.worst_quality,
                cr,
                q_ppi.level_params.keep_level_stats != 0,
                is_stat_gen_p(p),
                p.current_frame.frame_type as i32 == KEY_FRAME as i32
                    && q_ppi.gf_group.refbuf_state[gi] as i32 == REFBUF_RESET as i32,
                p.oxcf.rc_cfg.mode,
                p.oxcf.rc_cfg.cq_level,
                p.sf.hl_sf.recode_loop,
                p.current_frame.frame_type as i32 == KEY_FRAME as i32
                    && q_ppi.p_rc.this_key_frame_forced != 0,
                *p.ambient_err,
                frame_is_kf_gf_arf(intra, q_ppi.gf_group.update_type[gi]),
                intra,
            )
        });
        if is_alt_ref != 0 && proj_sz < max_bw {
            return;
        }
        if min_cr > 0 {
            let (seen, should_loop) =
                recode_update_q_for_min_cr(cr_ratio, min_cr, worst_q, q, q_low, q_high);
            if seen {
                *low_cr_seen = 1;
                if should_loop {
                    *loop_0 = 1;
                }
            }
            if *low_cr_seen != 0 {
                return;
            }
        }
        if keep_lvl && !stat_gen {
            if need_init_lvl {
                env.call_enc(super::EncCall::InitLevelInfo);
            }
            if env.call_enc(super::EncCall::TrySmoothBufUnderOver) != 0
                && *q < worst_q
                && recode_update_q_for_smooth_buf(worst_q, q, q_low, q_high)
            {
                *loop_0 = 1;
                return;
            }
        }
        if rc_mode as u32 == AOM_Q as i32 as u32 {
            return;
        }
        let last_q = *q;
        let (under_lim, mut over_lim) = env.compute_frame_size_bounds();
        if over_lim == 0 {
            over_lim = 1;
        }
        if is_forced_kf && proj_sz < max_bw {
            let kf_err_raw = env.get_cur_y_sse();
            let changed = recode_update_q_for_forced_kf(
                kf_err_raw, amb_err, proj_sz, over_lim, under_lim, q, q_low, q_high,
            );
            *loop_0 = i32::from(changed);
            return;
        }
        if recode_loop_test(
            proj_sz,
            max_bw,
            target,
            rc_mode,
            cq_lvl,
            rec_loop,
            is_kfgfarf,
            over_lim,
            under_lim,
            *q,
            (*q_high).max(top_index),
            bottom_index,
        ) {
            if proj_sz > target {
                if *q == *q_high && proj_sz >= max_bw {
                    *q_high = env.call_enc(super::EncCall::ScaleHighQ(*q_high));
                }
                *q_low = (*q + 1).min(*q_high);
                if *undershoot_seen != 0 || loop_count > 2 || (loop_count == 2 && !is_intra) {
                    env.call_enc(super::EncCall::UpdateRateCorr(1));
                    *q = (*q_high + *q_low + 1) / 2;
                } else if loop_count == 2 && is_intra {
                    let q_mid = (*q_high + *q_low + 1) / 2;
                    let q_reg =
                        get_regulated_q_overshoot(env, 1, *q_low, *q_high, top_index, bottom_index);
                    *q = (q_mid + q_reg + 1) / 2;
                } else {
                    *q =
                        get_regulated_q_overshoot(env, 1, *q_low, *q_high, top_index, bottom_index);
                }
                *overshoot_seen = 1;
            } else {
                *q_high = (*q - 1).max(*q_low);
                if *overshoot_seen != 0 || loop_count > 2 || (loop_count == 2 && !is_intra) {
                    env.call_enc(super::EncCall::UpdateRateCorr(1));
                    *q = (*q_high + *q_low) / 2;
                } else if loop_count == 2 && is_intra {
                    let q_mid = (*q_high + *q_low) / 2;
                    let q_reg =
                        get_regulated_q_undershoot(env, 1, *q_high, top_index, bottom_index);
                    *q = (q_mid + q_reg) / 2;
                    if rc_mode as u32 == AOM_CQ as i32 as u32 && q_reg < *q_low {
                        *q_low = *q;
                    }
                } else {
                    *q = get_regulated_q_undershoot(env, 1, *q_high, top_index, bottom_index);
                    if rc_mode as u32 == AOM_CQ as i32 as u32 && *q < *q_low {
                        *q_low = *q;
                    }
                }
                *undershoot_seen = 1;
            }
            *q = clamp(*q, *q_low, *q_high);
        }
        *loop_0 = i32::from(*q != last_q);
    }

    pub(super) fn set_size_independent_vars(env: &mut super::EncEnv<'_>) {
        env.with_cpi(|p| {
            *p.gm_search_done = false;
            p.features.interp_filter = SWITCHABLE;
            p.features.switchable_motion_mode = is_switchable_motion_mode_allowed(
                p.features.allow_warped_motion,
                p.oxcf.motion_mode_cfg.enable_obmc,
            );
        });
        env.call_enc(super::EncCall::SetSizeIndependentVarsRest);
    }

    pub(super) fn encode_without_recode(env: &mut super::EncEnv<'_>) -> i32 {
        let (resize_pending, use_svc, mut filter_scaler, mut phase_scaler, save_ctx) = env
            .with_cpi_ppi(|p| {
                let rp = is_frame_resize_pending(*p.width, *p.height, p.resize_pending_params);
                let us = *p.ppi.as_ref().expect("ppi").use_svc != 0;
                let (fs, ps) = if us {
                    let sl = p.svc.spatial_layer_id as usize;
                    (
                        p.svc.downsample_filter_type[sl],
                        p.svc.downsample_filter_phase[sl],
                    )
                } else {
                    (EIGHTTAP_SMOOTH, 0)
                };
                let sc = p.rc.postencode_drop != 0 && allow_postencode_drop_p(p);
                (rp, us, fs, ps, sc)
            });
        if save_ctx {
            env.call_enc(super::EncCall::SaveAllCtx);
        }
        set_size_independent_vars(env);
        env.call_enc(super::EncCall::SetupFrameSizeAndPrev);
        let (mut q, _, _) = env.set_size_dependent_vars();
        env.call_enc(super::EncCall::SetMvSearchParams);
        env.call_cfg(super::CfgCall::SourceLastTl0IfNeeded);
        if !use_svc {
            let (cw, ch, uw, uh) = env.cm_and_unscaled_dims();
            let (f, p) = select_non_svc_downscale_filter(cw, ch, uw, uh, filter_scaler);
            filter_scaler = f;
            phase_scaler = p;
        }
        env.call_cfg(super::CfgCall::PerFrameScratch);
        let copy_probs = env.with_cpi(|p| {
            p.current_frame.frame_type as i32 == KEY_FRAME as i32
                || (p.sf.inter_sf.extra_prune_warped != 0 && p.refresh_frame.golden_frame)
        });
        if copy_probs {
            env.with_cpi_ppi_mut(|p, ppi| {
                copy_frame_prob_info(p.sf, ppi.expect("ppi").frame_probs);
            });
        }
        env.scale_sources_and_refs(filter_scaler, phase_scaler, true, resize_pending, 0);
        env.call_enc(super::EncCall::SetupQuantAndFrame(q, true, false));
        let check_os = env.with_cpi(|p| {
            p.sf.rt_sf.overshoot_detection_cbr as i32 == FAST_DETECTION_MAXQ as i32
                && p.rc.high_source_sad != 0
        });
        if check_os {
            if let Some(nq) = env.check_overshoot_cbr(q) {
                q = nq;
                let need_setup = env.with_cpi(|p| {
                    is_intra_only_p(p)
                        || p.features.error_resilient_mode
                        || p.features.primary_ref_frame == PRIMARY_REF_NONE
                });
                env.call_enc(super::EncCall::SetupQuantAndFrame(q, need_setup, false));
            }
        }
        env.call_enc(super::EncCall::ApplyMapsAndSeg(true));
        let intra = env.with_cpi(|p| {
            if p.svc.temporal_layer_id == 0 {
                p.rc.num_col_blscroll_last_tl0 = 0;
                p.rc.num_row_blscroll_last_tl0 = 0;
            }
            is_intra_only_p(p)
        });
        if !intra {
            env.call_enc(super::EncCall::PickHighPrecMv(q));
        }
        env.call_enc(super::EncCall::EncodeFrame);
        let (upd_mot, adj_gf) = env.with_cpi_ppi(|p| {
            let intra = is_intra_only_p(p);
            let um = p.rc.rtc_external_ratectrl == 0 && !intra;
            let ag = !intra
                && p.oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32
                && p.oxcf.mode as i32 == REALTIME as i32
                && p.svc.number_spatial_layers == 1
                && p.svc.number_temporal_layers == 1
                && p.rc.rtc_external_ratectrl == 0
                && p.ppi.as_ref().expect("ppi").rtc_ref.set_ref_frame_config == 0
                && p.sf.rt_sf.gf_refresh_based_on_qp != 0;
            (um, ag)
        });
        if upd_mot {
            env.call_enc(super::EncCall::UpdateMotionStat);
        }
        if adj_gf {
            env.call_enc(super::EncCall::AdjustGfRefreshQpRt);
        }
        env.call_enc(super::EncCall::CacheScaledLastSource);
        AOM_CODEC_OK as i32
    }

    pub(super) fn encode_with_recode_loop(
        env: &mut super::EncEnv<'_>,
        size: &mut usize,
        dest: &mut [MaybeUninit<u8>],
    ) -> i32 {
        let (allow_recode, min_cr, need_interp) = env.with_cpi(|p| {
            (
                p.sf.hl_sf.recode_loop as i32 != DISALLOW_RECODE as i32,
                p.oxcf.rc_cfg.min_cr,
                is_stat_consumption_stage_twopass(p.oxcf.pass)
                    && p.sf.interp_sf.adaptive_interp_filter_search != 0,
            )
        });
        c_assert!(
            !(min_cr > 0) || allow_recode,
            c"IMPLIES(oxcf->rc_cfg.min_cr > 0, allow_recode)",
            c"upstream/aom/av1/encoder/encoder.c",
            3305,
            c"encode_with_recode_loop"
        );
        set_size_independent_vars(env);
        if need_interp {
            env.call_enc(super::EncCall::SetupInterpMask);
        }
        env.call_enc(super::EncCall::SetupFrameSizeOnly);
        if env.call_enc(super::EncCall::SuperresInRecodeAllowed) != 0
            && env.with_cpi(|p| {
                *p.superres_mode as u32 != AOM_SUPERRES_NONE as i32 as u32
                    && *p.superres_scale_denominator as i32 == SCALE_NUMERATOR
            })
        {
            return -1;
        }
        let (mut q, bottom_index, top_index) = env.set_size_dependent_vars();
        let (mut q_low, mut q_high) = (bottom_index, top_index);
        env.call_enc(super::EncCall::SetMvSearchParams);
        env.call_cfg(super::CfgCall::PerFrameScratch);
        let (is_kf, extra_sc) = env.with_cpi(|p| {
            *p.num_frame_recode = 0;
            (
                p.current_frame.frame_type as i32 == KEY_FRAME as i32,
                p.sf.hl_sf.disable_extra_sc_testing == 0 && *p.use_ducky_encode == 0,
            )
        });
        if is_kf {
            env.with_cpi_ppi_mut(|p, ppi| {
                copy_frame_prob_info(p.sf, ppi.expect("ppi").frame_probs);
            });
        }
        if extra_sc {
            env.call_enc(super::EncCall::DetermineScTools(q));
        }
        let mut loop_0: i32;
        let mut loop_count = 0_i32;
        let (mut overshoot_seen, mut undershoot_seen, mut low_cr_seen, mut last_hp) = (0, 0, 0, 0);
        loop {
            loop_0 = 0;
            let (do_mv_stats, is_intra, do_dummy_pack, use_ducky) = env.with_cpi(|p| {
                if *p.use_ducky_encode != 0
                    && p.ducky_encode_info.frame_info.qp_mode as i32
                        == DUCKY_ENCODE_FRAME_MODE_QINDEX as i32
                {
                    q = p.ducky_encode_info.frame_info.q_index;
                    p.delta_q_info.delta_q_present_flag =
                        p.ducky_encode_info.frame_info.delta_q_enabled;
                }
                let dp = (p.sf.hl_sf.recode_loop as i32 >= ALLOW_RECODE_KFARFGF as i32
                    && p.oxcf.rc_cfg.mode as u32 != AOM_Q as i32 as u32)
                    || p.oxcf.rc_cfg.min_cr > 0;
                (
                    *p.do_frame_data_update,
                    is_intra_only_p(p),
                    dp,
                    *p.use_ducky_encode != 0,
                )
            });
            env.scale_sources_and_refs(EIGHTTAP_REGULAR, 0, false, false, loop_count);
            env.call_enc(super::EncCall::SetupQuantAndFrame(
                q,
                loop_count == 0,
                loop_count > 0,
            ));
            env.call_enc(super::EncCall::ApplyMapsAndSeg(false));
            if !is_intra {
                env.call_enc(super::EncCall::PickHighPrecMv(q));
                let cur_hp = env.with_cpi(|p| {
                    let hp = i32::from(p.features.allow_high_precision_mv);
                    if loop_count > 0 && hp != last_hp {
                        *p.gm_search_done = false;
                    }
                    hp
                });
                last_hp = cur_hp;
            }
            env.call_enc(super::EncCall::EncodeFrameAndMvStats(do_mv_stats, q));
            if do_dummy_pack {
                env.call_enc(super::EncCall::FinalizeFrame);
                let mut largest_tile_id = 0_i32;
                if env.pack_bitstream(dest, size, &mut largest_tile_id) != AOM_CODEC_OK as i32 {
                    return AOM_CODEC_ERROR as i32;
                }
                env.with_cpi(|p| p.rc.projected_frame_size = (*size as i32) << 3);
            }
            if allow_recode {
                recode_loop_update_q(
                    env,
                    &mut loop_0,
                    &mut q,
                    &mut q_low,
                    &mut q_high,
                    top_index,
                    bottom_index,
                    &mut undershoot_seen,
                    &mut overshoot_seen,
                    &mut low_cr_seen,
                    loop_count,
                );
            }
            if use_ducky {
                loop_0 = 0;
            }
            if loop_0 == 0 {
                break;
            }
            loop_count += 1;
            env.with_cpi(|p| {
                *p.num_frame_recode = (*p.num_frame_recode + 1).min(NUM_RECODES_PER_FRAME - 1);
            });
        }
        AOM_CODEC_OK as i32
    }

    pub(super) fn encode_with_recode_loop_and_filter(
        env: &mut super::EncEnv<'_>,
        size: &mut usize,
        dest: &mut [MaybeUninit<u8>],
        mut sse: Option<&mut i64>,
        mut rate: Option<&mut i64>,
        largest_tile_id: &mut i32,
    ) -> i32 {
        let no_recode = env.with_cpi(|p| {
            *p.do_update_frame_probs_txtype = [0; NUM_RECODES_PER_FRAME as usize];
            *p.do_update_frame_probs_obmc = [0; NUM_RECODES_PER_FRAME as usize];
            *p.do_update_frame_probs_warp = [0; NUM_RECODES_PER_FRAME as usize];
            *p.do_update_frame_probs_interpfilter = [0; NUM_RECODES_PER_FRAME as usize];
            *p.do_update_vbr_bits_off_target_fast = 0;
            p.sf.hl_sf.recode_loop as i32 == DISALLOW_RECODE as i32
        });
        let err = if no_recode {
            encode_without_recode(env)
        } else {
            encode_with_recode_loop(env, size, dest)
        };
        if err != AOM_CODEC_OK as i32 {
            if err == -1 {
                if let Some(s) = sse.as_deref_mut() {
                    *s = i64::MAX;
                }
                if let Some(r) = rate.as_deref_mut() {
                    *r = i64::MAX;
                }
                *largest_tile_id = 0;
                return AOM_CODEC_OK as i32;
            }
            return err;
        }
        let (need_amb, pipe_lpf, allow_ibc, ext_bdr, is_film, post_drop, use_ducky) = env
            .with_cpi_ppi(|p| {
                let q = p.ppi.as_ref().expect("ppi");
                (
                    q.p_rc.next_key_frame_forced != 0 && p.rc.frames_to_key == 1,
                    p.mt_info.pipeline_lpf_mt_with_enc == 0,
                    p.features.allow_intrabc,
                    p.oxcf.mode as i32 != ALLINTRA as i32 && q.rtc_ref.non_reference_frame == 0,
                    p.oxcf.tune_cfg.content as u32 == AOM_CONTENT_FILM as i32 as u32,
                    p.rc.postencode_drop != 0 && allow_postencode_drop_p(p),
                    *p.use_ducky_encode != 0,
                )
            });
        if need_amb {
            let v = env.get_cur_y_sse();
            env.with_cpi(|p| *p.ambient_err = v);
        }
        env.call_enc(super::EncCall::CopySeqToCurBuf);
        if pipe_lpf {
            env.call_enc(super::EncCall::SetPostprocDefaults);
        }
        if !allow_ibc {
            loopfilter_frame(env);
        }
        if ext_bdr {
            extend_frame_borders(env);
        }
        if is_film {
            env.call_enc(super::EncCall::SetFilmGrainRand);
        }
        env.call_enc(super::EncCall::FinalizeFrame);
        if env.pack_bitstream(dest, size, largest_tile_id) != AOM_CODEC_OK as i32 {
            return AOM_CODEC_ERROR as i32;
        }
        if post_drop && env.postencode_drop_cbr(size) {
            return AOM_CODEC_OK as i32;
        }
        if let Some(s) = sse.as_deref_mut() {
            *s = env.get_cur_y_sse();
        }
        if let Some(r) = rate.as_deref_mut() {
            *r = ((*size << 3) as i64) << 5;
        }
        if use_ducky {
            env.call_enc(super::EncCall::RecordDuckyPsnr(*size));
        }
        AOM_CODEC_OK as i32
    }

    pub(super) fn encode_with_and_without_superres(
        env: &mut super::EncEnv<'_>,
        size: &mut usize,
        dest: &mut [MaybeUninit<u8>],
        largest_tile_id: &mut i32,
    ) -> i32 {
        let (en_sr, auto_type, update_type, bit_depth) = env.with_cpi_ppi(|p| {
            let q = p.ppi.as_ref().expect("ppi");
            (
                q.seq_params.enable_superres != 0,
                p.sf.hl_sf.superres_auto_search_type,
                q.gf_group.update_type[*p.gf_frame_index as usize],
                q.seq_params.bit_depth,
            )
        });
        c_assert!(
            en_sr,
            c"cm->seq_params->enable_superres",
            c"upstream/aom/av1/encoder/encoder.c",
            3885,
            c"encode_with_and_without_superres"
        );
        c_assert!(
            env.call_enc(super::EncCall::SuperresInRecodeAllowed) != 0,
            c"av1_superres_in_recode_allowed(cpi)",
            c"upstream/aom/av1/encoder/encoder.c",
            3886,
            c"encode_with_and_without_superres"
        );
        env.call_enc(super::EncCall::SaveAllCtx);
        let (mut sse2, mut rate2, mut tile2) = (i64::MAX, i64::MAX, 0_i32);
        let set_denoms = |env: &mut super::EncEnv<'_>, d: u8| {
            env.with_cpi(|p| {
                p.oxcf.superres_cfg.superres_scale_denominator = d;
                p.oxcf.superres_cfg.superres_kf_scale_denominator = d;
            });
        };
        let set_sr_mode = |env: &mut super::EncEnv<'_>, m: aom_superres_mode| {
            env.with_cpi(|p| *p.superres_mode = m);
        };
        if auto_type as i32 == SUPERRES_AUTO_ALL as i32 {
            let (mut sses, mut rates, mut tids) = ([i64::MAX; 8], [i64::MAX; 8], [0_i32; 8]);
            if update_type as i32 != OVERLAY_UPDATE as i32
                && update_type as i32 != INTNL_OVERLAY_UPDATE as i32
            {
                for denom in (SCALE_NUMERATOR + 1)..=(2 * SCALE_NUMERATOR) {
                    set_denoms(env, denom as u8);
                    let idx = (denom - (SCALE_NUMERATOR + 1)) as usize;
                    set_sr_mode(env, AOM_SUPERRES_AUTO);
                    let err = encode_with_recode_loop_and_filter(
                        env,
                        size,
                        dest,
                        Some(&mut sses[idx]),
                        Some(&mut rates[idx]),
                        &mut tids[idx],
                    );
                    set_sr_mode(env, AOM_SUPERRES_NONE);
                    if err != AOM_CODEC_OK as i32 {
                        return err;
                    }
                    env.call_enc(super::EncCall::RestoreAllCtx);
                }
                set_denoms(env, SCALE_NUMERATOR as u8);
            }
            c_assert!(
                env.with_cpi(|p| *p.superres_mode as u32 == AOM_SUPERRES_NONE as i32 as u32),
                c"cpi->superres_mode == AOM_SUPERRES_NONE",
                c"upstream/aom/av1/encoder/encoder.c",
                3938,
                c"encode_with_and_without_superres"
            );
            let err = encode_with_recode_loop_and_filter(
                env,
                size,
                dest,
                Some(&mut sse2),
                Some(&mut rate2),
                &mut tile2,
            );
            if err != AOM_CODEC_OK as i32 {
                return err;
            }
            let rdmult = env.superres_rdmult();
            let (best_denom, sse1, rate1, tile1, proj1) =
                select_best_superres_denom(&sses, &rates, &tids, rdmult, bit_depth);
            let proj2 = compute_superres_rdcost(rate2, sse2, rdmult, bit_depth);
            if proj1 < proj2 {
                env.call_enc(super::EncCall::RestoreAllCtx);
                set_denoms(env, best_denom as u8);
                let (mut sse3, mut rate3) = (i64::MAX, i64::MAX);
                set_sr_mode(env, AOM_SUPERRES_AUTO);
                let err = encode_with_recode_loop_and_filter(
                    env,
                    size,
                    dest,
                    Some(&mut sse3),
                    Some(&mut rate3),
                    largest_tile_id,
                );
                set_sr_mode(env, AOM_SUPERRES_NONE);
                c_assert!(
                    sse1 == sse3,
                    c"sse1 == sse3",
                    c"upstream/aom/av1/encoder/encoder.c",
                    3984,
                    c"encode_with_and_without_superres"
                );
                c_assert!(
                    rate1 == rate3,
                    c"rate1 == rate3",
                    c"upstream/aom/av1/encoder/encoder.c",
                    3985,
                    c"encode_with_and_without_superres"
                );
                c_assert!(
                    tile1 == *largest_tile_id,
                    c"largest_tile_id1 == *largest_tile_id",
                    c"upstream/aom/av1/encoder/encoder.c",
                    3986,
                    c"encode_with_and_without_superres"
                );
                set_denoms(env, SCALE_NUMERATOR as u8);
                return err;
            }
            *largest_tile_id = tile2;
            AOM_CODEC_OK as i32
        } else {
            c_assert!(
                auto_type as i32 == SUPERRES_AUTO_DUAL as i32,
                c"cpi->sf.hl_sf.superres_auto_search_type == SUPERRES_AUTO_DUAL",
                c"upstream/aom/av1/encoder/encoder.c",
                3994,
                c"encode_with_and_without_superres"
            );
            let (mut sse1, mut rate1, mut tile1) = (i64::MAX, i64::MAX, 0_i32);
            set_sr_mode(env, AOM_SUPERRES_AUTO);
            let err = encode_with_recode_loop_and_filter(
                env,
                size,
                dest,
                Some(&mut sse1),
                Some(&mut rate1),
                &mut tile1,
            );
            set_sr_mode(env, AOM_SUPERRES_NONE);
            if err != AOM_CODEC_OK as i32 {
                return err;
            }
            env.call_enc(super::EncCall::RestoreAllCtx);
            c_assert!(
                env.with_cpi(|p| *p.superres_mode as u32 == AOM_SUPERRES_NONE as i32 as u32),
                c"cpi->superres_mode == AOM_SUPERRES_NONE",
                c"upstream/aom/av1/encoder/encoder.c",
                4003,
                c"encode_with_and_without_superres"
            );
            let err = encode_with_recode_loop_and_filter(
                env,
                size,
                dest,
                Some(&mut sse2),
                Some(&mut rate2),
                &mut tile2,
            );
            if err != AOM_CODEC_OK as i32 {
                return err;
            }
            let rdmult = env.superres_rdmult();
            let proj1 = compute_superres_rdcost(rate1, sse1, rdmult, bit_depth);
            let proj2 = compute_superres_rdcost(rate2, sse2, rdmult, bit_depth);
            if proj1 < proj2 {
                env.call_enc(super::EncCall::RestoreAllCtx);
                let (mut sse3, mut rate3) = (i64::MAX, i64::MAX);
                set_sr_mode(env, AOM_SUPERRES_AUTO);
                let err = encode_with_recode_loop_and_filter(
                    env,
                    size,
                    dest,
                    Some(&mut sse3),
                    Some(&mut rate3),
                    largest_tile_id,
                );
                set_sr_mode(env, AOM_SUPERRES_NONE);
                c_assert!(
                    sse1 == sse3,
                    c"sse1 == sse3",
                    c"upstream/aom/av1/encoder/encoder.c",
                    4029,
                    c"encode_with_and_without_superres"
                );
                c_assert!(
                    rate1 == rate3,
                    c"rate1 == rate3",
                    c"upstream/aom/av1/encoder/encoder.c",
                    4030,
                    c"encode_with_and_without_superres"
                );
                c_assert!(
                    tile1 == *largest_tile_id,
                    c"largest_tile_id1 == *largest_tile_id",
                    c"upstream/aom/av1/encoder/encoder.c",
                    4031,
                    c"encode_with_and_without_superres"
                );
                return err;
            }
            *largest_tile_id = tile2;
            AOM_CODEC_OK as i32
        }
    }

    pub(super) fn update_counters_for_show_frame(env: &mut super::EncEnv<'_>) {
        let show = env.with_cpi(|p| *p.show_frame != 0);
        c_assert!(
            show,
            c"cpi->common.show_frame",
            c"upstream/aom/av1/encoder/encoder.c",
            1131,
            c"update_counters_for_show_frame"
        );
        env.with_cpi(|p| {
            p.frame_index_set.show_frame_count += 1;
            p.current_frame.frame_number = p.current_frame.frame_number.wrapping_add(1);
        });
    }

    pub(super) fn encode_frame_to_data_rate(
        env: &mut super::EncEnv<'_>,
        size: &mut usize,
        dest: &mut [MaybeUninit<u8>],
    ) -> i32 {
        c_assert!(
            env.call_enc(super::EncCall::HasSource) != 0,
            c"cpi->source != NULL",
            c"upstream/aom/av1/encoder/encoder.c",
            4156,
            c"encode_frame_to_data_rate"
        );
        env.call_enc(super::EncCall::PrepareFrameToDataRate);
        let (is_sframe, show_existing) = env.with_cpi(|p| {
            p.tiles.large_scale = u32::from(p.oxcf.tile_cfg.enable_large_scale_tile);
            p.tiles.single_tile_decoding = u32::from(p.oxcf.tile_cfg.enable_single_tile_decoding);
            *p.last_frame_type = p.current_frame.frame_type;
            if is_intra_only_p(p) {
                *p.frames_since_last_update = 0;
            }
            (
                is_sframe_p(p),
                encode_show_existing_frame(
                    *p.show_existing_frame,
                    p.features.error_resilient_mode,
                    p.current_frame.frame_type,
                ),
            )
        });
        if is_sframe {
            env.call_enc(super::EncCall::SetSframeGfUpdate);
        }
        if show_existing {
            env.call_enc(super::EncCall::FinalizeFrame);
            let mut largest_tile_id = 0_i32;
            if env.pack_bitstream(dest, size, &mut largest_tile_id) != AOM_CODEC_OK as i32 {
                return AOM_CODEC_ERROR as i32;
            }
            env.with_cpi_ppi(|p| {
                let q = p.ppi.as_ref().expect("ppi");
                if q.seq_params.frame_id_numbers_present_flag != 0
                    && p.current_frame.frame_type as i32 == KEY_FRAME as i32
                {
                    let id = p.ref_frame_id[*p.existing_fb_idx_to_show as usize];
                    *p.ref_frame_id = [id; REF_FRAMES as usize];
                }
            });
            env.call_enc(super::EncCall::FinishShowExisting(*size));
            update_counters_for_show_frame(env);
            return AOM_CODEC_OK as i32;
        }
        if env.call_enc(super::EncCall::PreEncodeSetupAndDrop) != 0 {
            if env.with_cpi(|p| *p.show_frame != 0) {
                update_counters_for_show_frame(env);
            }
            return AOM_CODEC_OK as i32;
        }
        let (need_fpmt_assert, fpl) = env.with_cpi_ppi(|p| {
            let q = p.ppi.as_ref().expect("ppi");
            let gi = *p.gf_frame_index as usize;
            let need = !*p.do_frame_data_update
                && q.gf_group.update_type[gi] as i32 == INTNL_ARF_UPDATE as i32;
            (need, q.gf_group.frame_parallel_level[gi])
        });
        if need_fpmt_assert {
            c_assert!(
                fpl == 1,
                c"cpi->ppi->gf_group.frame_parallel_level[cpi->gf_frame_index] == 1",
                c"upstream/aom/av1/encoder/encoder.c",
                4441,
                c"encode_frame_to_data_rate"
            );
            env.with_cpi(|p| p.features.disable_cdf_update = true);
        }
        let mut largest_tile_id = 0_i32;
        if env.call_enc(super::EncCall::SuperresInRecodeAllowed) != 0 {
            if encode_with_and_without_superres(env, size, dest, &mut largest_tile_id)
                != AOM_CODEC_OK as i32
            {
                return AOM_CODEC_ERROR as i32;
            }
        } else {
            let orig_mode = env.with_cpi(|p| {
                let om = *p.superres_mode;
                *p.superres_mode = p.oxcf.superres_cfg.superres_mode;
                om
            });
            if encode_with_recode_loop_and_filter(env, size, dest, None, None, &mut largest_tile_id)
                != AOM_CODEC_OK as i32
            {
                return AOM_CODEC_ERROR as i32;
            }
            env.with_cpi(|p| *p.superres_mode = orig_mode);
        }
        let show = env.with_cpi_ppi(|p| {
            let q = p.ppi.as_ref().expect("ppi");
            if q.seq_params.frame_id_numbers_present_flag != 0 {
                for i in 0..REF_FRAMES as usize {
                    if (p.current_frame.refresh_frame_flags >> i) & 1 != 0 {
                        p.ref_frame_id[i] = *p.current_frame_id;
                    }
                }
            }
            if p.svc.spatial_layer_id == p.svc.number_spatial_layers - 1 {
                p.svc.num_encoded_top_layer += 1;
                p.svc.prev_number_spatial_layers = p.svc.number_spatial_layers;
            }
            p.svc.prev_number_temporal_layers = p.svc.number_temporal_layers;
            *p.last_frame_type = p.current_frame.frame_type;
            *p.frames_since_last_update = if p.features.disable_cdf_update {
                *p.frames_since_last_update + 1
            } else {
                1
            };
            p.lf.mode_ref_delta_update = 0;
            *p.show_frame != 0
        });
        env.call_enc(super::EncCall::FinishFrameToDataRate(largest_tile_id));
        env.with_cpi(|p| {
            p.seg.update_map = 0;
            p.seg.update_data = 0;
        });
        if show {
            update_counters_for_show_frame(env);
        }
        AOM_CODEC_OK as i32
    }

    pub(super) fn encode(
        env: &mut super::EncEnv<'_>,
        dest: &mut [MaybeUninit<u8>],
        frame_input: &EncodeFrameInput,
        frame_params: &EncodeFrameParams,
        frame_size: &mut usize,
    ) -> i32 {
        env.call_enc(super::EncCall::SetFrameInputPtrs(frame_input));
        let (is_stat_gen, is_enc_pass, tpl_check) = env.with_cpi_ppi(|p| {
            p.current_frame.refresh_frame_flags = frame_params.refresh_frame_flags;
            p.features.error_resilient_mode = frame_params.error_resilient_mode != 0;
            p.features.primary_ref_frame = frame_params.primary_ref_frame;
            p.current_frame.frame_type = frame_params.frame_type;
            *p.show_frame = frame_params.show_frame;
            *p.ref_frame_flags = frame_params.ref_frame_flags;
            *p.speed = frame_params.speed;
            *p.show_existing_frame = frame_params.show_existing_frame;
            *p.existing_fb_idx_to_show = frame_params.existing_fb_idx_to_show;
            *p.do_border_pad = compute_do_border_pad(
                p.oxcf.mode,
                p.oxcf.q_cfg.deltaq_mode,
                p.oxcf.algo_cfg.enable_tpl_model,
                p.oxcf.q_cfg.aq_mode,
                p.seg.enabled,
                p.roi.enabled,
                p.oxcf.sb_qp_sweep,
                *p.use_ducky_encode,
                p.oxcf.algo_cfg.sharpness,
            );
            *p.remapped_ref_idx = frame_params.remapped_ref_idx;
            *p.refresh_frame = frame_params.refresh_frame;
            let gi = *p.gf_frame_index as usize;
            let q = p.ppi.as_ref().expect("ppi");
            if p.current_frame.frame_type as i32 == KEY_FRAME as i32
                && q.gf_group.refbuf_state[gi] as i32 == REFBUF_RESET as i32
            {
                p.current_frame.frame_number = 0;
            }
            let (doh, oh, pl) = compute_order_hint_and_pyramid(
                p.current_frame.frame_number,
                frame_params.order_offset,
                q.seq_params.order_hint_info.order_hint_bits_minus_1,
                q.gf_group.layer_depth[gi],
                q.gf_group.max_layer_depth,
            );
            p.current_frame.display_order_hint = doh;
            p.current_frame.order_hint = oh;
            p.current_frame.pyramid_level = pl;
            let ut = q.gf_group.update_type[gi] as i32;
            let tpl = p.oxcf.algo_cfg.enable_tpl_model
                && ut != OVERLAY_UPDATE as i32
                && ut != INTNL_OVERLAY_UPDATE as i32
                && is_last_display_in_gf_group(&q.gf_group.display_idx, q.gf_group.size, gi);
            let sg = is_stat_gen_p(p);
            let ep = p.oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
                || p.oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32;
            (sg, ep, tpl)
        });
        if tpl_check {
            env.call_enc(super::EncCall::SavePrevGopArfIfReady);
        }
        if is_stat_gen {
            env.call_enc(super::EncCall::RunFirstPass(frame_input.ts_duration));
            AOM_CODEC_OK as i32
        } else if is_enc_pass {
            if encode_frame_to_data_rate(env, frame_size, dest) != AOM_CODEC_OK as i32 {
                AOM_CODEC_ERROR as i32
            } else {
                AOM_CODEC_OK as i32
            }
        } else {
            AOM_CODEC_ERROR as i32
        }
    }

    pub(super) fn receive_raw_frame(
        env: &mut super::EncEnv<'_>,
        frame_flags: aom_enc_frame_flags_t,
        sd: &YV12_BUFFER_CONFIG,
        time_stamp: i64,
        end_time: i64,
    ) -> i32 {
        let (sx, sy, use_hbd) = (
            sd.subsampling_x,
            sd.subsampling_y,
            i32::from(sd.flags & YV12_FLAG_HIGHBITDEPTH != 0),
        );
        let (val_res, do_denoise) = env.with_cpi_ppi(|p| {
            let seq = p.ppi.as_ref().expect("ppi").seq_params;
            let v = validate_raw_frame_profile(seq.profile, seq.monochrome, seq.bit_depth, sx, sy);
            let dn = p.oxcf.noise_level > 0.0_f32
                && !(p.oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
                    && p.oxcf.enable_dnl_denoising == 0);
            (v, dn)
        });
        if let Err(msg) = val_res {
            env.call_cfg(super::CfgCall::SetError(AOM_CODEC_INVALID_PARAM, msg));
            return -1;
        }
        let mut res = 0_i32;
        if do_denoise && env.call_enc(super::EncCall::ApplyDenoise(sd, time_stamp, end_time)) < 0 {
            res = -1;
        }
        if env.call_enc(super::EncCall::LookaheadPush(
            sd,
            time_stamp,
            end_time,
            use_hbd,
            frame_flags,
        )) != 0
        {
            env.call_cfg(super::CfgCall::SetError(
                AOM_CODEC_ERROR,
                b"av1_lookahead_push() failed\0",
            ));
            res = -1;
        }
        res
    }

    pub(super) fn refresh_reference_frames(env: &mut super::EncEnv<'_>) {
        let (reduce, flags, refresh_all) = env.with_cpi_ppi(|p| {
            let q = p.ppi.as_ref().expect("ppi");
            let red = reduce_num_ref_buffers(
                is_one_pass_rt_p(p),
                use_rtc_ref_one_layer_p(p),
                q.seq_params.order_hint_info.enable_order_hint,
                *p.rt_reduce_num_ref_buffers,
            );
            let ra = q.gf_group.refbuf_state[*p.gf_frame_index as usize] as i32
                == REFBUF_RESET as i32
                || is_sframe_p(p);
            (red, p.current_frame.refresh_frame_flags, ra)
        });
        let mut num_ref_buffers = REF_FRAMES as i32;
        if reduce {
            c_assert!(
                !((flags >> 7) & 1 == 1) || refresh_all,
                c"IMPLIES(((cm->current_frame.refresh_frame_flags >> 7) & 1) == 1, refresh_all_bufs)",
                c"upstream/aom/av1/encoder/encoder_utils.h",
                997,
                c"refresh_reference_frames"
            );
            num_ref_buffers -= 1;
        }
        env.call_enc(super::EncCall::AssignRefreshRefs(num_ref_buffers));
    }

    pub(super) fn post_encode_updates(env: &mut super::EncEnv<'_>, cpi_data: &AV1_COMP_DATA) {
        let (
            freeze,
            emit_psnr,
            stat_gen,
            dropped,
            no_stats,
            keep_lvl,
            need_init_lvl,
            use_svc,
            set_ref_cfg,
        ) = env.with_cpi_ppi(|p| {
            let sg = is_stat_gen_p(p);
            let ns = has_no_stats_p(p);
            let gi = *p.gf_frame_index as usize;
            let q = p.ppi.as_ref().expect("ppi");
            let psnr = *q.b_calculate_psnr != 0
                && cpi_data.frame_size > 0
                && (*p.show_existing_frame != 0 || (!sg && *p.show_frame != 0));
            let init_lvl = p.current_frame.frame_type as i32 == KEY_FRAME as i32
                && q.gf_group.refbuf_state[gi] as i32 == REFBUF_RESET as i32;
            (
                *q.b_freeze_internal_state != 0,
                psnr,
                sg,
                *p.is_dropped_frame,
                ns,
                q.level_params.keep_level_stats != 0,
                init_lvl,
                *q.use_svc != 0,
                q.rtc_ref.set_ref_frame_config != 0,
            )
        });
        if freeze {
            if emit_psnr {
                env.call_enc(super::EncCall::GeneratePsnrPacket);
            }
            if cpi_data.pop_lookahead == 1 {
                env.call_enc(super::EncCall::LookaheadPop(cpi_data.flush));
            }
            return;
        }
        env.call_enc(super::EncCall::PostEncodeGmAndStats);
        if !stat_gen && !dropped {
            env.call_enc(super::EncCall::PostEncodeFpmtPreRefresh);
            refresh_reference_frames(env);
            env.call_enc(super::EncCall::PostEncodeRcUpdate(
                cpi_data.frame_size as u64,
            ));
        }
        if cpi_data.pop_lookahead == 1 {
            env.call_enc(super::EncCall::LookaheadPop(cpi_data.flush));
        }
        env.with_cpi_ppi_mut(|p, ppi| {
            if *p.show_frame != 0 {
                let q = ppi.expect("ppi");
                *q.ts_start_last_show_frame = cpi_data.ts_frame_start;
                *q.ts_end_last_show_frame = cpi_data.ts_frame_end;
            }
        });
        if keep_lvl && !stat_gen {
            if need_init_lvl {
                env.call_enc(super::EncCall::InitLevelInfo);
            }
            env.call_enc(super::EncCall::UpdateLevelInfo(
                cpi_data.frame_size,
                cpi_data.ts_frame_start,
                cpi_data.ts_frame_end,
            ));
        }
        if !stat_gen {
            if !no_stats {
                env.call_enc(super::EncCall::TwopassPostencodeUpdate);
            }
            env.call_enc(super::EncCall::UpdateFbAndRcCounts);
            env.with_cpi_ppi_mut(|p, ppi| {
                let q = ppi.expect("ppi");
                if *p.do_frame_data_update && *p.show_existing_frame == 0 {
                    *q.filter_level = p.lf.backup_filter_level;
                    *q.filter_level_u = p.lf.backup_filter_level_u;
                    *q.filter_level_v = p.lf.backup_filter_level_v;
                }
                *q.mv_stats = *p.mv_stats;
            });
        }
        if set_ref_cfg && !dropped {
            env.call_enc(super::EncCall::SvcUpdateRefreshed);
        }
        if use_svc {
            env.call_enc(super::EncCall::SaveLayerContext);
        }
        if emit_psnr {
            env.call_enc(super::EncCall::GeneratePsnrPacket);
        }
    }

    pub(super) fn get_compressed_data_inner(
        env: &mut super::EncEnv<'_>,
        cpi_data: &mut AV1_COMP_DATA,
    ) -> i32 {
        env.with_cpi(|p| {
            *p.is_dropped_frame = false;
            *p.showable_frame = 0;
            cpi_data.frame_size = 0;
            p.features.refresh_frame_context = derive_refresh_frame_context(
                p.oxcf.tool_cfg.frame_parallel_decoding_mode,
                p.oxcf.tile_cfg.enable_large_scale_tile,
            );
        });
        let result = env.run_encode_strategy(cpi_data);
        env.with_cpi(|p| p.rc.use_external_qp_one_pass = 0);
        if result == -1 {
            return -1;
        }
        if result != AOM_CODEC_OK as i32 {
            env.call_cfg(super::CfgCall::InternalError(
                AOM_CODEC_ERROR,
                b"Failed to encode frame\0",
            ));
        }
        AOM_CODEC_OK as i32
    }

    pub(super) fn set_roi_map(
        env: &mut super::EncEnv<'_>,
        map: Option<&[u8]>,
        rows: u32,
        cols: u32,
        dq: &[i32; 8],
        dlf: &[i32; 8],
        sk: &[i32; 8],
        rf: &[i32; 8],
    ) -> i32 {
        let (mi_rows, mi_cols) = env.with_cpi(|p| (p.mi_params.mi_rows, p.mi_params.mi_cols));
        if mi_rows != rows as i32 || mi_cols != cols as i32 {
            return AOM_CODEC_INVALID_PARAM as i32;
        }
        if !check_seg_range(dq, 63)
            || !check_seg_range(dlf, 63)
            || !check_seg_range(rf, REF_FRAMES as i32)
            || !check_seg_range(sk, 1)
        {
            return AOM_CODEC_INVALID_PARAM as i32;
        }
        let Some(src_map) = map else {
            env.call_cfg(super::CfgCall::DisableRoiSeg);
            return AOM_CODEC_OK as i32;
        };
        if is_roi_map_empty(dq, dlf, sk, rf) {
            env.call_cfg(super::CfgCall::DisableRoiSeg);
            return AOM_CODEC_OK as i32;
        }
        let rc = env.install_roi_map(src_map);
        if rc != AOM_CODEC_OK as i32 {
            return rc;
        }
        env.with_cpi(|p| {
            p.roi.delta_q = *dq;
            p.roi.delta_lf = *dlf;
            p.roi.skip = *sk;
            p.roi.ref_frame = *rf;
            p.roi.enabled = 1;
            p.roi.rows = rows;
            p.roi.cols = cols;
        });
        AOM_CODEC_OK as i32
    }

    pub(super) fn set_active_map(
        env: &mut super::EncEnv<'_>,
        new_map_16x16: Option<&[u8]>,
        rows: i32,
        cols: i32,
    ) -> i32 {
        let (mb_rows, mb_cols, mi_rows, mi_cols) = env.with_cpi(|p| {
            (
                p.mi_params.mb_rows,
                p.mi_params.mb_cols,
                p.mi_params.mi_rows,
                p.mi_params.mi_cols,
            )
        });
        if rows != mb_rows || cols != mb_cols {
            return -1;
        }
        env.with_cpi(|p| {
            p.active_map.update = 0;
            p.rc.percent_blocks_inactive = 0;
        });
        c_assert!(
            mi_rows % 2 == 0 && mi_rows > 0,
            c"mi_rows % 2 == 0 && mi_rows > 0",
            c"upstream/aom/av1/encoder/encoder.c",
            234,
            c"av1_set_active_map"
        );
        c_assert!(
            mi_cols % 2 == 0 && mi_cols > 0,
            c"mi_cols % 2 == 0 && mi_cols > 0",
            c"upstream/aom/av1/encoder/encoder.c",
            235,
            c"av1_set_active_map"
        );
        if let Some(in_slice) = new_map_16x16 {
            let pct = env.with_active_map_buf(|out| {
                fill_active_map_4x4(
                    in_slice,
                    cols as usize,
                    mi_rows as usize,
                    mi_cols as usize,
                    out,
                )
            });
            env.with_cpi(|p| {
                p.active_map.enabled = 1;
                p.active_map.update = 1;
                p.rc.percent_blocks_inactive = pct;
            });
        }
        0
    }

    pub(super) fn get_active_map(
        env: &mut super::EncEnv<'_>,
        out_slice: Option<&mut [MaybeUninit<u8>]>,
        rows: i32,
        cols: i32,
    ) -> i32 {
        let (mb_rows, mb_cols, mi_rows, mi_cols) = env.with_cpi(|p| {
            (
                p.mi_params.mb_rows,
                p.mi_params.mb_cols,
                p.mi_params.mi_rows,
                p.mi_params.mi_cols,
            )
        });
        let Some(out) = out_slice else {
            return -1;
        };
        if rows != mb_rows || cols != mb_cols {
            return -1;
        }
        c_assert!(
            mi_rows % 2 == 0,
            c"mi_rows % 2 == 0",
            c"upstream/aom/av1/encoder/encoder.c",
            277,
            c"av1_get_active_map"
        );
        c_assert!(
            mi_cols % 2 == 0,
            c"mi_cols % 2 == 0",
            c"upstream/aom/av1/encoder/encoder.c",
            278,
            c"av1_get_active_map"
        );
        env.with_seg_map_buf(|seg| {
            extract_active_map_16x16(
                seg,
                rows as usize,
                cols as usize,
                mi_rows as usize,
                mi_cols as usize,
                out,
            );
        });
        0
    }

    pub(super) fn get_parallel_frame_enc_data(
        ppi: &mut super::PpiEnv<'_>,
        first_cpi_data: &mut AV1_COMP_DATA,
    ) {
        let (cpi_idx, show_existing, frame_size) = ppi.find_parallel_cpi();
        c_assert!(
            cpi_idx > 0,
            c"cpi_idx > 0",
            c"upstream/aom/av1/encoder/encoder.c",
            5625,
            c"av1_get_parallel_frame_enc_data"
        );
        c_assert!(
            show_existing == 0,
            c"!ppi->parallel_cpi[cpi_idx]->common.show_existing_frame",
            c"upstream/aom/av1/encoder/encoder.c",
            5626,
            c"av1_get_parallel_frame_enc_data"
        );
        c_assert!(
            frame_size > 0,
            c"data->frame_size > 0",
            c"upstream/aom/av1/encoder/encoder.c",
            5642,
            c"av1_get_parallel_frame_enc_data"
        );
        if frame_size > first_cpi_data.cx_data_sz {
            ppi.call(super::PpiCall::InternalError(
                AOM_CODEC_ERROR,
                b"first_cpi_data->cx_data buffer full\0",
            ));
        }
        ppi.copy_parallel_frame(cpi_idx, first_cpi_data);
    }

    pub(super) fn init_parallel_frame_context(
        first_cpi_data: &AV1_COMP_DATA,
        ppi: &mut super::PpiEnv<'_>,
        ref_buffers_used_map: &mut i32,
    ) -> i32 {
        let (fpl_start, gi_start, gf_size) = ppi.fpmt_start_info();
        c_assert!(
            fpl_start == 1,
            c"gf_group->frame_parallel_level[gf_index_start] == 1",
            c"upstream/aom/av1/encoder/encoder.c",
            5668,
            c"av1_init_parallel_frame_context"
        );
        c_assert!(
            *ref_buffers_used_map == 0,
            c"*ref_buffers_used_map == 0",
            c"upstream/aom/av1/encoder/encoder.c",
            5678,
            c"av1_init_parallel_frame_context"
        );
        let mut st = ppi.fpmt_init_first(gi_start, ref_buffers_used_map);
        if st.check_refresh_idx {
            c_assert!(
                st.ref_refresh_idx != -1 && st.ref_refresh_idx < REF_FRAMES as i32,
                c"first_cpi->ref_refresh_index != INVALID_IDX && first_cpi->ref_refresh_index < REF_FRAMES",
                c"upstream/aom/av1/encoder/encoder.c",
                5698,
                c"av1_init_parallel_frame_context"
            );
        }
        let mut count = 1_i32;
        let mut i = gi_start + 1;
        while (i as i32) < gf_size {
            if ppi.fpmt_step_frame(
                first_cpi_data,
                gi_start,
                i,
                &mut st,
                &mut count,
                ref_buffers_used_map,
            ) {
                break;
            }
            i += 1;
        }
        ppi.call(super::PpiCall::FpmtIncRefCounts(*ref_buffers_used_map));
        count
    }
}

// ---- Private invariant-carrying boundary handles (disjoint field projections, zero whole-struct `&mut`) ----

#[derive(Clone, Copy)]
enum AllocKind {
    Calloc(usize, usize),
    Malloc(usize),
    Memalign(usize, usize),
}

struct OomSpec {
    dbg: &'static [u8],
    rel: &'static [u8],
    file: &'static [u8],
    line: i32,
}

const F_ENC: &[u8] = b"upstream/aom/av1/encoder/encoder.c\0";
const F_ALLOC: &[u8] = b"upstream/aom/av1/encoder/encoder_alloc.h\0";
const ERR_SMS: &[u8] = b"Failed to allocate SMS tree\0";
const ERR_PMC: &[u8] = b"Failed to allocate PICK_MODE_CONTEXT\0";
const ERR_CTX: &[u8] = b"Failed to allocate context buffers\0";
const ERR_FB: &[u8] = b"Failed to allocate frame buffer\0";
const ERR_REF: &[u8] = b"Can't find at least one reference frame with valid size\0";
const ERR_TL0: &[u8] = b"Failed to allocate buffer for source_last_TL0\0";
const ERR_ORIG: &[u8] = b"Failed to allocate cpi->orig_source buffer\0";
const ERR_TPL_SRC: &[u8] = b"Failed to allocate tpl prev_gop_arf_src buf.\0";
const ERR_TPL_REC: &[u8] = b"Failed to allocate tpl prev_gop_arf_tpl_recon buf.\0";
const ERR_DNM: &[u8] = b"Error allocating denoise and model\0";
const ERR_FGT: &[u8] = b"Error allocating grain table\0";
const ERR_CUR_FB: &[u8] = b"Failed to allocate new cur_frame\0";
const ERR_DIMS: &[u8] = b"Incorrect buffer dimensions\0";

const OOM_SPECS: &[OomSpec] = &[
    OomSpec {
        dbg: b"Failed to allocate ppi->tpl_sb_rdmult_scaling_factors at %s:%d\0",
        rel: b"Failed to allocate ppi->tpl_sb_rdmult_scaling_factors\0",
        file: F_ENC,
        line: 1426,
    },
    OomSpec {
        dbg: b"Failed to allocate cpi->enc_seg.map at %s:%d\0",
        rel: b"Failed to allocate cpi->enc_seg.map\0",
        file: F_ALLOC,
        line: 121,
    },
    OomSpec {
        dbg: b"Failed to allocate cpi->cyclic_refresh at %s:%d\0",
        rel: b"Failed to allocate cpi->cyclic_refresh\0",
        file: F_ALLOC,
        line: 126,
    },
    OomSpec {
        dbg: b"Failed to allocate cpi->active_map.map at %s:%d\0",
        rel: b"Failed to allocate cpi->active_map.map\0",
        file: F_ALLOC,
        line: 131,
    },
    OomSpec {
        dbg: b"Failed to allocate level_params->level_info[i] at %s:%d\0",
        rel: b"Failed to allocate level_params->level_info[i]\0",
        file: F_ENC,
        line: 923,
    },
    OomSpec {
        dbg: b"Failed to allocate x->palette_buffer at %s:%d\0",
        rel: b"Failed to allocate x->palette_buffer\0",
        file: F_ENC,
        line: 958,
    },
    OomSpec {
        dbg: b"Failed to allocate x->tmp_conv_dst at %s:%d\0",
        rel: b"Failed to allocate x->tmp_conv_dst\0",
        file: F_ENC,
        line: 964,
    },
    OomSpec {
        dbg: b"Failed to allocate x->tmp_pred_bufs[i] at %s:%d\0",
        rel: b"Failed to allocate x->tmp_pred_bufs[i]\0",
        file: F_ENC,
        line: 979,
    },
    OomSpec {
        dbg: b"Failed to allocate x->upsample_pred at %s:%d\0",
        rel: b"Failed to allocate x->upsample_pred\0",
        file: F_ENC,
        line: 989,
    },
    OomSpec {
        dbg: b"Failed to allocate cpi->td.mv_costs_alloc at %s:%d\0",
        rel: b"Failed to allocate cpi->td.mv_costs_alloc\0",
        file: F_ALLOC,
        line: 75,
    },
    OomSpec {
        dbg: b"Failed to allocate cpi->cyclic_refresh->map at %s:%d\0",
        rel: b"Failed to allocate cpi->cyclic_refresh->map\0",
        file: F_ENC,
        line: 1068,
    },
    OomSpec {
        dbg: b"Failed to allocate lc->map at %s:%d\0",
        rel: b"Failed to allocate lc->map\0",
        file: F_ENC,
        line: 1080,
    },
    OomSpec {
        dbg: b"Failed to allocate cm->fc at %s:%d\0",
        rel: b"Failed to allocate cm->fc\0",
        file: F_ENC,
        line: 1528,
    },
    OomSpec {
        dbg: b"Failed to allocate cm->default_frame_context at %s:%d\0",
        rel: b"Failed to allocate cm->default_frame_context\0",
        file: F_ENC,
        line: 1531,
    },
    OomSpec {
        dbg: b"Failed to allocate cpi->td.mb.intrabc_hash_info.hash_value_buffer[x] at %s:%d\0",
        rel: b"Failed to allocate cpi->td.mb.intrabc_hash_info.hash_value_buffer[x]\0",
        file: F_ENC,
        line: 1609,
    },
    OomSpec {
        dbg: b"Failed to allocate cpi->consec_zero_mv at %s:%d\0",
        rel: b"Failed to allocate cpi->consec_zero_mv\0",
        file: F_ENC,
        line: 1629,
    },
    OomSpec {
        dbg: b"Failed to allocate cpi->ssim_rdmult_scaling_factors at %s:%d\0",
        rel: b"Failed to allocate cpi->ssim_rdmult_scaling_factors\0",
        file: F_ENC,
        line: 1645,
    },
    OomSpec {
        dbg: b"Failed to allocate cpi->tpl_rdmult_scaling_factors at %s:%d\0",
        rel: b"Failed to allocate cpi->tpl_rdmult_scaling_factors\0",
        file: F_ENC,
        line: 1648,
    },
    OomSpec {
        dbg: b"Failed to allocate pixel_gradient_info at %s:%d\0",
        rel: b"Failed to allocate pixel_gradient_info\0",
        file: F_ALLOC,
        line: 402,
    },
    OomSpec {
        dbg: b"Failed to allocate source_variance_info at %s:%d\0",
        rel: b"Failed to allocate source_variance_info\0",
        file: F_ALLOC,
        line: 419,
    },
    OomSpec {
        dbg: b"Failed to allocate cpi->td.vt64x64 at %s:%d\0",
        rel: b"Failed to allocate cpi->td.vt64x64\0",
        file: F_ALLOC,
        line: 437,
    },
    OomSpec {
        dbg: b"Failed to allocate cpi->consec_zero_mv at %s:%d\0",
        rel: b"Failed to allocate cpi->consec_zero_mv\0",
        file: F_ENC,
        line: 3081,
    },
];

fn assert_setjmp_kind(sj: i32, kind: AllocKind, line: i32) {
    let f = match kind {
        AllocKind::Calloc(..) => c"checked_aom_calloc",
        AllocKind::Malloc(..) => c"checked_aom_malloc",
        AllocKind::Memalign(..) => c"checked_aom_memalign",
    };
    c_assert!(
        sj != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/encoder.c",
        line as u32,
        f
    );
}

fn assert_enc_cond(
    cond: bool,
    msg: &::core::ffi::CStr,
    file: &::core::ffi::CStr,
    line: u32,
    func: &::core::ffi::CStr,
) {
    c_assert!(cond, msg, file, line, func);
}

fn apply_annexb_plan(buf: &mut [MaybeUninit<u8>], pl: &core::AnnexBObuPlan) {
    let dst = pl.length_of_obu_size + pl.obu_header_size;
    buf.copy_within(
        pl.obu_header_and_len_bytes..pl.obu_header_and_len_bytes + pl.move_tail_len,
        dst,
    );
    for (i, &b) in pl.encoded_obu_size[..pl.length_of_obu_size]
        .iter()
        .enumerate()
    {
        buf[i].write(b);
    }
    for (i, &b) in pl.saved_obu_header[..pl.obu_header_size].iter().enumerate() {
        buf[pl.length_of_obu_size + i].write(b);
    }
}

fn convert_sect5obus_to_annexb_safe(
    buf: Option<&mut [MaybeUninit<u8>]>,
    buf_sz: usize,
    frame_size: &mut usize,
) -> i32 {
    let (mut out_sz, mut rem) = (0_usize, *frame_size);
    assert_enc_cond(
        rem <= buf_sz,
        c"*frame_size <= buffer_size",
        c"upstream/aom/av1/encoder/encoder.c",
        5900,
        c"av1_convert_sect5obus_to_annexb",
    );
    let full = match buf {
        Some(b) => b,
        None if rem == 0 => {
            *frame_size = 0;
            return AOM_CODEC_OK as i32;
        }
        None => return AOM_CODEC_ERROR as i32,
    };
    while rem > 0 {
        // SAFETY: `full[out_sz..out_sz + rem]` holds the remaining initialized input OBU bytes.
        let src = unsafe { ::core::slice::from_raw_parts(full[out_sz..].as_ptr().cast(), rem) };
        let Some(pl) = core::plan_annexb_obu_rewrite(src, buf_sz - out_sz) else {
            return AOM_CODEC_ERROR as i32;
        };
        apply_annexb_plan(&mut full[out_sz..], &pl);
        rem -= pl.total_obu_bytes_read;
        out_sz += pl.out_advance;
    }
    *frame_size = out_sz;
    AOM_CODEC_OK as i32
}

fn copy_seq_color_to_yv12(cb: &mut YV12_BUFFER_CONFIG, seq: &SequenceHeader, rw: i32, rh: i32) {
    (
        cb.color_primaries,
        cb.transfer_characteristics,
        cb.matrix_coefficients,
        cb.monochrome,
        cb.chroma_sample_position,
        cb.color_range,
        cb.render_width,
        cb.render_height,
    ) = (
        seq.color_primaries,
        seq.transfer_characteristics,
        seq.matrix_coefficients,
        seq.monochrome,
        seq.chroma_sample_position,
        seq.color_range as aom_color_range_t,
        rw,
        rh,
    );
}

#[inline]
fn vp<T>(p: *mut *mut T) -> *mut *mut ::core::ffi::c_void {
    p.cast()
}

#[inline]
fn yv12_info(b: &YV12_BUFFER_CONFIG) -> (i32, i32, i32, i32, i32, *mut u8, [i32; 2]) {
    // SAFETY: `YV12_BUFFER_CONFIG` C2Rust union fields are plain scalar/pointer layouts initialized by libaom.
    unsafe {
        (
            b.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
            b.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
            b.c2rust_unnamed.c2rust_unnamed.y_width,
            b.c2rust_unnamed_0.c2rust_unnamed.y_height,
            b.c2rust_unnamed_3.c2rust_unnamed.y_stride,
            b.c2rust_unnamed_4.c2rust_unnamed.y_buffer,
            b.c2rust_unnamed_2.crop_heights,
        )
    }
}

fn fill_err_detail(d: &mut [::core::ffi::c_char; 200]) {
    d[..199].fill('A' as ::core::ffi::c_char);
    d[199] = 0;
}

fn clear_mi_params_fields(m: &mut CommonModeInfoParams) {
    (
        m.mi_alloc,
        m.mi_alloc_size,
        m.mi_grid_base,
        m.mi_grid_size,
        m.tx_type_map,
    ) = (
        ::core::ptr::null_mut(),
        0,
        ::core::ptr::null_mut(),
        0,
        ::core::ptr::null_mut(),
    );
}

fn fill_preview_dims(dest: &mut YV12_BUFFER_CONFIG, w: i32, h: i32, sx: i32, sy: i32) {
    (
        dest.c2rust_unnamed.c2rust_unnamed.y_width,
        dest.c2rust_unnamed_0.c2rust_unnamed.y_height,
    ) = (w, h);
    (
        dest.c2rust_unnamed.c2rust_unnamed.uv_width,
        dest.c2rust_unnamed_0.c2rust_unnamed.uv_height,
    ) = (w >> sx, h >> sy);
}

fn apply_internal_size_safe(
    oxcf: &mut AV1EncoderConfig,
    rp: &mut ResizePendingParams,
    hm: AOM_SCALING_MODE,
    vm: AOM_SCALING_MODE,
) -> i32 {
    let Some((w, h, scaled)) =
        core::compute_internal_size(oxcf.frm_dim_cfg.width, oxcf.frm_dim_cfg.height, hm, vm)
    else {
        return -1;
    };
    (rp.width, rp.height) = (w, h);
    if scaled {
        (oxcf.resize_cfg.resize_mode, oxcf.algo_cfg.enable_tpl_model) =
            (RESIZE_FIXED as RESIZE_MODE, false);
    }
    0
}

#[allow(clippy::too_many_arguments)]
fn yv12_needs_realloc(
    bsz: usize,
    dw: i32,
    dh: i32,
    dsx: i32,
    dsy: i32,
    dfl: i32,
    w: i32,
    h: i32,
    sx: i32,
    sy: i32,
    flags: i32,
) -> bool {
    bsz == 0 || dw != w || dh != h || dsx != sx || dsy != sy || dfl != flags
}

// SAFETY: `error` must point to a valid `aom_internal_error_info` with `setjmp != 0`.
#[inline]
unsafe fn checked_alloc<T>(
    error: *mut aom_internal_error_info,
    kind: AllocKind,
    id: usize,
) -> *mut T {
    let s = &OOM_SPECS[id];
    assert_setjmp_kind((*error).setjmp, kind, s.line);
    let p = match kind {
        AllocKind::Calloc(n, z) => aom_calloc(n, z),
        AllocKind::Malloc(b) => aom_malloc(b),
        AllocKind::Memalign(a, b) => aom_memalign(a, b),
    } as *mut T;
    if p.is_null() {
        let f = s.file.as_ptr().cast::<::core::ffi::c_char>();
        if cfg!(debug_assertions) {
            aom_internal_error(error, AOM_CODEC_MEM_ERROR, s.dbg.as_ptr().cast(), f, s.line);
        } else {
            aom_internal_error(error, AOM_CODEC_MEM_ERROR, s.rel.as_ptr().cast());
        }
        unreachable!()
    }
    p
}

mod env_boundary {
    use super::*;

    pub(super) struct PpiParts<'a> {
        pub(super) seq_params: &'a mut SequenceHeader,
        pub(super) p_rc: &'a mut PRIMARY_RATE_CONTROL,
        pub(super) gf_group: &'a mut GF_GROUP,
        pub(super) rtc_ref: &'a mut RTC_REF,
        pub(super) level_params: &'a mut AV1LevelParams,
        pub(super) fn_ptr: &'a mut [aom_variance_fn_ptr_t; 22],
        pub(super) frame_probs: &'a mut FrameProbInfo,
        pub(super) twopass_bits_left_ref: &'a mut i64,
        pub(super) filter_level: &'a mut [i32; 2],
        pub(super) filter_level_u: &'a mut i32,
        pub(super) filter_level_v: &'a mut i32,
        pub(super) mv_stats: &'a mut MV_STATS,
        pub(super) ts_start_last_show_frame: &'a mut i64,
        pub(super) ts_end_last_show_frame: &'a mut i64,
        pub(super) use_svc: &'a mut i32,
        pub(super) b_calculate_psnr: &'a mut i32,
        pub(super) lap_enabled: &'a mut i32,
        pub(super) seq_params_locked: &'a mut i32,
        pub(super) number_spatial_layers: &'a mut u32,
        pub(super) number_temporal_layers: &'a mut u32,
        pub(super) buffer_removal_time_present: &'a mut bool,
        pub(super) frames_left: &'a mut i32,
        pub(super) num_fp_contexts: &'a mut i32,
        pub(super) fb_of_context_type: &'a mut [i32; 8],
        pub(super) valid_gm_model_found: &'a mut [i32; 7],
        pub(super) ref_frame_map_copy: &'a mut [*mut RefCntBuffer; 8],
    }

    impl PpiParts<'_> {
        #[inline]
        pub(super) fn twopass_bits_left(&mut self, v: i64) {
            *self.twopass_bits_left_ref = v;
        }
    }

    /// Shared read-only projection of `AV1_PRIMARY` fields used on worker/FPMT paths.
    pub(super) struct PpiRead<'a> {
        pub(super) seq_params: &'a SequenceHeader,
        pub(super) p_rc: &'a PRIMARY_RATE_CONTROL,
        pub(super) gf_group: &'a GF_GROUP,
        pub(super) rtc_ref: &'a RTC_REF,
        pub(super) level_params: &'a AV1LevelParams,
        pub(super) use_svc: &'a i32,
        pub(super) b_calculate_psnr: &'a i32,
        pub(super) b_freeze_internal_state: &'a i32,
        pub(super) lap_enabled: &'a i32,
        pub(super) seq_params_locked: &'a i32,
        pub(super) number_spatial_layers: &'a u32,
        pub(super) number_temporal_layers: &'a u32,
        pub(super) ref_frame_map_copy: &'a [*mut RefCntBuffer; 8],
        pub(super) num_workers: &'a i32,
    }

    pub(super) struct EncParts<'a> {
        pub(super) ppi: Option<PpiRead<'a>>,
        pub(super) oxcf: &'a mut AV1EncoderConfig,
        pub(super) rc: &'a mut RATE_CONTROL,
        pub(super) svc: &'a mut SVC,
        pub(super) sf: &'a mut SPEED_FEATURES,
        pub(super) roi: &'a mut aom_roi_map_t,
        pub(super) active_map: &'a mut ActiveMap,
        pub(super) ext_flags: &'a mut ExternalFlags,
        pub(super) refresh_frame: &'a mut RefreshFrameInfo,
        pub(super) gm_search_done: &'a mut bool,
        pub(super) mv_stats: &'a mut MV_STATS,
        pub(super) frame_info: &'a mut FRAME_INFO,
        pub(super) frame_index_set: &'a mut FRAME_INDEX_SET,
        pub(super) time_stamps: &'a mut TimeStamps,
        pub(super) force_intpel_info: &'a mut ForceIntegerMVInfo,
        pub(super) enc_quant_dequant_params: &'a mut EncQuantDequantParams,
        pub(super) resize_pending_params: &'a mut ResizePendingParams,
        pub(super) mt_info: &'a mut MultiThreadInfo,
        pub(super) ducky_encode_info: &'a mut DuckyEncodeInfo,
        pub(super) features: &'a mut FeatureFlags,
        pub(super) current_frame: &'a mut CurrentFrame,
        pub(super) seg: &'a mut segmentation,
        pub(super) lf: &'a mut loopfilter,
        pub(super) tiles: &'a mut CommonTileParams,
        pub(super) delta_q_info: &'a mut DeltaQInfo,
        pub(super) mi_params: &'a mut CommonModeInfoParams,
        pub(super) rst_info: &'a mut [RestorationInfo; 3],
        pub(super) remapped_ref_idx: &'a mut [i32; 8],
        pub(super) ref_frame_id: &'a mut [i32; 8],
        pub(super) ref_frame_map: &'a mut [*mut RefCntBuffer; 8],
        pub(super) global_motion: &'a mut [WarpedMotionParams; 8],
        pub(super) quant_params: &'a mut CommonQuantParams,
        pub(super) film_grain_params: &'a mut aom_film_grain_t,
        pub(super) mv_search_params: &'a mut MotionVectorSearchParams,
        pub(super) rd_mult_base: &'a i32,
        pub(super) num_tg: &'a mut i32,
        pub(super) twopass_frame: &'a mut TWO_PASS_FRAME,
        pub(super) consec_zero_mv_alloc_size: &'a mut i32,
        pub(super) ssim_rdmult_alloc_len: &'a mut usize,
        pub(super) ref_refresh_index: &'a mut i32,
        pub(super) refresh_idx_available: &'a mut bool,
        pub(super) ref_idx_to_skip: &'a mut i32,
        pub(super) width: &'a mut i32,
        pub(super) height: &'a mut i32,
        pub(super) render_width: &'a mut i32,
        pub(super) render_height: &'a mut i32,
        pub(super) show_frame: &'a mut i32,
        pub(super) showable_frame: &'a mut i32,
        pub(super) show_existing_frame: &'a mut i32,
        pub(super) superres_scale_denominator: &'a mut u8,
        pub(super) superres_upscaled_width: &'a mut i32,
        pub(super) superres_upscaled_height: &'a mut i32,
        pub(super) current_frame_id: &'a mut i32,
        pub(super) spatial_layer_id: &'a mut i32,
        pub(super) temporal_layer_id: &'a mut i32,
        pub(super) superres_mode: &'a mut aom_superres_mode,
        pub(super) ambient_err: &'a mut i64,
        pub(super) num_frame_recode: &'a mut i32,
        pub(super) speed: &'a mut i32,
        pub(super) do_border_pad: &'a mut bool,
        pub(super) do_frame_data_update: &'a mut bool,
        pub(super) is_dropped_frame: &'a mut bool,
        pub(super) use_ducky_encode: &'a mut i32,
        pub(super) alloc_pyramid: &'a mut bool,
        pub(super) data_alloc_width: &'a mut i32,
        pub(super) data_alloc_height: &'a mut i32,
        pub(super) frame_size_related_setup_done: &'a mut bool,
        pub(super) initial_mbs: &'a mut i32,
        pub(super) use_screen_content_tools: &'a mut i32,
        pub(super) is_screen_content_type: &'a mut i32,
        pub(super) rt_reduce_num_ref_buffers: &'a mut i32,
        pub(super) ref_frame_flags: &'a mut i32,
        pub(super) gf_frame_index: &'a mut u8,
        pub(super) existing_fb_idx_to_show: &'a mut i32,
        pub(super) frames_since_last_update: &'a mut i32,
        pub(super) last_frame_type: &'a mut FRAME_TYPE,
        pub(super) scaled_last_source_available: &'a mut i32,
        pub(super) framerate: &'a mut f64,
        pub(super) src_sad_blk_alloc_size: &'a mut i32,
        pub(super) palette_pixel_num: &'a mut i32,
        pub(super) compressor_stage: &'a mut COMPRESSOR_STAGE,
        pub(super) do_update_frame_probs_txtype: &'a mut [i32; 10],
        pub(super) do_update_frame_probs_obmc: &'a mut [i32; 10],
        pub(super) do_update_frame_probs_warp: &'a mut [i32; 10],
        pub(super) do_update_frame_probs_interpfilter: &'a mut [i32; 10],
        pub(super) do_update_vbr_bits_off_target_fast: &'a mut i32,
    }

    pub(super) struct FpmtInitState {
        pub(super) check_refresh_idx: bool,
        pub(super) ref_refresh_idx: i32,
        cur_frame_num: i32,
        show_frame_count: i32,
        frames_since_key: i32,
        frames_to_key: i32,
        frames_to_fwd_kf: i32,
        stats_in: *const FIRSTPASS_STATS,
        first_pairs: [RefFrameMapPair; 8],
        pairs: [RefFrameMapPair; 8],
    }

    pub(super) enum PpiCall<'b> {
        InternalError(aom_codec_err_t, &'static [u8]),
        InitDecModelTiming,
        InitResourceAvailTiming,
        UpdateFgSeq(&'b AV1EncoderConfig),
        SelectAndSetSbSize(&'b AV1EncoderConfig),
        SetPrimaryRcBufSizes(&'b AV1EncoderConfig),
        PrimaryRcInit(&'b AV1EncoderConfig),
        AllocTplSbRdmult(usize),
        FpmtIncRefCounts(i32),
    }

    pub(super) struct PpiEnv<'a> {
        ppi: *mut AV1_PRIMARY,
        _m: ::core::marker::PhantomData<&'a mut ()>,
    }

    impl<'a> PpiEnv<'a> {
        // SAFETY: `ppi` must point to a valid, initialized `AV1_PRIMARY` that is exclusively
        // accessible by this thread for the duration `'a` (single-threaded setup/FPMT
        // dispatch/header extraction; no concurrent FPMT worker threads are active).
        #[inline]
        pub(super) unsafe fn new(ppi: *mut AV1_PRIMARY) -> Self {
            Self {
                ppi,
                _m: ::core::marker::PhantomData,
            }
        }

        #[inline]
        pub(super) fn with_ppi<R>(&mut self, f: impl FnOnce(PpiParts<'_>) -> R) -> R {
            // SAFETY: `self.ppi` is a valid exclusively-accessible `AV1_PRIMARY` per `PpiEnv::new`;
            // projected fields are strictly disjoint.
            let parts = unsafe { project_ppi(self.ppi) };
            f(parts)
        }

        #[inline]
        pub(super) fn call(&mut self, op: PpiCall<'_>) {
            // SAFETY: `self.ppi` is valid and exclusively owned per `PpiEnv::new`.
            unsafe {
                let (p, seq) = (self.ppi, &raw mut (*self.ppi).seq_params);
                match op {
                    PpiCall::InternalError(c, m) => {
                        aom_internal_error(&raw mut (*p).error, c, m.as_ptr().cast())
                    }
                    PpiCall::InitDecModelTiming => {
                        av1_set_aom_dec_model_info(&mut (*seq).decoder_model_info);
                        av1_set_dec_model_op_parameters(&mut (*seq).op_params[0]);
                    }
                    PpiCall::InitResourceAvailTiming => {
                        av1_set_resource_availability_parameters(&mut (*seq).op_params[0])
                    }
                    PpiCall::UpdateFgSeq(o) => av1_update_film_grain_parameters_seq(p, o),
                    PpiCall::SelectAndSetSbSize(o) => {
                        let sb = av1_select_sb_size(
                            o,
                            o.frm_dim_cfg.width,
                            o.frm_dim_cfg.height,
                            (*p).number_spatial_layers as i32,
                        );
                        set_sb_size(seq, sb);
                    }
                    PpiCall::SetPrimaryRcBufSizes(o) => set_primary_rc_buffer_sizes(o, p),
                    PpiCall::PrimaryRcInit(o) => av1_primary_rc_init(o, &raw mut (*p).p_rc),
                    PpiCall::AllocTplSbRdmult(n) => {
                        (*p).tpl_sb_rdmult_scaling_factors =
                            checked_alloc(&raw mut (*p).error, AllocKind::Calloc(n, 8), 0)
                    }
                    PpiCall::FpmtIncRefCounts(map) => {
                        let bp = (*(*p).cpi).common.buffer_pool;
                        for i in 0..(*bp).num_frame_bufs as i32 {
                            if map & (1 << i) != 0 {
                                (*(*bp).frame_bufs.offset(i as isize)).ref_count += 1;
                            }
                        }
                    }
                }
            }
        }

        #[inline]
        fn with_fpmt_cpi<R>(
            &mut self,
            idx: Option<usize>,
            f: impl FnOnce(&mut EncEnv<'_>) -> R,
        ) -> R {
            // SAFETY: `self.ppi` is exclusively owned per `PpiEnv::new`, and `cpi` /
            // `parallel_cpi[idx]` are valid initialized `AV1_COMP` pointers.
            let mut env = unsafe {
                let ptr = match idx {
                    None => (*self.ppi).cpi,
                    Some(i) => (*self.ppi).parallel_cpi[i],
                };
                EncEnv::new(ptr)
            };
            f(&mut env)
        }

        #[inline]
        pub(super) fn find_parallel_cpi(&mut self) -> (usize, i32, usize) {
            let target = self.with_fpmt_cpi(None, |e| e.with_cpi(|p| *p.gf_frame_index));
            let n = self.with_ppi(|p| *p.num_fp_contexts as usize);
            for i in 1..n {
                let (gi, sef) = self.with_fpmt_cpi(Some(i), |e| {
                    e.with_cpi(|p| (*p.gf_frame_index, *p.show_existing_frame))
                });
                if target == gi {
                    // SAFETY: `i - 1 < num_fp_contexts - 1`.
                    let fsz = unsafe { (*self.ppi).parallel_frames_data[i - 1].frame_size };
                    return (i, sef, fsz);
                }
            }
            (0, 0, 0)
        }

        #[inline]
        pub(super) fn copy_parallel_frame(&mut self, idx: usize, first_data: &mut AV1_COMP_DATA) {
            let dst = first_data.cx_data as *mut u8;
            // SAFETY: `idx` is in `1..num_fp_contexts` and `first_data.cx_data` fits `frame_size`.
            let d = unsafe {
                let p = self.ppi;
                let cf = &raw mut (*(*p).cpi).common.cur_frame;
                if !(*cf).is_null() {
                    (**cf).ref_count -= 1;
                    *cf = ::core::ptr::null_mut();
                }
                ((*p).cpi, (*p).parallel_cpi[idx]) = ((*p).parallel_cpi[idx], (*p).parallel_cpi[0]);
                (*p).parallel_cpi[0] = (*p).cpi;
                let d = (*p).parallel_frames_data[idx - 1];
                ::core::ptr::copy_nonoverlapping(d.cx_data as *const u8, dst, d.frame_size);
                d
            };
            (
                first_data.lib_flags,
                first_data.ts_frame_start,
                first_data.ts_frame_end,
                first_data.frame_size,
            ) = (d.lib_flags, d.ts_frame_start, d.ts_frame_end, d.frame_size);
            if self.with_fpmt_cpi(None, |e| e.with_cpi(|p| *p.show_frame != 0)) {
                first_data.pop_lookahead = 1;
            }
        }

        #[inline]
        pub(super) fn fpmt_start_info(&mut self) -> (i32, usize, i32) {
            let gi = self.with_fpmt_cpi(None, |e| e.with_cpi(|p| *p.gf_frame_index as usize));
            self.with_ppi(|p| {
                (
                    p.gf_group.frame_parallel_level[gi] as i32,
                    gi,
                    p.gf_group.size,
                )
            })
        }

        #[inline]
        pub(super) fn fpmt_init_first(&mut self, gi: usize, used_map: &mut i32) -> FpmtInitState {
            let (is_intnl, disp, depth, arf_off, ts_s, ts_e) = self.with_ppi(|p| {
                (
                    p.gf_group.update_type[gi] as i32 == INTNL_ARF_UPDATE as i32,
                    p.gf_group.display_idx[gi],
                    p.gf_group.layer_depth[gi],
                    p.gf_group.arf_src_offset[gi] as i32,
                    *p.ts_start_last_show_frame,
                    *p.ts_end_last_show_frame,
                )
            });
            let mut fp = [RefFrameMapPair {
                pyr_level: 0,
                disp_order: 0,
            }; 8];
            let (cfn, sfc, fsk, ftk, ftf, si) = self.with_fpmt_cpi(None, |fc_env| {
                fc_env.with_cpi(|p| {
                    *p.do_frame_data_update = false;
                    if arf_off == 0 {
                        (p.time_stamps.prev_ts_start, p.time_stamps.prev_ts_end) = (ts_s, ts_e);
                    }
                    (
                        p.current_frame.frame_number as i32,
                        p.frame_index_set.show_frame_count,
                        p.rc.frames_since_key,
                        p.rc.frames_to_key,
                        p.rc.frames_to_fwd_kf,
                        p.twopass_frame.stats_in,
                    )
                })
            });
            let (fpp, ofn, gii) = (fp.as_mut_ptr(), cfn + arf_off, gi as i32);
            // SAFETY: `(*self.ppi).cpi` is valid for FPMT initialization.
            let rri = unsafe {
                let fc = (*self.ppi).cpi;
                let cf = &raw mut (*fc).common.cur_frame;
                if !(*cf).is_null() {
                    (**cf).ref_count -= 1;
                    *cf = ::core::ptr::null_mut();
                }
                init_ref_map_pair(fc, fpp);
                if is_intnl {
                    (*fc).ref_refresh_index = av1_calc_refresh_idx_for_intnl_arf(fc, fpp, gii);
                    (*fc).refresh_idx_available = true;
                }
                av1_get_ref_frames(
                    fpp,
                    ofn,
                    fc,
                    gii,
                    1,
                    (&raw mut (*fc).common.remapped_ref_idx).cast(),
                );
                scale_refs_fpmt_raw(fc, used_map);
                (*fc).ref_refresh_index
            };
            let mut pairs = fp;
            if is_intnl && (rri as usize) < REF_FRAMES as usize {
                (
                    pairs[rri as usize].disp_order,
                    pairs[rri as usize].pyr_level,
                ) = (disp, depth);
            }
            FpmtInitState {
                check_refresh_idx: is_intnl,
                ref_refresh_idx: rri,
                cur_frame_num: cfn,
                show_frame_count: sfc,
                frames_since_key: fsk,
                frames_to_key: ftk,
                frames_to_fwd_kf: ftf,
                stats_in: si,
                first_pairs: fp,
                pairs,
            }
        }

        #[inline]
        pub(super) fn fpmt_step_frame(
            &mut self,
            first_data: &AV1_COMP_DATA,
            gi0: usize,
            i: usize,
            st: &mut FpmtInitState,
            count: &mut i32,
            used_map: &mut i32,
        ) -> bool {
            let (prev_arf0, fpl, ftype, ut_i, ut_0, arf_i, src_i, stop) = self.with_ppi(|p| {
                let g = &*p.gf_group;
                (
                    g.arf_src_offset[i - 1] == 0,
                    g.frame_parallel_level[i],
                    g.frame_type[i],
                    g.update_type[i] as i32,
                    g.update_type[gi0] as i32,
                    g.arf_src_offset[i] as i32,
                    g.src_offset[i],
                    core::should_stop_parallel_frame_scan(g, i),
                )
            });
            let (fwd, fr, rc_snap, max_mv, first_ts, rfm, fc_rri) =
                self.with_fpmt_cpi(None, |fc_env| {
                    fc_env.with_cpi(|p| {
                        (
                            p.oxcf.kf_cfg.fwd_kf_dist,
                            *p.framerate,
                            (
                                p.rc.active_worst_quality,
                                p.rc.avg_frame_bandwidth,
                                p.rc.max_frame_bandwidth,
                                p.rc.min_frame_bandwidth,
                                p.rc.intervals_till_gf_calculate_due,
                            ),
                            p.mv_search_params.max_mv_magnitude,
                            p.time_stamps.first_ts_start,
                            *p.ref_frame_map,
                            *p.ref_refresh_index,
                        )
                    })
                });
            if prev_arf0 {
                st.cur_frame_num += 1;
                st.show_frame_count += 1;
                if st.frames_to_fwd_kf <= 0 {
                    st.frames_to_fwd_kf = fwd;
                }
                if st.frames_to_key != 0 {
                    st.frames_since_key += 1;
                    st.frames_to_key -= 1;
                    st.frames_to_fwd_kf -= 1;
                }
                // SAFETY: `st.stats_in` advances across valid firstpass stats.
                st.stats_in = unsafe { st.stats_in.add(1) };
            }
            if fpl == 2 {
                let cur_idx = *count as usize;
                let stage = self.with_fpmt_cpi(Some(cur_idx), |cur_env| {
                    cur_env.with_cpi(|p| {
                        (
                            *p.gf_frame_index,
                            *p.framerate,
                            p.current_frame.frame_number,
                            p.current_frame.frame_type,
                            p.frame_index_set.show_frame_count,
                        ) = (
                            i as u8,
                            fr,
                            st.cur_frame_num as u32,
                            ftype,
                            st.show_frame_count,
                        );
                        (
                            p.rc.frames_since_key,
                            p.rc.frames_to_key,
                            p.rc.frames_to_fwd_kf,
                        ) = (st.frames_since_key, st.frames_to_key, st.frames_to_fwd_kf);
                        (
                            p.rc.active_worst_quality,
                            p.rc.avg_frame_bandwidth,
                            p.rc.max_frame_bandwidth,
                            p.rc.min_frame_bandwidth,
                            p.rc.intervals_till_gf_calculate_due,
                        ) = rc_snap;
                        p.mv_search_params.max_mv_magnitude = max_mv;
                        if ut_i == INTNL_ARF_UPDATE as i32 {
                            p.lf.mode_ref_delta_enabled = 1;
                        }
                        (
                            *p.do_frame_data_update,
                            p.time_stamps.first_ts_start,
                            *p.ref_frame_map,
                            p.twopass_frame.stats_in,
                        ) = (false, first_ts, rfm, st.stats_in);
                        if ut_0 == INTNL_ARF_UPDATE as i32 {
                            (*p.refresh_idx_available, *p.ref_idx_to_skip) = (true, fc_rri);
                        } else {
                            (
                                *p.ref_idx_to_skip,
                                *p.ref_refresh_index,
                                *p.refresh_idx_available,
                            ) = (INVALID_IDX, INVALID_IDX, false);
                        }
                        *p.compressor_stage
                    })
                });
                let is_ia = ut_0 == INTNL_ARF_UPDATE as i32;
                let (lf, tr, fl, ci) = (
                    if is_ia { first_data.lib_flags } else { 0 },
                    first_data.timestamp_ratio,
                    first_data.flush,
                    (*count - 1) as usize,
                );
                let (pp, fp, ofn, ii) = (
                    st.pairs.as_mut_ptr(),
                    st.first_pairs.as_mut_ptr(),
                    st.cur_frame_num + arf_i,
                    i as i32,
                );
                // SAFETY: `self.ppi`, `parallel_cpi[cur_idx]`, `parallel_frames_data`, and `lookahead` are valid.
                unsafe {
                    let cur = (*self.ppi).parallel_cpi[cur_idx];
                    let cd = &mut (*self.ppi).parallel_frames_data[ci];
                    (cd.lib_flags, cd.timestamp_ratio, cd.flush, cd.frame_size) = (lf, tr, fl, 0);
                    if arf_i == 0 {
                        let prev = av1_lookahead_peek((*self.ppi).lookahead, src_i - 1, stage);
                        (
                            (*cur).time_stamps.prev_ts_start,
                            (*cur).time_stamps.prev_ts_end,
                        ) = ((*prev).ts_start, (*prev).ts_end);
                    }
                    if is_ia {
                        (*cur).ref_refresh_index = av1_calc_refresh_idx_for_intnl_arf(cur, pp, ii);
                    }
                    av1_get_ref_frames(
                        fp,
                        ofn,
                        cur,
                        ii,
                        1,
                        (&raw mut (*cur).common.remapped_ref_idx).cast(),
                    );
                    scale_refs_fpmt_raw(cur, used_map);
                }
                *count += 1;
            }
            if stop {
                let last_idx = (*count - 1) as usize;
                self.with_fpmt_cpi(Some(last_idx), |e| {
                    e.with_cpi(|p| *p.do_frame_data_update = true)
                });
            }
            stop
        }

        pub(super) fn init_sc_decisions(&mut self) {
            let vals = self.with_fpmt_cpi(None, |e| {
                e.with_cpi(|p| {
                    (
                        p.features.allow_screen_content_tools,
                        p.features.allow_intrabc,
                        *p.use_screen_content_tools,
                        *p.is_screen_content_type,
                    )
                })
            });
            let n = self.with_ppi(|p| *p.num_fp_contexts as usize);
            for i in 1..n {
                self.with_fpmt_cpi(Some(i), |e| {
                    e.with_cpi(|p| {
                        (
                            p.features.allow_screen_content_tools,
                            p.features.allow_intrabc,
                            *p.use_screen_content_tools,
                            *p.is_screen_content_type,
                        ) = vals
                    })
                });
            }
        }

        pub(super) fn get_global_headers(&mut self) -> *mut aom_fixed_buf_t {
            let mut hb = [0_u8; 512];
            // SAFETY: `self.ppi` and `(*self.ppi).cpi` are valid.
            let (seq_sz, idc, lp, fhc) = unsafe {
                let p = self.ppi;
                (
                    av1_write_sequence_header_obu(
                        &raw mut (*p).seq_params,
                        hb.as_mut_ptr(),
                        hb.len(),
                    ),
                    (*p).seq_params.has_nonzero_operating_point_idc,
                    &raw mut (*p).level_params,
                    &raw mut (*(*p).cpi).frame_header_count,
                )
            };
            let Some(sz) = core::pack_global_header_obu(&mut hb, seq_sz, |b| {
                // SAFETY: `lp` and `fhc` are valid pointers; `b` is a valid writable header buffer.
                unsafe {
                    av1_write_obu_header(
                        lp,
                        fhc,
                        OBU_SEQUENCE_HEADER,
                        idc,
                        false,
                        0,
                        b.as_mut_ptr(),
                    ) as usize
                }
            }) else {
                return ::core::ptr::null_mut();
            };
            // SAFETY: allocates `aom_fixed_buf_t` and `sz` bytes via `malloc`, copying `hb[..sz]`.
            unsafe {
                let gh = malloc(::core::mem::size_of::<aom_fixed_buf_t>()) as *mut aom_fixed_buf_t;
                if gh.is_null() {
                    return ::core::ptr::null_mut();
                }
                (*gh).buf = malloc(sz);
                if (*gh).buf.is_null() {
                    free(gh as *mut _);
                    return ::core::ptr::null_mut();
                }
                ::core::ptr::copy_nonoverlapping(hb.as_ptr(), (*gh).buf as *mut u8, sz);
                (*gh).sz = sz;
                gh
            }
        }
    }

    // SAFETY: `ppi` must be a valid non-null `AV1_PRIMARY` exclusively accessible for `'a`
    // (no concurrent FPMT worker threads are reading/writing `ppi`).
    #[inline]
    unsafe fn project_ppi<'a>(ppi: *mut AV1_PRIMARY) -> PpiParts<'a> {
        PpiParts {
            seq_params: &mut *(&raw mut (*ppi).seq_params),
            p_rc: &mut *(&raw mut (*ppi).p_rc),
            gf_group: &mut *(&raw mut (*ppi).gf_group),
            rtc_ref: &mut *(&raw mut (*ppi).rtc_ref),
            level_params: &mut *(&raw mut (*ppi).level_params),
            fn_ptr: &mut *(&raw mut (*ppi).fn_ptr),
            frame_probs: &mut *(&raw mut (*ppi).frame_probs),
            twopass_bits_left_ref: &mut *(&raw mut (*ppi).twopass.bits_left),
            filter_level: &mut *(&raw mut (*ppi).filter_level),
            filter_level_u: &mut *(&raw mut (*ppi).filter_level_u),
            filter_level_v: &mut *(&raw mut (*ppi).filter_level_v),
            mv_stats: &mut *(&raw mut (*ppi).mv_stats),
            ts_start_last_show_frame: &mut *(&raw mut (*ppi).ts_start_last_show_frame),
            ts_end_last_show_frame: &mut *(&raw mut (*ppi).ts_end_last_show_frame),
            use_svc: &mut *(&raw mut (*ppi).use_svc),
            b_calculate_psnr: &mut *(&raw mut (*ppi).b_calculate_psnr),
            lap_enabled: &mut *(&raw mut (*ppi).lap_enabled),
            seq_params_locked: &mut *(&raw mut (*ppi).seq_params_locked),
            number_spatial_layers: &mut *(&raw mut (*ppi).number_spatial_layers),
            number_temporal_layers: &mut *(&raw mut (*ppi).number_temporal_layers),
            buffer_removal_time_present: &mut *(&raw mut (*ppi).buffer_removal_time_present),
            frames_left: &mut *(&raw mut (*ppi).frames_left),
            num_fp_contexts: &mut *(&raw mut (*ppi).num_fp_contexts),
            fb_of_context_type: &mut *(&raw mut (*ppi).fb_of_context_type),
            valid_gm_model_found: &mut *(&raw mut (*ppi).valid_gm_model_found),
            ref_frame_map_copy: &mut *(&raw mut (*ppi).ref_frame_map_copy),
        }
    }

    // SAFETY: `cpi` must be a valid non-null `AV1_COMP` with valid `common.buffer_pool`.
    #[inline]
    unsafe fn scale_refs_fpmt_raw(cpi: *mut AV1_COMP, used_map: &mut i32) {
        let (cm, pool, ns) = (
            &raw const (*cpi).common,
            (*cpi).common.buffer_pool,
            has_no_stats_stage(cpi) == 0,
        );
        for rf in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
            let slot = (rf - 1) as usize;
            if (*cpi).ref_frame_flags & av1_ref_frame_flag_list[rf as usize] as i32 != 0 {
                let r0 = get_ref_frame_yv12_buf(cm, rf as MV_REFERENCE_FRAME);
                if r0.is_null() {
                    (*cpi).scaled_ref_buf[slot] = ::core::ptr::null_mut();
                    continue;
                }
                let (rw, rh, ..) = yv12_info(&*r0);
                assert_enc_cond(
                    rw == (*cm).width && rh == (*cm).height,
                    c"ref->y_crop_width == cm->width && ref->y_crop_height == cm->height",
                    c"upstream/aom/av1/encoder/encoder.c",
                    5549,
                    c"scale_references_fpmt",
                );
                let buf = get_ref_frame_buf(cm, rf as MV_REFERENCE_FRAME);
                (*cpi).scaled_ref_buf[slot] = buf;
                for i in 0..(*pool).num_frame_bufs as i32 {
                    if (*pool).frame_bufs.offset(i as isize) == buf {
                        *used_map |= 1 << i;
                    }
                }
            } else if ns {
                (*cpi).scaled_ref_buf[slot] = ::core::ptr::null_mut();
            }
        }
    }

    pub(super) enum CfgCall<'b> {
        GetTileLimits,
        CalcTileCols,
        CalcTileRows,
        UpdateFrameSizePre,
        ReallocSegMaps(i32, i32),
        AllocSsimFactors(usize),
        UpdateFg(&'b AV1EncoderConfig),
        ChangeConfigInitBufs,
        ResetSegHpAndFramerate,
        FreeBeforeResizeRealloc,
        AllocCompressorData,
        ReallocCyclicRefreshMaps(i32, i32),
        UpdateLayerCtxChangeConfig(i64),
        CheckResetRcFlag,
        LinkTdCounts,
        InitSfIdentityAndNoise,
        CreateCompAllocFc(bool),
        RcInit,
        CreateCompFinish(&'b AV1EncoderConfig, i32, usize),
        CreateCompInitQuantLpfLr,
        SetupInitialWidth,
        InternalError(aom_codec_err_t, &'static [u8]),
        SetError(aom_codec_err_t, &'static [u8]),
        AllocMbModeInfo,
        InitNoiseEstimate,
        SetFrameSizeBuffersAndRefs,
        SourceLastTl0IfNeeded,
        PerFrameScratch,
        DisableRoiSeg,
    }

    pub(super) enum EncCall<'b> {
        SetTargetRate,
        SyncRdmult,
        PickFilterLevel,
        ApplyLpfMt,
        SaveLrBoundary(i32),
        CdefSearch,
        CdefApply(i32, i32),
        SuperresPostEncode,
        PickLr,
        ApplyLr(i32),
        ExtendPlaneRow(i32),
        UpdateRateCorr(i32),
        RegulateQ(i32, i32),
        InitLevelInfo,
        TrySmoothBufUnderOver,
        ScaleHighQ(i32),
        SetSizeIndependentVarsRest,
        SaveAllCtx,
        RestoreAllCtx,
        SetupFrameSizeAndPrev,
        SetupFrameSizeOnly,
        SetMvSearchParams,
        SetupQuantAndFrame(i32, bool, bool),
        ApplyMapsAndSeg(bool),
        PickHighPrecMv(i32),
        EncodeFrame,
        UpdateMotionStat,
        AdjustGfRefreshQpRt,
        CacheScaledLastSource,
        SetupInterpMask,
        SuperresInRecodeAllowed,
        DetermineScTools(i32),
        EncodeFrameAndMvStats(bool, i32),
        FinalizeFrame,
        CopySeqToCurBuf,
        SetPostprocDefaults,
        SetFilmGrainRand,
        RecordDuckyPsnr(usize),
        HasSource,
        PrepareFrameToDataRate,
        SetSframeGfUpdate,
        FinishShowExisting(usize),
        PreEncodeSetupAndDrop,
        FinishFrameToDataRate(i32),
        SetFrameInputPtrs(&'b EncodeFrameInput),
        SavePrevGopArfIfReady,
        RunFirstPass(i64),
        ApplyDenoise(&'b YV12_BUFFER_CONFIG, i64, i64),
        LookaheadPush(&'b YV12_BUFFER_CONFIG, i64, i64, i32, aom_enc_frame_flags_t),
        AssignRefreshRefs(i32),
        GeneratePsnrPacket,
        LookaheadPop(i32),
        PostEncodeGmAndStats,
        PostEncodeFpmtPreRefresh,
        PostEncodeRcUpdate(u64),
        UpdateLevelInfo(usize, i64, i64),
        TwopassPostencodeUpdate,
        UpdateFbAndRcCounts,
        SvcUpdateRefreshed,
        SaveLayerContext,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum PpiMode {
        None,
        Shared,
        Exclusive,
    }

    pub(super) struct EncEnv<'a> {
        cpi: *mut AV1_COMP,
        _m: ::core::marker::PhantomData<&'a mut ()>,
    }

    impl<'a> EncEnv<'a> {
        // SAFETY:
        // - `cpi` must point to a valid, initialized `AV1_COMP` exclusively owned by this
        //   thread for the duration `'a`.
        // - `(*cpi).ppi` (when non-null) may be shared concurrently across FPMT worker
        //   threads; shared read-only fields projected by `with_cpi_ppi` must remain
        //   immutable while workers run, and `with_cpi_ppi_mut` may only be reached on
        //   single-threaded paths (config/init/keyframe/S-frame/CBR-drop/post-encode).
        #[inline]
        pub(super) unsafe fn new(cpi: *mut AV1_COMP) -> Self {
            Self {
                cpi,
                _m: ::core::marker::PhantomData,
            }
        }

        #[inline]
        fn with_cpi_mode<R>(
            &mut self,
            mode: PpiMode,
            f: impl FnOnce(&mut EncParts<'_>, Option<&mut PpiParts<'_>>) -> R,
        ) -> R {
            // SAFETY: `self.cpi` is an exclusively-owned `AV1_COMP` per `EncEnv::new`;
            // every projected `AV1_COMP` / `AV1_COMMON` field is strictly disjoint.
            // `(*cpi).ppi` is untouched for `PpiMode::None`, projected as shared `&`
            // references to immutable fields for `PpiMode::Shared` (safe under concurrent
            // FPMT workers), and projected exclusively for `PpiMode::Exclusive` (only on
            // single-threaded paths).
            let (mut parts, mut ppi_mut) = unsafe {
                let (cpi, cm) = (self.cpi, &raw mut (*self.cpi).common);
                let ppi_ptr = (*cpi).ppi;
                let (ppi_read, ppi_mut) = match mode {
                    PpiMode::None => (None, None),
                    PpiMode::Shared => (
                        (!ppi_ptr.is_null()).then(|| PpiRead {
                            seq_params: &*(&raw const (*ppi_ptr).seq_params),
                            p_rc: &*(&raw const (*ppi_ptr).p_rc),
                            gf_group: &*(&raw const (*ppi_ptr).gf_group),
                            rtc_ref: &*(&raw const (*ppi_ptr).rtc_ref),
                            level_params: &*(&raw const (*ppi_ptr).level_params),
                            use_svc: &*(&raw const (*ppi_ptr).use_svc),
                            b_calculate_psnr: &*(&raw const (*ppi_ptr).b_calculate_psnr),
                            b_freeze_internal_state: &*(&raw const (*ppi_ptr)
                                .b_freeze_internal_state),
                            lap_enabled: &*(&raw const (*ppi_ptr).lap_enabled),
                            seq_params_locked: &*(&raw const (*ppi_ptr).seq_params_locked),
                            number_spatial_layers: &*(&raw const (*ppi_ptr).number_spatial_layers),
                            number_temporal_layers: &*(&raw const (*ppi_ptr)
                                .number_temporal_layers),
                            ref_frame_map_copy: &*(&raw const (*ppi_ptr).ref_frame_map_copy),
                            num_workers: &*(&raw const (*ppi_ptr).p_mt_info.num_workers),
                        }),
                        None,
                    ),
                    PpiMode::Exclusive => {
                        (None, (!ppi_ptr.is_null()).then(|| project_ppi(ppi_ptr)))
                    }
                };
                let parts = EncParts {
                    ppi: ppi_read,
                    oxcf: &mut *(&raw mut (*cpi).oxcf),
                    rc: &mut *(&raw mut (*cpi).rc),
                    svc: &mut *(&raw mut (*cpi).svc),
                    sf: &mut *(&raw mut (*cpi).sf),
                    roi: &mut *(&raw mut (*cpi).roi),
                    active_map: &mut *(&raw mut (*cpi).active_map),
                    ext_flags: &mut *(&raw mut (*cpi).ext_flags),
                    refresh_frame: &mut *(&raw mut (*cpi).refresh_frame),
                    gm_search_done: &mut *(&raw mut (*cpi).gm_info.search_done),
                    mv_stats: &mut *(&raw mut (*cpi).mv_stats),
                    frame_info: &mut *(&raw mut (*cpi).frame_info),
                    frame_index_set: &mut *(&raw mut (*cpi).frame_index_set),
                    time_stamps: &mut *(&raw mut (*cpi).time_stamps),
                    force_intpel_info: &mut *(&raw mut (*cpi).force_intpel_info),
                    enc_quant_dequant_params: &mut *(&raw mut (*cpi).enc_quant_dequant_params),
                    resize_pending_params: &mut *(&raw mut (*cpi).resize_pending_params),
                    mt_info: &mut *(&raw mut (*cpi).mt_info),
                    ducky_encode_info: &mut *(&raw mut (*cpi).ducky_encode_info),
                    features: &mut *(&raw mut (*cm).features),
                    current_frame: &mut *(&raw mut (*cm).current_frame),
                    seg: &mut *(&raw mut (*cm).seg),
                    lf: &mut *(&raw mut (*cm).lf),
                    tiles: &mut *(&raw mut (*cm).tiles),
                    delta_q_info: &mut *(&raw mut (*cm).delta_q_info),
                    mi_params: &mut *(&raw mut (*cm).mi_params),
                    rst_info: &mut *(&raw mut (*cm).rst_info),
                    remapped_ref_idx: &mut *(&raw mut (*cm).remapped_ref_idx),
                    ref_frame_id: &mut *(&raw mut (*cm).ref_frame_id),
                    ref_frame_map: &mut *(&raw mut (*cm).ref_frame_map),
                    global_motion: &mut *(&raw mut (*cm).global_motion),
                    quant_params: &mut *(&raw mut (*cm).quant_params),
                    film_grain_params: &mut *(&raw mut (*cm).film_grain_params),
                    mv_search_params: &mut *(&raw mut (*cpi).mv_search_params),
                    rd_mult_base: &*(&raw const (*cpi).rd.RDMULT),
                    num_tg: &mut *(&raw mut (*cpi).num_tg),
                    twopass_frame: &mut *(&raw mut (*cpi).twopass_frame),
                    consec_zero_mv_alloc_size: &mut *(&raw mut (*cpi).consec_zero_mv_alloc_size),
                    ssim_rdmult_alloc_len: &mut *(&raw mut (*cpi).ssim_rdmult_alloc_len),
                    ref_refresh_index: &mut *(&raw mut (*cpi).ref_refresh_index),
                    refresh_idx_available: &mut *(&raw mut (*cpi).refresh_idx_available),
                    ref_idx_to_skip: &mut *(&raw mut (*cpi).ref_idx_to_skip),
                    width: &mut *(&raw mut (*cm).width),
                    height: &mut *(&raw mut (*cm).height),
                    render_width: &mut *(&raw mut (*cm).render_width),
                    render_height: &mut *(&raw mut (*cm).render_height),
                    show_frame: &mut *(&raw mut (*cm).show_frame),
                    showable_frame: &mut *(&raw mut (*cm).showable_frame),
                    show_existing_frame: &mut *(&raw mut (*cm).show_existing_frame),
                    superres_scale_denominator: &mut *(&raw mut (*cm).superres_scale_denominator),
                    superres_upscaled_width: &mut *(&raw mut (*cm).superres_upscaled_width),
                    superres_upscaled_height: &mut *(&raw mut (*cm).superres_upscaled_height),
                    current_frame_id: &mut *(&raw mut (*cm).current_frame_id),
                    spatial_layer_id: &mut *(&raw mut (*cm).spatial_layer_id),
                    temporal_layer_id: &mut *(&raw mut (*cm).temporal_layer_id),
                    superres_mode: &mut *(&raw mut (*cpi).superres_mode),
                    ambient_err: &mut *(&raw mut (*cpi).ambient_err),
                    num_frame_recode: &mut *(&raw mut (*cpi).num_frame_recode),
                    speed: &mut *(&raw mut (*cpi).speed),
                    do_border_pad: &mut *(&raw mut (*cpi).do_border_pad),
                    do_frame_data_update: &mut *(&raw mut (*cpi).do_frame_data_update),
                    is_dropped_frame: &mut *(&raw mut (*cpi).is_dropped_frame),
                    use_ducky_encode: &mut *(&raw mut (*cpi).use_ducky_encode),
                    alloc_pyramid: &mut *(&raw mut (*cpi).alloc_pyramid),
                    data_alloc_width: &mut *(&raw mut (*cpi).data_alloc_width),
                    data_alloc_height: &mut *(&raw mut (*cpi).data_alloc_height),
                    frame_size_related_setup_done: &mut *(&raw mut (*cpi)
                        .frame_size_related_setup_done),
                    initial_mbs: &mut *(&raw mut (*cpi).initial_mbs),
                    use_screen_content_tools: &mut *(&raw mut (*cpi).use_screen_content_tools),
                    is_screen_content_type: &mut *(&raw mut (*cpi).is_screen_content_type),
                    rt_reduce_num_ref_buffers: &mut *(&raw mut (*cpi).rt_reduce_num_ref_buffers),
                    ref_frame_flags: &mut *(&raw mut (*cpi).ref_frame_flags),
                    gf_frame_index: &mut *(&raw mut (*cpi).gf_frame_index),
                    existing_fb_idx_to_show: &mut *(&raw mut (*cpi).existing_fb_idx_to_show),
                    frames_since_last_update: &mut *(&raw mut (*cpi).frames_since_last_update),
                    last_frame_type: &mut *(&raw mut (*cpi).last_frame_type),
                    scaled_last_source_available: &mut *(&raw mut (*cpi)
                        .scaled_last_source_available),
                    framerate: &mut *(&raw mut (*cpi).framerate),
                    src_sad_blk_alloc_size: &mut *(&raw mut (*cpi).src_sad_blk_alloc_size),
                    palette_pixel_num: &mut *(&raw mut (*cpi).palette_pixel_num),
                    compressor_stage: &mut *(&raw mut (*cpi).compressor_stage),
                    do_update_frame_probs_txtype: &mut *(&raw mut (*cpi)
                        .do_update_frame_probs_txtype),
                    do_update_frame_probs_obmc: &mut *(&raw mut (*cpi).do_update_frame_probs_obmc),
                    do_update_frame_probs_warp: &mut *(&raw mut (*cpi).do_update_frame_probs_warp),
                    do_update_frame_probs_interpfilter: &mut *(&raw mut (*cpi)
                        .do_update_frame_probs_interpfilter),
                    do_update_vbr_bits_off_target_fast: &mut *(&raw mut (*cpi)
                        .do_update_vbr_bits_off_target_fast),
                };
                (parts, ppi_mut)
            };
            f(&mut parts, ppi_mut.as_mut())
        }

        #[inline]
        pub(super) fn with_cpi<R>(&mut self, f: impl FnOnce(&mut EncParts<'_>) -> R) -> R {
            self.with_cpi_mode(PpiMode::None, |p, _| f(p))
        }

        #[inline]
        pub(super) fn with_cpi_ppi<R>(&mut self, f: impl FnOnce(&mut EncParts<'_>) -> R) -> R {
            self.with_cpi_mode(PpiMode::Shared, |p, _| f(p))
        }

        #[inline]
        pub(super) fn with_cpi_ppi_mut<R>(
            &mut self,
            f: impl FnOnce(&mut EncParts<'_>, Option<&mut PpiParts<'_>>) -> R,
        ) -> R {
            self.with_cpi_mode(PpiMode::Exclusive, f)
        }

        #[inline]
        fn raw_alloc(&mut self, slot: u8, idx: usize, kind: AllocKind, id: usize) {
            let nl: *mut *mut ::core::ffi::c_void = ::core::ptr::null_mut();
            // SAFETY: `self.cpi` and its error jump scope are valid per `EncEnv`.
            unsafe {
                let (c, cm) = (self.cpi, &raw mut (*self.cpi).common);
                let (err, td) = ((*cm).error, &raw mut (*c).td);
                let (x, xd) = (&raw mut (*td).mb, &raw mut (*td).mb.e_mbd);
                let (dst, mir, mode) = match slot {
                    0 => (vp(&raw mut (*c).enc_seg.map), nl, 1),
                    1 => (vp(&raw mut (*c).active_map.map), nl, 1),
                    2 => (vp(&raw mut (*(*c).ppi).level_params.level_info[idx]), nl, 2),
                    3 => (vp(&raw mut (*x).palette_buffer), nl, 2),
                    4 => (
                        vp(&raw mut (*x).tmp_conv_dst),
                        vp(&raw mut (*xd).tmp_conv_dst),
                        2,
                    ),
                    5 => (
                        vp(&raw mut (*x).tmp_pred_bufs[idx]),
                        vp(&raw mut (*xd).tmp_obmc_bufs[idx]),
                        2,
                    ),
                    6 => (
                        vp(&raw mut (*x).upsample_pred),
                        vp(&raw mut (*xd).tmp_upsample_pred),
                        2,
                    ),
                    7 => (
                        vp(&raw mut (*td).mv_costs_alloc),
                        vp(&raw mut (*x).mv_costs),
                        0,
                    ),
                    8 => (vp(&raw mut (*(*c).cyclic_refresh).map), nl, 1),
                    9 => {
                        let lc = (*c).svc.layer_context.offset(idx as isize);
                        (*lc).sb_index = 0;
                        (*lc).actual_num_seg1_blocks = 0;
                        (*lc).actual_num_seg2_blocks = 0;
                        (*lc).counter_encode_maxq_scene_change = 0;
                        (vp(&raw mut (*lc).map), nl, 1)
                    }
                    10 if idx == 0 => (vp(&raw mut (*cm).fc), nl, 3),
                    10 => (vp(&raw mut (*cm).default_frame_context), nl, 3),
                    11 => (
                        vp(&raw mut (*x).intrabc_hash_info.hash_value_buffer[idx]),
                        nl,
                        0,
                    ),
                    12 => (
                        vp(&raw mut (*c).consec_zero_mv),
                        nl,
                        if idx == 2 { 4 } else { u8::from(idx != 0) },
                    ),
                    13 => (vp(&raw mut (*c).ssim_rdmult_scaling_factors), nl, 1),
                    14 => (vp(&raw mut (*c).tpl_rdmult_scaling_factors), nl, 0),
                    15 => (
                        vp(&raw mut (*td).pixel_gradient_info),
                        vp(&raw mut (*x).pixel_gradient_info),
                        2,
                    ),
                    16 => (
                        vp(&raw mut (*td).src_var_info_of_4x4_sub_blocks),
                        vp(&raw mut (*x).src_var_info_of_4x4_sub_blocks),
                        2,
                    ),
                    _ => {
                        if !(*td).vt64x64.is_null() && idx as i32 != (*td).num_64x64_blocks {
                            aom_free((*td).vt64x64 as *mut _);
                            (*td).vt64x64 = ::core::ptr::null_mut();
                        }
                        (vp(&raw mut (*td).vt64x64), nl, 2)
                    }
                };
                if mode == 1 || mode == 4 {
                    aom_free(*dst);
                    *dst = ::core::ptr::null_mut();
                    if !mir.is_null() {
                        *mir = ::core::ptr::null_mut();
                    }
                }
                if mode != 2 || (*dst).is_null() {
                    let p: *mut ::core::ffi::c_void = checked_alloc(err, kind, id);
                    if mode == 3 {
                        memset(p, 0, ::core::mem::size_of::<FRAME_CONTEXT>());
                    } else if let (4, AllocKind::Malloc(n)) = (mode, kind) {
                        memset(p, 0, n);
                    }
                    *dst = p;
                    if slot >= 17 {
                        (*td).num_64x64_blocks = idx as i32;
                    }
                }
                if !mir.is_null() {
                    *mir = *dst;
                }
            }
        }

        #[inline]
        fn raw_cfg(
            &mut self,
            k: u8,
            a: i64,
            b: usize,
            o: Option<&AV1EncoderConfig>,
            msg: &'static [u8],
        ) -> i32 {
            // SAFETY: `self.cpi` and its nested buffers/error jump scope are valid per `EncEnv`.
            unsafe {
                let (cpi, cm) = (self.cpi, &raw mut (*self.cpi).common);
                let (seq, mip, xd, err) = (
                    (*cm).seq_params,
                    &raw mut (*cm).mi_params,
                    &raw mut (*cpi).td.mb.e_mbd,
                    (*cm).error,
                );
                let (w, h, np) = ((*cm).width, (*cm).height, av1_num_planes(cm));
                match k {
                    0 => av1_get_tile_limits(cm),
                    1 => av1_calculate_tile_cols(
                        seq,
                        (*mip).mi_rows,
                        (*mip).mi_cols,
                        &raw mut (*cm).tiles,
                    ),
                    2 => av1_calculate_tile_rows(seq, (*mip).mi_rows, &raw mut (*cm).tiles),
                    3 => ((*mip).set_mb_mi).expect("non-null")(
                        mip,
                        w,
                        h,
                        (*cpi).sf.part_sf.default_min_partition_size,
                    ),
                    4 => {
                        let qp = &*(&raw const (*cm).quant_params);
                        for i in 0..np as usize {
                            let pl = &raw mut (*xd).plane[i];
                            core::copy_macroblockd_plane_quant(
                                (*pl).plane_type,
                                i,
                                &mut *(&raw mut (*pl).seg_dequant_QTX),
                                &mut *(&raw mut (*pl).seg_iqmatrix),
                                qp,
                            );
                        }
                        ((*xd).mi_stride, (*xd).error_info) = ((*mip).mi_stride, err);
                        cfl_init(&raw mut (*xd).cfl, seq);
                        if a != 0 {
                            set_sb_size(
                                seq,
                                av1_select_sb_size(&raw const (*cpi).oxcf, w, h, b as i32),
                            );
                        }
                    }
                    5 => {
                        if !(*cpi).cyclic_refresh.is_null() {
                            av1_cyclic_refresh_free((*cpi).cyclic_refresh);
                            (*cpi).cyclic_refresh = ::core::ptr::null_mut();
                        }
                        assert_enc_cond(
                            (*err).setjmp != 0,
                            c"((cm)->error)->setjmp",
                            c"upstream/aom/av1/encoder/encoder_alloc.h",
                            126,
                            c"realloc_segmentation_maps",
                        );
                        (*cpi).cyclic_refresh = av1_cyclic_refresh_alloc(a as i32, b as i32);
                        if (*cpi).cyclic_refresh.is_null() {
                            checked_alloc::<u8>(err, AllocKind::Malloc(usize::MAX), 2);
                        }
                    }
                    6 => av1_update_film_grain_parameters(cpi, o.unwrap()),
                    7 => {
                        ((*xd).bd, (*xd).global_motion) = (
                            (*seq).bit_depth as i32,
                            (&raw mut (*cm).global_motion).cast(),
                        );
                        if a != 0 && (*cpi).td.mb.comp_rd_buffer.pred0.is_null() {
                            alloc_compound_type_rd_buffers(
                                err,
                                &raw mut (*cpi).td.mb.comp_rd_buffer,
                            );
                        }
                    }
                    8 => {
                        av1_reset_segment_features(cm);
                        av1_set_high_precision_mv(cpi, 1, 0);
                        av1_new_framerate(cpi, (*cpi).framerate);
                    }
                    9 => {
                        av1_free_context_buffers(cm);
                        av1_free_shared_coeff_buffer(&raw mut (*cpi).td.shared_coeff_buf);
                        av1_free_sms_tree(&raw mut (*cpi).td);
                        av1_free_pmc((*cpi).td.firstpass_ctx, np);
                        (*cpi).td.firstpass_ctx = ::core::ptr::null_mut();
                    }
                    10 => {
                        if a != 0 {
                            av1_alloc_txb_buf(cpi);
                        }
                        aom_free((*cpi).td.mv_costs_alloc as *mut _);
                        (*cpi).td.mv_costs_alloc = ::core::ptr::null_mut();
                        av1_setup_shared_coeff_buffer(
                            seq,
                            &raw mut (*cpi).td.shared_coeff_buf,
                            err,
                        );
                        if av1_setup_sms_tree(cpi, &raw mut (*cpi).td) != 0 {
                            aom_internal_error(err, AOM_CODEC_MEM_ERROR, ERR_SMS.as_ptr().cast());
                        }
                        (*cpi).td.firstpass_ctx =
                            av1_alloc_pmc(cpi, BLOCK_16X16, &raw mut (*cpi).td.shared_coeff_buf);
                        if (*cpi).td.firstpass_ctx.is_null() {
                            aom_internal_error(err, AOM_CODEC_MEM_ERROR, ERR_PMC.as_ptr().cast());
                        }
                    }
                    11 => av1_update_layer_context_change_config(cpi, a),
                    12 => check_reset_rc_flag(cpi),
                    13 => (*cpi).td.counts = &raw mut (*cpi).counts,
                    14 => av1_setup_scale_factors_for_frame(&raw mut (*cm).sf_identity, 1, 1, 1, 1),
                    15 => {
                        (*mip).free_mi = Some(enc_free_mi);
                        (*mip).setup_mi = Some(enc_setup_mi);
                        (*mip).set_mb_mi = Some(if a != 0 {
                            stat_stage_set_mb_mi
                        } else {
                            enc_set_mb_mi
                        });
                    }
                    16 => {
                        av1_rc_init(&raw const (*cpi).oxcf, &raw mut (*cpi).rc);
                        (*cpi).tile_data = ::core::ptr::null_mut();
                        (*cpi).last_show_frame_buf = ::core::ptr::null_mut();
                    }
                    17 => {
                        let fpi = &raw mut (*(*cpi).ppi).twopass.firstpass_info;
                        if a == 0 {
                            let sb = o.unwrap().twopass_stats_in.buf as *mut FIRSTPASS_STATS;
                            let sc = (*(*cpi).ppi).twopass.stats_buf_ctx;
                            (
                                (*sc).stats_in_start,
                                (*cpi).twopass_frame.stats_in,
                                (*sc).stats_in_end,
                            ) = (sb, sb, sb.offset(b as isize - 1));
                            av1_firstpass_info_init(fpi, sb, b as i32 - 1);
                            av1_init_second_pass(cpi);
                        } else {
                            av1_firstpass_info_init(fpi, ::core::ptr::null_mut(), 0);
                            av1_init_single_pass_lap(cpi);
                        }
                    }
                    18 => {
                        if a != 0 {
                            alloc_obmc_buffers(&raw mut (*cpi).td.mb.obmc_buffer, err);
                        }
                        (*cpi).td.mb.intrabc_hash_info.crc_initialized = 0;
                        (*cpi).mb_weber_stats = ::core::ptr::null_mut();
                        (*cpi).mb_delta_q = ::core::ptr::null_mut();
                        (*cpi).second_pass_log_stream = ::core::ptr::null_mut();
                    }
                    19 => {
                        av1_set_speed_features_framesize_independent(cpi, a as i32);
                        av1_set_speed_features_framesize_dependent(cpi, a as i32);
                    }
                    20 => {
                        av1_init_quantizer(
                            &raw mut (*cpi).enc_quant_dequant_params,
                            &raw mut (*cm).quant_params,
                            (*seq).bit_depth,
                            (*cpi).oxcf.algo_cfg.sharpness,
                        );
                        av1_qm_init(&raw mut (*cm).quant_params, np);
                        av1_loop_filter_init(cm);
                        av1_loop_restoration_precal();
                    }
                    21 => {
                        if a != 0 && !av1_tf_info_alloc(&raw mut (*(*cpi).ppi).tf_info, cpi) {
                            return 1;
                        }
                        if !(*cm).cur_frame.is_null() {
                            (*(*cm).cur_frame).ref_count -= 1;
                            (*cm).cur_frame = ::core::ptr::null_mut();
                        }
                        for i in 0..REF_FRAMES as usize {
                            if !(*cm).ref_frame_map[i].is_null() {
                                (*(*cm).ref_frame_map[i]).ref_count -= 1;
                                (*cm).ref_frame_map[i] = ::core::ptr::null_mut();
                            }
                        }
                        #[cfg(debug_assertions)]
                        for i in 0..(*(*cm).buffer_pool).num_frame_bufs as isize {
                            let rc = (*(*(*cm).buffer_pool).frame_bufs.offset(i)).ref_count;
                            assert_enc_cond(
                                rc == 0,
                                c"pool->frame_bufs[i].ref_count == 0",
                                c"upstream/aom/av1/encoder/encoder.c",
                                2570,
                                c"init_ref_frame_bufs",
                            );
                        }
                    }
                    22 => aom_internal_error(err, a as aom_codec_err_t, msg.as_ptr().cast()),
                    23 => aom_set_error(err, a as aom_codec_err_t, msg.as_ptr().cast()),
                    24 => alloc_mb_mode_info_buffers(cpi),
                    25 => av1_noise_estimate_init(&raw mut (*cpi).noise_estimate, w, h),
                    26 => {
                        alloc_frame_mvs(cm, (*cm).cur_frame);
                        let ac = &raw mut (*cm).above_contexts;
                        let nr = (*ac).num_planes < np
                            || (*ac).num_mi_cols < (*mip).mi_cols
                            || (*ac).num_tile_rows < (*cm).tiles.rows;
                        if nr {
                            av1_free_above_context_buffers(ac);
                            if av1_alloc_above_context_buffers(
                                ac,
                                (*cm).tiles.rows,
                                (*mip).mi_cols,
                                np,
                            ) != 0
                            {
                                return 1;
                            }
                        }
                        let bp = av1_get_enc_border_size(
                            av1_is_resize_needed(&raw const (*cpi).oxcf),
                            a & 2 != 0,
                            (*seq).sb_size,
                        );
                        (*cpi).oxcf.border_in_pixels = bp;
                        let (sx, sy, hb, al, py) = (
                            (*seq).subsampling_x,
                            (*seq).subsampling_y,
                            (*seq).use_highbitdepth as i32,
                            (*cm).features.byte_alignment,
                            (*cpi).alloc_pyramid,
                        );
                        let (z0, z1, fb) = (
                            ::core::ptr::null_mut(),
                            ::core::ptr::null_mut(),
                            &raw mut (*(*cm).cur_frame).buf,
                        );
                        if aom_realloc_frame_buffer(
                            fb, w, h, sx, sy, hb, bp, al, z0, None, z1, py, 0,
                        ) != 0
                        {
                            return 2;
                        }
                        if a & 1 != 0 {
                            av1_init_cdef_worker(cpi);
                        }
                        if b & 1 != 0 {
                            av1_alloc_restoration_buffers(cm, b & 2 != 0);
                            if b & 4 != 0 {
                                av1_init_lr_mt_buffers(cpi);
                            }
                        }
                    }
                    27 => {
                        let buf = get_ref_frame_buf(cm, a as MV_REFERENCE_FRAME);
                        if !buf.is_null() {
                            let (sf, (rw, rh, ..)) = (
                                get_ref_scale_factors(cm, a as MV_REFERENCE_FRAME),
                                yv12_info(&(*buf).buf),
                            );
                            av1_setup_scale_factors_for_frame(sf, rw, rh, w, h);
                            if av1_is_scaled(sf) != 0 {
                                aom_extend_frame_borders_c(&raw mut (*buf).buf, np);
                            }
                            return av1_is_valid_scale(sf);
                        }
                    }
                    28 => {
                        let (tl0, o) = (&raw mut (*cpi).svc.source_last_TL0, &(*cpi).oxcf);
                        let (tw, th, ..) = yv12_info(&*tl0);
                        let (dw, dh, sx, sy, hb, bp, al) = (
                            o.frm_dim_cfg.width,
                            o.frm_dim_cfg.height,
                            (*seq).subsampling_x,
                            (*seq).subsampling_y,
                            (*seq).use_highbitdepth as i32,
                            o.border_in_pixels,
                            (*cm).features.byte_alignment,
                        );
                        let sf = (*(*cpi).source).flags;
                        if yv12_needs_realloc(
                            (*tl0).buffer_alloc_sz,
                            tw,
                            th,
                            (*tl0).subsampling_x,
                            (*tl0).subsampling_y,
                            (*tl0).flags,
                            dw,
                            dh,
                            sx,
                            sy,
                            sf,
                        ) {
                            return aom_alloc_frame_buffer(
                                tl0, dw, dh, sx, sy, hb, bp, al, false, 0,
                            );
                        }
                    }
                    29 => {
                        return i32::from(is_gradient_caching_for_hog_enabled(cpi))
                            | (i32::from(is_src_var_for_4x4_sub_blocks_caching_enabled(cpi)) << 1)
                    }
                    31 => {
                        av1_setup_scale_factors_for_frame(&raw mut (*cm).sf_identity, w, h, w, h);
                        set_ref_ptrs(
                            cm,
                            xd,
                            LAST_FRAME as MV_REFERENCE_FRAME,
                            LAST_FRAME as MV_REFERENCE_FRAME,
                        );
                    }
                    _ => av1_disable_segmentation(&raw mut (*cm).seg),
                }
                0
            }
        }

        #[inline]
        pub(super) fn call_cfg(&mut self, op: CfgCall<'_>) -> i32 {
            match op {
                CfgCall::GetTileLimits => self.raw_cfg(0, 0, 0, None, b""),
                CfgCall::CalcTileCols => self.raw_cfg(1, 0, 0, None, b""),
                CfgCall::CalcTileRows => self.raw_cfg(2, 0, 0, None, b""),
                CfgCall::UpdateFrameSizePre => {
                    self.raw_cfg(3, 0, 0, None, b"");
                    let (ul, nsl) = self.with_cpi_ppi(|p| {
                        let pp = p.ppi.as_ref().unwrap();
                        (
                            *pp.seq_params_locked == 0,
                            *pp.number_spatial_layers as usize,
                        )
                    });
                    self.raw_cfg(4, i64::from(ul), nsl, None, b"")
                }
                CfgCall::ReallocSegMaps(mr, mc) => {
                    let sz = (mr * mc) as usize;
                    self.raw_alloc(0, 0, AllocKind::Calloc(sz, 1), 1);
                    self.raw_cfg(5, i64::from(mr), mc as usize, None, b"");
                    self.raw_alloc(1, 0, AllocKind::Calloc(sz, 1), 3);
                    0
                }
                CfgCall::AllocSsimFactors(n) => {
                    // An allocation failure raises; no length may be left behind then.
                    self.with_cpi(|p| *p.ssim_rdmult_alloc_len = 0);
                    self.raw_alloc(13, 0, AllocKind::Calloc(n, 8), 16);
                    self.with_cpi(|p| *p.ssim_rdmult_alloc_len = n);
                    0
                }
                CfgCall::UpdateFg(o) => self.raw_cfg(6, 0, 0, Some(o), b""),
                CfgCall::ChangeConfigInitBufs => {
                    let (kls, kfm, hbd) = self.with_cpi_ppi(|p| {
                        let pp = p.ppi.as_ref().unwrap();
                        (
                            pp.level_params.keep_level_stats,
                            p.oxcf.kf_cfg.key_freq_max,
                            pp.seq_params.use_highbitdepth as i32,
                        )
                    });
                    self.raw_cfg(7, i64::from(kfm != 0), 0, None, b"");
                    for i in 0..MAX_NUM_OPERATING_POINTS as usize {
                        if (kls >> i) & 1 != 0 {
                            self.raw_alloc(
                                2,
                                i,
                                AllocKind::Calloc(1, ::core::mem::size_of::<AV1LevelInfo>()),
                                4,
                            );
                        }
                    }
                    self.raw_alloc(
                        3,
                        0,
                        AllocKind::Memalign(16, ::core::mem::size_of::<PALETTE_BUFFER>()),
                        5,
                    );
                    self.raw_alloc(
                        4,
                        0,
                        AllocKind::Memalign(
                            32,
                            128 * 128 * ::core::mem::size_of::<CONV_BUF_TYPE>(),
                        ),
                        6,
                    );
                    if kfm != 0 {
                        for i in 0..2 {
                            self.raw_alloc(5, i, AllocKind::Memalign(32, 2 * 3 * 128 * 128), 7);
                        }
                    }
                    self.raw_alloc(
                        6,
                        0,
                        AllocKind::Memalign(16, ((1 + hbd) * 160 * 128) as usize),
                        8,
                    );
                    0
                }
                CfgCall::ResetSegHpAndFramerate => self.raw_cfg(8, 0, 0, None, b""),
                CfgCall::FreeBeforeResizeRealloc => self.raw_cfg(9, 0, 0, None, b""),
                CfgCall::AllocCompressorData => {
                    self.raw_cfg(3, 0, 0, None, b"");
                    let (ns, kfm) = self.with_cpi_ppi(|p| {
                        let lap = *p.ppi.as_ref().unwrap().lap_enabled;
                        (
                            !core::is_stat_generation_stage(p.oxcf.pass, *p.compressor_stage, lap),
                            p.oxcf.kf_cfg.key_freq_max,
                        )
                    });
                    self.raw_cfg(10, i64::from(ns), 0, None, b"");
                    if kfm != 0 {
                        self.raw_alloc(
                            7,
                            0,
                            AllocKind::Calloc(1, ::core::mem::size_of::<MvCosts>()),
                            9,
                        );
                    }
                    0
                }
                CfgCall::ReallocCyclicRefreshMaps(mr, mc) => {
                    let n = (mr * mc) as usize;
                    self.raw_alloc(8, 0, AllocKind::Calloc(n, 1), 10);
                    let (nsl, ntl) = self
                        .with_cpi(|p| (p.svc.number_spatial_layers, p.svc.number_temporal_layers));
                    if nsl > 1 {
                        for sl in 0..nsl {
                            self.raw_alloc(9, (sl * ntl) as usize, AllocKind::Calloc(n, 1), 11);
                        }
                    }
                    0
                }
                CfgCall::UpdateLayerCtxChangeConfig(bw) => self.raw_cfg(11, bw, 0, None, b""),
                CfgCall::CheckResetRcFlag => self.raw_cfg(12, 0, 0, None, b""),
                CfgCall::LinkTdCounts => self.raw_cfg(13, 0, 0, None, b""),
                CfgCall::InitSfIdentityAndNoise => {
                    self.raw_cfg(14, 0, 0, None, b"");
                    self.raw_cfg(25, 0, 0, None, b"")
                }
                CfgCall::CreateCompAllocFc(s) => {
                    self.raw_cfg(15, i64::from(s), 0, None, b"");
                    let sz = ::core::mem::size_of::<FRAME_CONTEXT>();
                    self.raw_alloc(10, 0, AllocKind::Memalign(32, sz), 12);
                    self.raw_alloc(10, 1, AllocKind::Memalign(32, sz), 13);
                    0
                }
                CfgCall::RcInit => self.raw_cfg(16, 0, 0, None, b""),
                CfgCall::CreateCompFinish(oxcf, cz, sn) => {
                    let (cons, lap, kfm) = self.with_cpi_ppi(|p| {
                        let lap = *p.ppi.as_ref().unwrap().lap_enabled;
                        (
                            core::is_stat_consumption_stage(
                                p.oxcf.pass,
                                *p.compressor_stage,
                                lap,
                                p.oxcf.mode,
                            ),
                            lap,
                            p.oxcf.kf_cfg.key_freq_max,
                        )
                    });
                    if cons {
                        let pkts =
                            oxcf.twopass_stats_in.sz / ::core::mem::size_of::<FIRSTPASS_STATS>();
                        self.raw_cfg(17, i64::from(lap), pkts, Some(oxcf), b"");
                    }
                    self.raw_cfg(18, i64::from(kfm != 0), 0, None, b"");
                    for i in 0..2 {
                        self.raw_alloc(11, i, AllocKind::Malloc(4096 * 4), 14);
                    }
                    self.raw_cfg(19, i64::from(oxcf.speed), 0, None, b"");
                    self.raw_alloc(12, 0, AllocKind::Calloc(cz as usize, 1), 15);
                    self.with_cpi(|p| *p.consec_zero_mv_alloc_size = cz);
                    self.call_cfg(CfgCall::AllocSsimFactors(sn));
                    self.raw_alloc(14, 0, AllocKind::Calloc(sn, 8), 17);
                    0
                }
                CfgCall::CreateCompInitQuantLpfLr => self.raw_cfg(20, 0, 0, None, b""),
                CfgCall::SetupInitialWidth => {
                    let (sp, ns) = self.with_cpi_ppi(|p| {
                        let lap = *p.ppi.as_ref().unwrap().lap_enabled;
                        (
                            p.oxcf.speed,
                            !core::is_stat_generation_stage(p.oxcf.pass, *p.compressor_stage, lap),
                        )
                    });
                    self.raw_cfg(19, i64::from(sp), 0, None, b"");
                    if self.raw_cfg(21, i64::from(ns), 0, None, b"") != 0 {
                        return 1;
                    }
                    self.init_motion_estimation();
                    0
                }
                CfgCall::InternalError(c, m) => self.raw_cfg(22, c as i64, 0, None, m),
                CfgCall::SetError(c, m) => self.raw_cfg(23, c as i64, 0, None, m),
                CfgCall::AllocMbModeInfo => self.raw_cfg(24, 0, 0, None, b""),
                CfgCall::InitNoiseEstimate => self.raw_cfg(25, 0, 0, None, b""),
                CfgCall::SetFrameSizeBuffersAndRefs => {
                    let (a_fl, b_fl, io, dr) = self.with_cpi_ppi(|p| {
                        let pp = p.ppi.as_ref().unwrap();
                        let lap = *pp.lap_enabled;
                        let ns =
                            !core::is_stat_generation_stage(p.oxcf.pass, *p.compressor_stage, lap);
                        let lr = core::is_restoration_used(
                            pp.seq_params.enable_restoration,
                            p.features.all_lossless,
                            p.tiles.large_scale,
                        );
                        if lr {
                            let np = if pp.seq_params.monochrome != 0 { 1 } else { 3 };
                            for i in 0..np {
                                p.rst_info[i].frame_restoration_type = RESTORE_NONE;
                            }
                        }
                        let io = p.current_frame.frame_type as i32 == KEY_FRAME as i32
                            || p.current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32;
                        let dr = core::has_no_stats_stage(
                            p.oxcf.pass,
                            *p.compressor_stage,
                            lap,
                            p.oxcf.mode,
                        ) && p.oxcf.rc_cfg.mode as u32 == AOM_CBR as u32
                            && p.svc.spatial_layer_id > 0
                            && p.oxcf.rc_cfg.target_bandwidth == 0;
                        let a_fl =
                            i64::from(ns) | (i64::from(p.oxcf.kf_cfg.key_freq_max == 0) << 1);
                        let b_fl = usize::from(lr)
                            | (usize::from(!p.sf.lpf_sf.disable_sgr_filter) << 1)
                            | (usize::from(*pp.num_workers > 1) << 2);
                        (a_fl, b_fl, io, dr)
                    });
                    let rc = self.raw_cfg(26, a_fl, b_fl, None, b"");
                    if rc == 1 {
                        self.raw_cfg(22, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_CTX);
                    } else if rc == 2 {
                        self.raw_cfg(22, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_FB);
                    }
                    self.init_motion_estimation();
                    let mut vr = 0_i32;
                    for rf in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
                        vr |= self.raw_cfg(27, i64::from(rf), 0, None, b"");
                    }
                    self.raw_cfg(31, 0, 0, None, b"");
                    if !io && vr == 0 && !dr {
                        self.raw_cfg(22, AOM_CODEC_CORRUPT_FRAME as i64, 0, None, ERR_REF);
                    }
                    0
                }
                CfgCall::SourceLastTl0IfNeeded => {
                    let en = self.with_cpi_ppi(|p| {
                        *p.ppi.as_ref().unwrap().use_svc != 0
                            || p.oxcf.rc_cfg.drop_frames_water_mark > 0
                    });
                    if en && self.raw_cfg(28, 0, 0, None, b"") != 0 {
                        self.raw_cfg(22, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_TL0);
                    }
                    0
                }
                CfgCall::PerFrameScratch => {
                    let fl = self.raw_cfg(29, 0, 0, None, b"");
                    let (mono, sb, pst) = self.with_cpi_ppi(|p| {
                        let s = p.ppi.as_ref().unwrap().seq_params;
                        (
                            s.monochrome as usize,
                            s.sb_size,
                            p.sf.part_sf.partition_search_type as i32,
                        )
                    });
                    if fl & 1 != 0 {
                        let pt = (PLANE_TYPES as usize) >> mono;
                        self.raw_alloc(
                            15,
                            0,
                            AllocKind::Malloc(
                                ::core::mem::size_of::<PixelLevelGradientInfo>() * pt * 128 * 128,
                            ),
                            18,
                        );
                    }
                    if fl & 2 != 0 {
                        let n =
                            mi_size_wide[sb as usize] as usize * mi_size_high[sb as usize] as usize;
                        self.raw_alloc(
                            16,
                            0,
                            AllocKind::Malloc(::core::mem::size_of::<Block4x4VarInfo>() * n),
                            19,
                        );
                    }
                    if pst == VAR_BASED_PARTITION as i32 {
                        let n64 = if sb as i32 == BLOCK_64X64 as i32 {
                            1
                        } else {
                            4
                        };
                        self.raw_alloc(
                            17,
                            n64,
                            AllocKind::Malloc(::core::mem::size_of::<VP64x64>() * n64),
                            20,
                        );
                    }
                    0
                }
                CfgCall::DisableRoiSeg => {
                    self.raw_cfg(30, 0, 0, None, b"");
                    self.with_cpi(|p| p.roi.enabled = 0);
                    0
                }
            }
        }

        #[inline]
        #[allow(clippy::too_many_arguments)]
        fn raw_enc(
            &mut self,
            k: u8,
            a: i64,
            b: i64,
            c: i64,
            sd: Option<&YV12_BUFFER_CONFIG>,
            fi: Option<&EncodeFrameInput>,
            fl: aom_enc_frame_flags_t,
        ) -> i32 {
            let (f_mt, f_st): (cdef_init_fb_row_t, cdef_init_fb_row_t) =
                (Some(av1_cdef_init_fb_row_mt), Some(av1_cdef_init_fb_row));
            let (ai, bi, ci) = (a as i32, b as i32, c as i32);
            let sd_p: *const YV12_BUFFER_CONFIG = sd.map_or(::core::ptr::null(), |s| s as *const _);
            // SAFETY: `self.cpi` is an exclusively-owned, initialized `AV1_COMP` per `EncEnv::new`.
            // Per-operation-group invariants verified by `call_enc`:
            // - 0..=10 (target rate, rdmult, LPF, CDEF, superres, LR, border extension): `cur_frame`
            //   and `source` buffers, `mt_info` worker pools, and `lr_ctxt` are initialized for `(w, h, np)`.
            // - 11..=15 (rate control & decoder model): `rc`, `seq_params`, and `ppi.level_params.level_info[0]`
            //   are valid when target level `a < SEQ_LEVELS` is enabled.
            // - 16..=21 (speed features, context save/restore, frame size, MV search, quantizer/frame setup):
            //   `oxcf`, `seq_params`, `enc_quant_dequant_params`, and `cm.fc` are initialized.
            // - 22..=28 (active/ROI/AQ/seg maps, orig_source copy, high-prec MV, encode_frame, SVC layer_context,
            //   scaled_last_source cache, interp mask): `source`/`unscaled_source`, `seg`, `cur_frame`,
            //   `svc.layer_context[a]`, and error jump scope are valid for the current frame.
            // - 29..=42 (superres recode check, SC tools, MV stats, finalize, seq color copy, postproc,
            //   ducky PSNR, Haar energy, pre-encode drop/var buffers, post-encode seg/tile ctx, frame input ptrs):
            //   `cur_frame`, `source`, `unfiltered_source`, `tile_data[c]`, and `fi` (arm 42) are valid;
            //   `ppi` accesses in arms 38/42 are read-only or single-threaded.
            // - 43..=61 (TPL prev-GOP ARF copy, firstpass, denoise/film grain, lookahead push/pop, ref map,
            //   PSNR packet, post-encode RC/level/twopass/SVC updates, S-frame trailing GF_UPDATE marker):
            //   arms 43..=60 run on single-threaded lifecycle/receive/post-encode paths where `ppi`
            //   (`tpl_data`, `lookahead`, `twopass`, `output_pkt_list`, `rtc_ref`) is exclusively accessible
            //   (`sd` is valid in arms 45–46); arm 61 writes only `ppi.gf_group.update_type[gf_group.size]`
            //   (past all active GOP entries `0..size`) without forming a broad `&mut AV1_PRIMARY`.
            unsafe {
                let (cpi, cm, ppi) = (self.cpi, &raw mut (*self.cpi).common, (*self.cpi).ppi);
                let (xd, mt, seq) = (
                    &raw mut (*cpi).td.mb.e_mbd,
                    &raw mut (*cpi).mt_info,
                    (*cm).seq_params,
                );
                let (w, h, np) = ((*cm).width, (*cm).height, av1_num_planes(cm));
                let fb = if (*cm).cur_frame.is_null() {
                    ::core::ptr::null_mut()
                } else {
                    &raw mut (*(*cm).cur_frame).buf
                };
                match k {
                    0 => av1_set_target_rate(cpi, w, h),
                    1 => (*cpi).td.mb.rdmult = ai,
                    2 => av1_pick_filter_level((*cpi).source, cpi, (*cpi).sf.lpf_sf.lpf_pick),
                    3 => {
                        let (wk, ls) = ((*mt).workers, &raw mut (*mt).lf_row_sync);
                        av1_loop_filter_frame_mt(fb, cm, xd, 0, np, 0, wk, bi, ls, ai);
                    }
                    4 => av1_loop_restoration_save_boundary_lines(fb, cm, ai),
                    5 => av1_cdef_search(cpi),
                    6 if a > 1 => {
                        let (cw, wk, cs) =
                            ((*mt).cdef_worker, (*mt).workers, &raw mut (*mt).cdef_sync);
                        av1_cdef_frame_mt(cm, xd, cw, wk, cs, ai, f_mt, bi);
                    }
                    6 => av1_cdef_frame(fb, cm, xd, f_st),
                    7 => av1_superres_post_encode(cpi),
                    8 => av1_pick_filter_restoration((*cpi).source, cpi),
                    9 if a > 1 => {
                        let (wk, ls, lr) = (
                            (*mt).workers,
                            &raw mut (*mt).lr_row_sync,
                            &raw mut (*cpi).lr_ctxt,
                        );
                        av1_loop_restoration_filter_frame_mt(
                            fb,
                            cm,
                            0,
                            wk,
                            ai,
                            ls,
                            lr as *mut _,
                            1,
                        );
                    }
                    9 => av1_loop_restoration_filter_frame(
                        fb,
                        cm,
                        0,
                        &raw mut (*cpi).lr_ctxt as *mut _,
                    ),
                    10 => aom_extend_frame_borders_plane_row_c(
                        fb,
                        ai,
                        0,
                        yv12_info(&*fb).6[usize::from(a > 0)],
                    ),
                    11 => av1_rc_update_rate_correction_factors(cpi, ai, w, h),
                    12 => return av1_rc_regulate_q(cpi, (*cpi).rc.this_frame_target, ai, bi, w, h),
                    13 => av1_init_level_info(cpi),
                    14 => {
                        let dm = (&raw const (*(*ppi).level_params.level_info[0]).decoder_models)
                            .cast::<DECODER_MODEL>()
                            .offset(a as isize);
                        return if (*dm).status as i32 == DECODER_MODEL_OK as i32 {
                            av1_decoder_model_try_smooth_buf(cpi, b as usize, dm) as i32
                        } else {
                            -1
                        };
                    }
                    15 => {
                        let (bd, rc) = ((*seq).bit_depth, &(*cpi).rc);
                        let qv = av1_convert_qindex_to_q(ai, bd)
                            * (rc.projected_frame_size as f64 / rc.max_frame_bandwidth as f64);
                        return av1_find_qindex(qv, bd, rc.best_quality, rc.worst_quality);
                    }
                    16 => {
                        av1_set_speed_features_framesize_independent(cpi, ai);
                        av1_set_rd_speed_thresholds(cpi);
                    }
                    17 => av1_save_all_coding_context(cpi),
                    18 => restore_all_coding_context(cpi),
                    19 => {
                        av1_setup_frame_size(cpi);
                        if a != 0 {
                            (*cm).prev_frame = get_primary_ref_frame_buf(cm);
                        }
                    }
                    20 => av1_set_mv_search_params(cpi),
                    21 => {
                        let (o, qc) = (&(*cpi).oxcf, &(*cpi).oxcf.q_cfg);
                        let (ec, eh, ia) = (
                            i32::from(qc.enable_chroma_deltaq),
                            i32::from(qc.enable_hdr_deltaq),
                            o.mode as i32 == ALLINTRA as i32,
                        );
                        av1_set_quantizer(
                            cm,
                            qc.qm_minlevel,
                            qc.qm_maxlevel,
                            ai,
                            ec,
                            eh,
                            ia,
                            o.tune_cfg.tuning,
                        );
                        av1_set_speed_features_qindex_dependent(cpi, o.speed);
                        let (eq, qp) = (
                            &raw mut (*cpi).enc_quant_dequant_params,
                            &raw mut (*cm).quant_params,
                        );
                        av1_init_quantizer(eq, qp, (*seq).bit_depth, o.algo_cfg.sharpness);
                        av1_set_variance_partition_thresholds(cpi, ai, 0);
                        if b != 0 {
                            av1_setup_frame(cpi);
                        } else if c != 0 && get_primary_ref_frame_buf(cm).is_null() {
                            av1_default_coef_probs(&mut *(*cm).fc, (*cm).quant_params.base_qindex);
                            av1_setup_frame_contexts(cm);
                        }
                    }
                    22 => match a {
                        0 => av1_apply_active_map(cpi),
                        1 => av1_apply_roi_map(cpi),
                        2 => av1_cyclic_refresh_setup(cpi),
                        3 => av1_vaq_frame_setup(cpi),
                        4 => av1_setup_in_frame_q_adj(cpi),
                        5 if b == 0 && !(*cm).prev_frame.is_null() => {
                            segfeatures_copy(
                                &raw mut (*cm).seg,
                                &raw const (*(*cm).prev_frame).seg,
                            );
                            (*cm).seg.enabled = (*(*cm).prev_frame).seg.enabled;
                        }
                        5 => av1_calculate_segdata(&raw mut (*cm).seg),
                        6 => {
                            segfeatures_copy(&raw mut (*(*cm).cur_frame).seg, &raw const (*cm).seg);
                            (*(*cm).cur_frame).seg.enabled = (*cm).seg.enabled;
                        }
                        _ => {
                            let (og, cr) = (&raw mut (*cpi).orig_source, (*cpi).source);
                            let ((cw, ch, ..), (ow, oh, ..)) = (yv12_info(&*cr), yv12_info(&*og));
                            let (sx, sy, fl) =
                                ((*cr).subsampling_x, (*cr).subsampling_y, (*cr).flags);
                            let (hb, bp, al) = (
                                i32::from(fl & YV12_FLAG_HIGHBITDEPTH != 0),
                                (*cpi).oxcf.border_in_pixels,
                                (*cm).features.byte_alignment,
                            );
                            let need = yv12_needs_realloc(
                                (*og).buffer_alloc_sz,
                                ow,
                                oh,
                                (*og).subsampling_x,
                                (*og).subsampling_y,
                                (*og).flags,
                                cw,
                                ch,
                                sx,
                                sy,
                                fl,
                            );
                            if need
                                && aom_alloc_frame_buffer(og, cw, ch, sx, sy, hb, bp, al, false, 0)
                                    != 0
                            {
                                return 1;
                            }
                            aom_yv12_copy_y_c(cr, og, 1);
                            aom_yv12_copy_u_c(cr, og, 1);
                            aom_yv12_copy_v_c(cr, og, 1);
                        }
                    },
                    23 => av1_pick_and_set_high_precision_mv(cpi, ai),
                    24 => av1_encode_frame(cpi),
                    25 => return (*(*cpi).svc.layer_context.offset(a as isize)).is_key_frame,
                    26 => av1_adjust_gf_refresh_qp_one_pass_rt(cpi),
                    27 => {
                        let (u, ss, sl) = (
                            (*cpi).unscaled_source,
                            &raw mut (*cpi).scaled_source,
                            &raw mut (*cpi).scaled_last_source,
                        );
                        let ((sw, sh, _, _, _, sb, _), (lw, lh, _, _, _, lb, _), (uw, uh, ..)) =
                            (yv12_info(&*ss), yv12_info(&*sl), yv12_info(&*u));
                        let ok = !sb.is_null()
                            && !lb.is_null()
                            && sw == lw
                            && sh == lh
                            && (w != uw || h != uh);
                        if ok {
                            aom_yv12_copy_y_c(ss, sl, 1);
                            aom_yv12_copy_u_c(ss, sl, 1);
                            aom_yv12_copy_v_c(ss, sl, 1);
                        }
                        return i32::from(ok);
                    }
                    28 => {
                        (*cpi).interp_search_flags.interp_filter_search_mask =
                            av1_setup_interp_filter_search_mask(cpi)
                    }
                    29 => return av1_superres_in_recode_allowed(cpi),
                    30 => av1_determine_sc_tools_with_encoding(cpi, ai),
                    31 => {
                        if b != 0 {
                            memset(
                                &raw mut (*cpi).mv_stats as *mut _,
                                0,
                                ::core::mem::size_of::<MV_STATS>(),
                            );
                        }
                        if c != 0 && av1_frame_allows_smart_mv(cpi) != 0 {
                            av1_collect_mv_stats(cpi, ai);
                        }
                    }
                    32 => av1_finalize_encoded_frame(cpi),
                    33 => copy_seq_color_to_yv12(
                        &mut *fb,
                        &*seq,
                        (*cm).render_width,
                        (*cm).render_height,
                    ),
                    34 => set_postproc_filter_default_params(cm),
                    35 => return rand() & 0xffff,
                    36 => {
                        let mut ps = ::core::mem::zeroed::<PSNR_STATS>();
                        aom_calc_psnr((*cpi).source, fb, &raw mut ps);
                        let fr = &mut (*cpi).ducky_encode_info.frame_result;
                        (fr.global_order_idx, fr.rate, fr.dist, fr.psnr) = (
                            (*(*cm).cur_frame).display_order_hint as i32,
                            ai * 8,
                            ps.sse[0] as i64,
                            ps.psnr[0],
                        );
                    }
                    37 => return i32::from(!(*cpi).source.is_null()),
                    38 => {
                        ((*xd).cur_buf, (*(*cm).cur_frame).frame_type) =
                            ((*cpi).source, (*cm).current_frame.frame_type);
                        if a != 0
                            && is_fp_wavelet_energy_invalid(
                                (*(*ppi).twopass.stats_buf_ctx).total_stats,
                            ) != 0
                        {
                            let uf = (*cpi).unfiltered_source;
                            let (uw, uh, _, _, us, ub, _) = yv12_info(&*uf);
                            let (nr, nc) = core::compute_haar_energy_grid(
                                uw,
                                uh,
                                (*cpi).is_screen_content_type,
                            );
                            let we = av1_haar_ac_sad_mxn_uint8_input(
                                ub,
                                us,
                                (*uf).flags & YV12_FLAG_HIGHBITDEPTH,
                                nr,
                                nc,
                            );
                            (*cpi).twopass_frame.frame_avg_haar_energy =
                                log1p(core::compute_haar_energy_per_mb(we, bi));
                        }
                        let (rm, wm) = (
                            frame_might_allow_ref_frame_mvs(cm) != 0,
                            frame_might_allow_warped_motion(cm) != 0,
                        );
                        return i32::from(rm) | (i32::from(wm) << 1);
                    }
                    39 => {
                        if a != 0 {
                            (*cpi).last_show_frame_buf = (*cm).cur_frame;
                        }
                        if b != 0 {
                            let (cw, ch, ..) = yv12_info(&*fb);
                            (*cpi).source = realloc_and_scale_source(cpi, cw, ch);
                        }
                    }
                    40 => match a {
                        0 => {
                            let (u, f) = (
                                (*cpi).unscaled_last_source,
                                &raw mut (*cpi).force_intpel_info,
                            );
                            return i32::from(
                                !u.is_null() && av1_is_integer_mv((*cpi).source, u, f) != 0,
                            );
                        }
                        1 => (*xd).cur_frame_force_integer_mv = bi,
                        2 => av1_reset_segment_features(cm),
                        3 => return av1_rc_drop_frame(cpi),
                        4 => {
                            av1_setup_frame_size(cpi);
                            av1_set_mv_search_params(cpi);
                            av1_rc_postencode_update_drop_frame(cpi);
                            release_scaled_references(cpi);
                        }
                        5 => av1_set_mb_ssim_rdmult_scaling(cpi),
                        6 => {
                            av1_init_mb_wiener_var_buffer(cpi);
                            av1_set_mb_wiener_variance(cpi);
                        }
                        7 => {
                            av1_init_mb_ur_var_buffer(cpi);
                            av1_set_mb_ur_variance(cpi);
                        }
                        8 => {
                            let yb = yv12_info(&*(*cpi).source).5;
                            let (b0, b1) = if (*(*cpi).source).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
                                let p = CONVERT_TO_SHORTPTR(yb);
                                ((*p & 0xff) as u8, (*p.add(1) & 0xff) as u8)
                            } else {
                                (*yb, *yb.add(1))
                            };
                            return i32::from(b0) | (i32::from(b1) << 8);
                        }
                        9 => return (*(*cpi).cyclic_refresh).counter_encode_maxq_scene_change,
                        _ => {
                            aom_invalidate_pyramid((*(*cpi).source).y_pyramid);
                            av1_invalidate_corner_list((*(*cpi).source).corners);
                        }
                    },
                    41 => {
                        if a != 0 && !(*cm).last_frame_seg_map.is_null() {
                            let n =
                                ((*(*cm).cur_frame).mi_cols * (*(*cm).cur_frame).mi_rows) as usize;
                            ::core::ptr::copy_nonoverlapping(
                                (*cm).last_frame_seg_map,
                                (*(*cm).cur_frame).seg_map,
                                n,
                            );
                        }
                        if b != 0 {
                            release_scaled_references(cpi);
                        }
                        if (*cm).show_frame != 0 {
                            (*cpi).last_show_frame_buf = (*cm).cur_frame;
                        }
                        if c >= 0 {
                            *(*cm).fc = (*(*cpi).tile_data.offset(c as isize)).tctx;
                            av1_reset_cdf_symbol_counters(&mut *(*cm).fc);
                        }
                        if (*cm).tiles.large_scale == 0 {
                            (*(*cm).cur_frame).frame_context = *(*cm).fc;
                        }
                    }
                    42 => {
                        let inp = fi.expect("frame_input");
                        (
                            (*cpi).unscaled_source,
                            (*cpi).source,
                            (*cpi).unscaled_last_source,
                        ) = (inp.source, inp.source, inp.last_source)
                    }
                    43 => {
                        let td = &raw mut (*ppi).tpl_data;
                        if av1_tpl_stats_ready(td, ai) == 0 {
                            return 0;
                        }
                        (*td).prev_gop_arf_disp_order = -1;
                        let (cnp, mut ok) = (if b != 0 { 1 } else { np }, true);
                        let (o, sx, sy, hb) = (
                            &(*cpi).oxcf,
                            (*seq).subsampling_x,
                            (*seq).subsampling_y,
                            (*seq).use_highbitdepth as i32,
                        );
                        let (dw, dh, bp, al, py) = (
                            o.frm_dim_cfg.width,
                            o.frm_dim_cfg.height,
                            o.border_in_pixels,
                            (*cm).features.byte_alignment,
                            (*cpi).alloc_pyramid,
                        );
                        let rec = if !(*td).tpl_frame.is_null() {
                            (*(*td).tpl_frame.add(a as usize)).rec_picture
                        } else {
                            ::core::ptr::null_mut()
                        };
                        let pairs = [
                            (&raw mut (*td).prev_gop_arf_src, (*cpi).source),
                            (&raw mut (*td).prev_gop_arf_tpl_recon, rec),
                        ];
                        for (idx, (dst, src)) in pairs.into_iter().enumerate() {
                            let (z0, z1) = (::core::ptr::null_mut(), ::core::ptr::null_mut());
                            if aom_realloc_frame_buffer(
                                dst, dw, dh, sx, sy, hb, bp, al, z0, None, z1, py, bi,
                            ) != 0
                            {
                                return (idx + 1) as i32;
                            }
                            if !src.is_null() {
                                let ((_, _, sw, sh, ..), (_, _, rw, rh, ..)) =
                                    (yv12_info(&*src), yv12_info(&*dst));
                                if sw == rw && sh == rh {
                                    aom_yv12_copy_frame_c(src, dst, cnp);
                                    continue;
                                }
                            }
                            ok = false;
                        }
                        if ok {
                            (*td).prev_gop_arf_disp_order = c;
                        }
                    }
                    44 if b != 0 => av1_noop_first_pass_frame(cpi, a),
                    44 => av1_first_pass(cpi, a),
                    45 => {
                        let bd = (*seq).bit_depth as i32;
                        if c != 0 {
                            let mut ynl = 0.0;
                            av1_estimate_noise_level(
                                sd_p,
                                &raw mut ynl,
                                AOM_PLANE_Y,
                                AOM_PLANE_Y,
                                bd,
                                16,
                            );
                            (*cpi).oxcf.noise_level = core::adjust_allintra_noise_level(ynl);
                        }
                        if (*cpi).denoise_and_model.is_null() {
                            (*cpi).denoise_and_model = aom_denoise_and_model_alloc(
                                bd,
                                (*cpi).oxcf.noise_block_size,
                                (*cpi).oxcf.noise_level,
                            );
                            if (*cpi).denoise_and_model.is_null() {
                                return 1;
                            }
                        }
                        if (*cpi).film_grain_table.is_null() {
                            (*cpi).film_grain_table =
                                aom_calloc(1, ::core::mem::size_of::<aom_film_grain_table_t>())
                                    as *mut _;
                            if (*cpi).film_grain_table.is_null() {
                                return 2;
                            }
                        }
                        let fg = &raw mut (*cm).film_grain_params;
                        if aom_denoise_and_model_run(
                            (*cpi).denoise_and_model,
                            sd_p,
                            fg,
                            (*cpi).oxcf.enable_dnl_denoising,
                        ) != 0
                            && (*fg).apply_grain != 0
                        {
                            aom_film_grain_table_append((*cpi).film_grain_table, a, b, fg);
                        }
                    }
                    46 => {
                        return av1_lookahead_push(
                            (*ppi).lookahead,
                            sd_p,
                            a,
                            b,
                            ci,
                            (*cpi).alloc_pyramid,
                            fl,
                        )
                    }
                    47 => {
                        let rmp = (&raw mut (*cm).ref_frame_map).cast::<*mut RefCntBuffer>();
                        for rf in 0..a as isize {
                            if (b >> rf) & 1 == 1 {
                                assign_frame_buffer_p(rmp.offset(rf), (*cm).cur_frame);
                            }
                        }
                    }
                    48 => {
                        let (mut ps, ibd, bd) = (
                            ::core::mem::zeroed::<PSNR_STATS>(),
                            a as u32,
                            (*xd).bd as u32,
                        );
                        aom_calc_highbd_psnr((*cpi).source, fb, &raw mut ps, bd, ibd);
                        let sh = ((*(*cpi).source).flags & YV12_FLAG_HIGHBITDEPTH != 0) && ibd < bd;
                        let mut pkt = aom_codec_cx_pkt {
                            kind: AOM_CODEC_PSNR_PKT,
                            data: aom_codec_cx_pkt_data {
                                psnr: core::build_psnr_pkt(&ps, sh),
                            },
                        };
                        aom_codec_pkt_list_add((*ppi).output_pkt_list, &raw mut pkt);
                    }
                    49 => {
                        av1_lookahead_pop((*ppi).lookahead, ai, (*cpi).compressor_stage);
                    }
                    50 => {
                        let tl = (*(*ppi).twopass.stats_buf_ctx).total_left_stats;
                        if !(*cpi).twopass_frame.this_frame.is_null() && !tl.is_null() {
                            core::subtract_stats(&mut *tl, &*(*cpi).twopass_frame.this_frame);
                        }
                    }
                    51 => av1_rc_postencode_update(cpi, a as u64),
                    52 => av1_update_level_info(cpi, a as usize, b, c),
                    53 => av1_twopass_postencode_update(cpi),
                    54 => return get_current_frame_ref_type(cpi) as i32,
                    55 => return get_ref_frame_map_idx(cm, a as MV_REFERENCE_FRAME),
                    56 => {
                        let fpi = &raw mut (*ppi).twopass.firstpass_info;
                        if (*fpi).past_stats_count > FIRSTPASS_INFO_STATS_PAST_MIN {
                            av1_firstpass_info_move_cur_index_and_pop(fpi);
                        } else {
                            av1_firstpass_info_move_cur_index(fpi);
                        }
                    }
                    57 => {
                        return is_frame_droppable(
                            &raw const (*ppi).rtc_ref,
                            &raw const (*cpi).ext_flags.refresh_frame,
                        )
                    }
                    58 => {
                        av1_svc_update_buffer_slot_refreshed(cpi);
                        av1_svc_set_reference_was_previous(cpi);
                    }
                    59 => av1_save_layer_context(cpi),
                    60 => {
                        (*(*cpi).svc.layer_context.offset(a as isize))
                            .rc
                            .avg_frame_low_motion = bi
                    }
                    _ => {
                        let sz = (*ppi).gf_group.size as usize;
                        assert!(
                            sz < (*ppi).gf_group.update_type.len(),
                            "gf_group.size out of bounds"
                        );
                        (*ppi).gf_group.update_type[sz] = GF_UPDATE as i32 as FRAME_UPDATE_TYPE;
                    }
                }
                0
            }
        }

        #[inline]
        pub(super) fn call_enc(&mut self, op: EncCall<'_>) -> i32 {
            match op {
                EncCall::SetTargetRate => self.raw_enc(0, 0, 0, 0, None, None, 0),
                EncCall::SyncRdmult => {
                    let rdm = self.with_cpi(|p| *p.rd_mult_base);
                    self.raw_enc(1, i64::from(rdm), 0, 0, None, None, 0)
                }
                EncCall::PickFilterLevel => self.raw_enc(2, 0, 0, 0, None, None, 0),
                EncCall::ApplyLpfMt => {
                    let (ol, nw) = self.with_cpi(|p| {
                        (
                            core::get_lpf_opt_level(p.sf),
                            p.mt_info.num_mod_workers[MOD_LPF as usize],
                        )
                    });
                    self.raw_enc(3, i64::from(ol), i64::from(nw), 0, None, None, 0)
                }
                EncCall::SaveLrBoundary(st) => self.raw_enc(4, i64::from(st), 0, 0, None, None, 0),
                EncCall::CdefSearch => self.raw_enc(5, 0, 0, 0, None, None, 0),
                EncCall::CdefApply(nw, ext) => {
                    self.raw_enc(6, i64::from(nw), i64::from(ext), 0, None, None, 0)
                }
                EncCall::SuperresPostEncode => self.raw_enc(7, 0, 0, 0, None, None, 0),
                EncCall::PickLr => self.raw_enc(8, 0, 0, 0, None, None, 0),
                EncCall::ApplyLr(nw) => self.raw_enc(9, i64::from(nw), 0, 0, None, None, 0),
                EncCall::ExtendPlaneRow(pl) => self.raw_enc(10, i64::from(pl), 0, 0, None, None, 0),
                EncCall::UpdateRateCorr(st) => self.raw_enc(11, i64::from(st), 0, 0, None, None, 0),
                EncCall::RegulateQ(lo, hi) => {
                    self.raw_enc(12, i64::from(lo), i64::from(hi), 0, None, None, 0)
                }
                EncCall::InitLevelInfo => self.raw_enc(13, 0, 0, 0, None, None, 0),
                EncCall::TrySmoothBufUnderOver => {
                    let (tl, pfs) = self.with_cpi_ppi(|p| {
                        (
                            p.ppi.as_ref().unwrap().level_params.target_seq_level_idx[0] as i32,
                            p.rc.projected_frame_size,
                        )
                    });
                    if tl >= SEQ_LEVELS as i32 {
                        return 0;
                    }
                    let st = self.raw_enc(14, i64::from(tl), i64::from(pfs), 0, None, None, 0);
                    i32::from(
                        st == SMOOTHING_BUFFER_UNDERFLOW as i32
                            || st == SMOOTHING_BUFFER_OVERFLOW as i32,
                    )
                }
                EncCall::ScaleHighQ(qh) => self.raw_enc(15, i64::from(qh), 0, 0, None, None, 0),
                EncCall::SetSizeIndependentVarsRest => {
                    let sp = self.with_cpi(|p| {
                        for i in (LAST_FRAME as usize)..=(ALTREF_FRAME as usize) {
                            p.global_motion[i] = default_warp_params;
                        }
                        *p.speed
                    });
                    self.raw_enc(16, i64::from(sp), 0, 0, None, None, 0)
                }
                EncCall::SaveAllCtx => self.raw_enc(17, 0, 0, 0, None, None, 0),
                EncCall::RestoreAllCtx => self.raw_enc(18, 0, 0, 0, None, None, 0),
                EncCall::SetupFrameSizeAndPrev => self.raw_enc(19, 1, 0, 0, None, None, 0),
                EncCall::SetupFrameSizeOnly => self.raw_enc(19, 0, 0, 0, None, None, 0),
                EncCall::SetMvSearchParams => self.raw_enc(20, 0, 0, 0, None, None, 0),
                EncCall::SetupQuantAndFrame(q, ds, ir) => self.raw_enc(
                    21,
                    i64::from(q),
                    i64::from(ds),
                    i64::from(ir),
                    None,
                    None,
                    0,
                ),
                EncCall::ApplyMapsAndSeg(nr) => {
                    let (aq, roi_en, psnr_tf) = self.with_cpi_ppi(|p| {
                        let pp = p.ppi.as_ref().unwrap();
                        let ps = core::is_psnr_calc_enabled(
                            *pp.b_calculate_psnr,
                            core::is_stat_generation_stage(
                                p.oxcf.pass,
                                *p.compressor_stage,
                                *pp.lap_enabled,
                            ),
                            *p.show_frame,
                            *p.is_dropped_frame,
                        );
                        (
                            p.oxcf.q_cfg.aq_mode as i32,
                            p.roi.enabled != 0,
                            nr && ps && p.sf.rt_sf.use_rtc_tf != 0,
                        )
                    });
                    if nr {
                        self.raw_enc(22, 0, 0, 0, None, None, 0);
                        if roi_en {
                            self.raw_enc(22, 1, 0, 0, None, None, 0);
                        } else if aq == CYCLIC_REFRESH_AQ as i32 {
                            self.raw_enc(22, 2, 0, 0, None, None, 0);
                        }
                    } else if aq == VARIANCE_AQ as i32 {
                        self.raw_enc(22, 3, 0, 0, None, None, 0);
                    } else if aq == COMPLEXITY_AQ as i32 {
                        self.raw_enc(22, 4, 0, 0, None, None, 0);
                    }
                    // Re-read segmentation flags after active-map / ROI / AQ setup, which
                    // populate `cm->seg.enabled` and `cm->seg.update_data`.
                    let (seg_en, seg_ud) =
                        self.with_cpi(|p| (p.seg.enabled != 0, p.seg.update_data));
                    if seg_en {
                        self.raw_enc(22, 5, i64::from(seg_ud), 0, None, None, 0);
                    } else {
                        self.with_cpi(|p| {
                            p.seg.enabled = 0;
                            p.seg.update_map = 0;
                            p.seg.update_data = 0;
                            p.seg.temporal_update = 0;
                            p.seg.feature_data = [[0; 8]; 8];
                            p.seg.feature_mask = [0; 8];
                            p.seg.last_active_segid = 0;
                            p.seg.segid_preskip = 0;
                        });
                    }
                    self.raw_enc(22, 6, 0, 0, None, None, 0);
                    if psnr_tf && self.raw_enc(22, 7, 0, 0, None, None, 0) != 0 {
                        self.raw_cfg(22, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_ORIG);
                    }
                    0
                }
                EncCall::PickHighPrecMv(q) => self.raw_enc(23, i64::from(q), 0, 0, None, None, 0),
                EncCall::EncodeFrame => self.raw_enc(24, 0, 0, 0, None, None, 0),
                EncCall::UpdateMotionStat => {
                    let (us, tid, sl, nsl, ntl, avg, cz, mr, mc) = self.with_cpi_ppi(|p| {
                        (
                            *p.ppi.as_ref().unwrap().use_svc != 0,
                            p.svc.temporal_layer_id,
                            p.svc.spatial_layer_id,
                            p.svc.number_spatial_layers,
                            p.svc.number_temporal_layers,
                            p.rc.avg_frame_low_motion,
                            p.rc.cnt_zeromv,
                            p.mi_params.mi_rows,
                            p.mi_params.mi_cols,
                        )
                    });
                    if !us
                        || (self.raw_enc(25, i64::from(tid), 0, 0, None, None, 0) == 0
                            && sl == nsl - 1)
                    {
                        let na = core::update_motion_stat_avg(avg, cz, mr, mc);
                        self.with_cpi(|p| p.rc.avg_frame_low_motion = na);
                        if us && sl == nsl - 1 {
                            for i in 0..(nsl - 1) {
                                self.raw_enc(
                                    60,
                                    i64::from(i * ntl + tid),
                                    i64::from(na),
                                    0,
                                    None,
                                    None,
                                    0,
                                );
                            }
                        }
                    }
                    0
                }
                EncCall::AdjustGfRefreshQpRt => self.raw_enc(26, 0, 0, 0, None, None, 0),
                EncCall::CacheScaledLastSource => {
                    let ok = self.with_cpi_ppi(|p| {
                        p.current_frame.frame_number > 1 && *p.ppi.as_ref().unwrap().use_svc == 0
                    });
                    if ok && self.raw_enc(27, 0, 0, 0, None, None, 0) != 0 {
                        self.with_cpi(|p| *p.scaled_last_source_available = 1);
                    }
                    0
                }
                EncCall::SetupInterpMask => self.raw_enc(28, 0, 0, 0, None, None, 0),
                EncCall::SuperresInRecodeAllowed => self.raw_enc(29, 0, 0, 0, None, None, 0),
                EncCall::DetermineScTools(q) => self.raw_enc(30, i64::from(q), 0, 0, None, None, 0),
                EncCall::EncodeFrameAndMvStats(dm, q) => {
                    self.raw_enc(24, 0, 0, 0, None, None, 0);
                    let (clear_mv, do_collect) = self.with_cpi(|p| {
                        (
                            p.mv_stats.valid != 0 && dm,
                            p.sf.hl_sf.high_precision_mv_usage as i32 == LAST_MV_DATA as i32 && dm,
                        )
                    });
                    if clear_mv || do_collect {
                        self.raw_enc(
                            31,
                            i64::from(q),
                            i64::from(clear_mv),
                            i64::from(do_collect),
                            None,
                            None,
                            0,
                        );
                    }
                    0
                }
                EncCall::FinalizeFrame => {
                    self.raw_enc(32, 0, 0, 0, None, None, 0);
                    self.with_cpi(|p| p.rc.coefficient_size = 0);
                    0
                }
                EncCall::CopySeqToCurBuf => self.raw_enc(33, 0, 0, 0, None, None, 0),
                EncCall::SetPostprocDefaults => self.raw_enc(34, 0, 0, 0, None, None, 0),
                EncCall::SetFilmGrainRand => {
                    let r = self.raw_enc(35, 0, 0, 0, None, None, 0) as u16;
                    self.with_cpi_ppi(|p| {
                        let mono = p.ppi.as_ref().unwrap().seq_params.monochrome;
                        core::set_grain_syn_params(p.film_grain_params, mono, r);
                    });
                    0
                }
                EncCall::RecordDuckyPsnr(sz) => {
                    self.raw_enc(36, sz as i64, 0, 0, None, None, 0);
                    self.with_cpi(|p| {
                        p.ducky_encode_info.frame_result.q_index = p.quant_params.base_qindex;
                        p.ducky_encode_info.frame_result.rdmult = *p.rd_mult_base;
                    });
                    0
                }
                EncCall::HasSource => self.raw_enc(37, 0, 0, 0, None, None, 0),
                EncCall::SetSframeGfUpdate => self.raw_enc(61, 0, 0, 0, None, None, 0),
                EncCall::PrepareFrameToDataRate => {
                    let (want_haar, nmbs) = self.with_cpi_ppi(|p| {
                        let lap = *p.ppi.as_ref().unwrap().lap_enabled;
                        let ns = core::has_no_stats_stage(
                            p.oxcf.pass,
                            *p.compressor_stage,
                            lap,
                            p.oxcf.mode,
                        );
                        let rt = core::is_one_pass_rt_params(
                            ns,
                            p.oxcf.gf_cfg.lag_in_frames,
                            p.oxcf.mode,
                            p.svc.number_spatial_layers,
                        );
                        let nm = if p.oxcf.resize_cfg.resize_mode as i32 != RESIZE_NONE as i32 {
                            *p.initial_mbs
                        } else {
                            p.mi_params.MBs
                        };
                        (
                            !rt && p.oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_PERCEPTUAL as i32,
                            nm,
                        )
                    });
                    let fl =
                        self.raw_enc(38, i64::from(want_haar), i64::from(nmbs), 0, None, None, 0);
                    self.with_cpi(|p| {
                        p.features.allow_ref_frame_mvs = p.features.allow_ref_frame_mvs
                            && (fl & 1 != 0)
                            && p.tiles.large_scale == 0;
                        p.features.allow_warped_motion =
                            p.oxcf.motion_mode_cfg.allow_warped_motion && (fl & 2 != 0);
                    });
                    0
                }
                EncCall::FinishShowExisting(sz) => {
                    let (sf, ps, dk) = self.with_cpi_ppi(|p| {
                        let pp = p.ppi.as_ref().unwrap();
                        let ps = core::is_psnr_calc_enabled(
                            *pp.b_calculate_psnr,
                            core::is_stat_generation_stage(
                                p.oxcf.pass,
                                *p.compressor_stage,
                                *pp.lap_enabled,
                            ),
                            *p.show_frame,
                            *p.is_dropped_frame,
                        );
                        (*p.show_frame != 0, ps, *p.use_ducky_encode != 0)
                    });
                    self.raw_enc(0, 0, 0, 0, None, None, 0);
                    self.raw_enc(39, i64::from(sf), i64::from(ps), 0, None, None, 0);
                    if dk {
                        self.call_enc(EncCall::RecordDuckyPsnr(sz));
                    }
                    0
                }
                EncCall::PreEncodeSetupAndDrop => {
                    let (
                        io,
                        is_sf,
                        ns,
                        no_st,
                        sc,
                        nonrd,
                        fimv,
                        seg_en,
                        cbr_drop_cand,
                        tun,
                        dq,
                        fid_p,
                        cur_fid,
                        fid_len,
                        sf_dist,
                        cr,
                        rp,
                        gm_en,
                    ) = self.with_cpi_ppi(|p| {
                        let pp = p.ppi.as_ref().unwrap();
                        let lap = *pp.lap_enabled;
                        let ft = p.current_frame.frame_type as i32;
                        let io = ft == KEY_FRAME as i32 || ft == INTRA_ONLY_FRAME as i32;
                        let is_sf = ft == S_FRAME as i32;
                        let ns =
                            !core::is_stat_generation_stage(p.oxcf.pass, *p.compressor_stage, lap);
                        let no_st = core::has_no_stats_stage(
                            p.oxcf.pass,
                            *p.compressor_stage,
                            lap,
                            p.oxcf.mode,
                        );
                        p.lf.mode_ref_delta_update = 0;
                        *p.num_tg = if p.oxcf.tile_cfg.mtu == 0 {
                            p.oxcf.tile_cfg.num_tile_groups as i32
                        } else {
                            DEFAULT_MAX_NUM_TG
                        };
                        let cbr = no_st && p.oxcf.rc_cfg.mode as u32 == AOM_CBR as u32;
                        let sl_zero =
                            p.svc.spatial_layer_id > 0 && p.oxcf.rc_cfg.target_bandwidth == 0;
                        let rp = core::is_frame_resize_pending(
                            *p.width,
                            *p.height,
                            p.resize_pending_params,
                        );
                        (
                            io,
                            is_sf,
                            ns,
                            no_st,
                            p.features.allow_screen_content_tools,
                            p.sf.rt_sf.use_nonrd_pick_mode == 0,
                            pp.seq_params.force_integer_mv,
                            p.seg.enabled != 0,
                            (cbr, sl_zero),
                            p.oxcf.tune_cfg.tuning as u32,
                            p.oxcf.q_cfg.deltaq_mode as i32,
                            pp.seq_params.frame_id_numbers_present_flag != 0,
                            *p.current_frame_id,
                            pp.seq_params.frame_id_length,
                            p.oxcf.kf_cfg.sframe_dist,
                            p.oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32,
                            rp,
                            p.oxcf.tool_cfg.enable_global_motion && !io,
                        )
                    });
                    let _ = no_st;
                    let force_int = if ns && sc && !io && nonrd {
                        if fimv == 2 {
                            self.raw_enc(40, 0, 0, 0, None, None, 0) != 0
                        } else {
                            fimv != 0
                        }
                    } else {
                        false
                    };
                    self.with_cpi(|p| p.features.cur_frame_force_integer_mv = force_int);
                    self.raw_enc(40, 1, i64::from(force_int), 0, None, None, 0);
                    if io || is_sf {
                        self.raw_enc(40, 2, 0, 0, None, None, 0);
                        if seg_en {
                            self.with_cpi(|p| (p.seg.update_map, p.seg.update_data) = (1, 1));
                        }
                    }
                    if cbr_drop_cand.0 {
                        if cbr_drop_cand.1 || self.raw_enc(40, 3, 0, 0, None, None, 0) != 0 {
                            self.with_cpi(|p| *p.is_dropped_frame = true);
                        }
                        if self.with_cpi(|p| *p.is_dropped_frame) {
                            self.raw_enc(40, 4, 0, 0, None, None, 0);
                            self.with_cpi_ppi_mut(|p, ppi| {
                                let gi = *p.gf_frame_index as usize;
                                ppi.unwrap().gf_group.is_frame_dropped[gi] = true;
                            });
                            return 1;
                        }
                    }
                    if tun == AOM_TUNE_SSIM as u32
                        || tun == AOM_TUNE_IQ as u32
                        || tun == AOM_TUNE_SSIMULACRA2 as u32
                    {
                        self.raw_enc(40, 5, 0, 0, None, None, 0);
                    }
                    if dq == DELTA_Q_PERCEPTUAL_AI as i32 && nonrd {
                        self.raw_enc(40, 6, 0, 0, None, None, 0);
                    }
                    if dq == DELTA_Q_USER_RATING_BASED as i32 {
                        self.raw_enc(40, 7, 0, 0, None, None, 0);
                    }
                    if fid_p {
                        let b2 = (cur_fid == -1).then(|| {
                            let v = self.raw_enc(40, 8, 0, 0, None, None, 0);
                            ((v & 0xff) as u8, ((v >> 8) & 0xff) as u8)
                        });
                        let nfid = core::compute_next_frame_id(cur_fid, fid_len, sf_dist, b2);
                        self.with_cpi(|p| *p.current_frame_id = nfid);
                    }
                    let cr_cnt = if cr {
                        self.raw_enc(40, 9, 0, 0, None, None, 0)
                    } else {
                        0
                    };
                    self.update_cdf_disable_safe(io, rp, cr, cr_cnt);
                    if gm_en {
                        self.raw_enc(40, 10, 0, 0, None, None, 0);
                    }
                    0
                }
                EncCall::FinishFrameToDataRate(tid) => {
                    let (cp_seg, rel_ref, back_ctx) = self.with_cpi_ppi(|p| {
                        let pp = p.ppi.as_ref().unwrap();
                        let io = p.current_frame.frame_type as i32 == KEY_FRAME as i32
                            || p.current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32;
                        (
                            p.seg.enabled != 0 && p.seg.update_map == 0,
                            pp.gf_group.frame_parallel_level[*p.gf_frame_index as usize] == 0
                                && !io,
                            if p.features.refresh_frame_context as i32
                                == REFRESH_FRAME_CONTEXT_BACKWARD as i32
                            {
                                tid
                            } else {
                                -1
                            },
                        )
                    });
                    self.raw_enc(
                        41,
                        i64::from(cp_seg),
                        i64::from(rel_ref),
                        i64::from(back_ctx),
                        None,
                        None,
                        0,
                    )
                }
                EncCall::SetFrameInputPtrs(fi) => self.raw_enc(42, 0, 0, 0, None, Some(fi), 0),
                EncCall::SavePrevGopArfIfReady => {
                    let (gi, ay, doh) = self.with_cpi(|p| {
                        (
                            *p.gf_frame_index,
                            p.sf.tpl_sf.use_y_only_rate_distortion != 0,
                            p.current_frame.display_order_hint as i64,
                        )
                    });
                    let rc = self.raw_enc(43, i64::from(gi), i64::from(ay), doh, None, None, 0);
                    if rc == 1 {
                        self.raw_cfg(22, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_TPL_SRC);
                    } else if rc == 2 {
                        self.raw_cfg(22, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_TPL_REC);
                    }
                    0
                }
                EncCall::RunFirstPass(d) => {
                    let fqp = self.with_cpi(|p| p.oxcf.q_cfg.use_fixed_qp_offsets != 0);
                    self.raw_enc(44, d, i64::from(fqp), 0, None, None, 0)
                }
                EncCall::ApplyDenoise(sd, ts, te) => {
                    let ai = self.with_cpi(|p| p.oxcf.mode as i32 == ALLINTRA as i32);
                    match self.raw_enc(45, ts, te, i64::from(ai), Some(sd), None, 0) {
                        1 => {
                            self.raw_cfg(23, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_DNM);
                            -1
                        }
                        2 => {
                            self.raw_cfg(23, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_FGT);
                            -1
                        }
                        _ => 0,
                    }
                }
                EncCall::LookaheadPush(sd, ts, te, hbd, fl) => {
                    self.raw_enc(46, ts, te, i64::from(hbd), Some(sd), None, fl)
                }
                EncCall::AssignRefreshRefs(n) => {
                    let rff = self.with_cpi(|p| p.current_frame.refresh_frame_flags);
                    self.raw_enc(47, i64::from(n), i64::from(rff), 0, None, None, 0)
                }
                EncCall::GeneratePsnrPacket => {
                    let ibd = self.with_cpi(|p| p.oxcf.input_cfg.input_bit_depth);
                    self.raw_enc(48, i64::from(ibd), 0, 0, None, None, 0)
                }
                EncCall::LookaheadPop(fl) => self.raw_enc(49, i64::from(fl), 0, 0, None, None, 0),
                EncCall::PostEncodeGmAndStats => {
                    self.with_cpi_ppi_mut(|p, ppi| {
                        let gi = *p.gf_frame_index as usize;
                        let pp = ppi.unwrap();
                        core::update_gm_stats(
                            p.global_motion,
                            pp.valid_gm_model_found,
                            pp.gf_group.update_type[gi],
                        );
                    });
                    self.raw_enc(50, 0, 0, 0, None, None, 0)
                }
                EncCall::PostEncodeFpmtPreRefresh => {
                    self.with_cpi_ppi(|p| {
                        let gi = *p.gf_frame_index as usize;
                        let pp = p.ppi.as_ref().unwrap();
                        if pp.gf_group.frame_parallel_level[gi] == 2
                            && pp.gf_group.frame_parallel_level[gi - 1] == 1
                            && pp.gf_group.update_type[gi - 1] as i32 == INTNL_ARF_UPDATE as i32
                        {
                            *p.ref_frame_map = *pp.ref_frame_map_copy;
                        }
                    });
                    0
                }
                EncCall::PostEncodeRcUpdate(fsz) => {
                    self.with_cpi_ppi_mut(|p, ppi| {
                        let gi = *p.gf_frame_index as usize;
                        let pp = ppi.unwrap();
                        if pp.gf_group.frame_parallel_level[gi] == 1
                            && pp.gf_group.update_type[gi] as i32 == INTNL_ARF_UPDATE as i32
                        {
                            *pp.ref_frame_map_copy = *p.ref_frame_map;
                        }
                    });
                    self.raw_enc(51, fsz as i64, 0, 0, None, None, 0)
                }
                EncCall::UpdateLevelInfo(fsz, ts, te) => {
                    self.raw_enc(52, fsz as i64, ts, te, None, None, 0)
                }
                EncCall::TwopassPostencodeUpdate => self.raw_enc(53, 0, 0, 0, None, None, 0),
                EncCall::UpdateFbAndRcCounts => {
                    let (ra, sf, sef, is_kf, rff, ftk) = self.with_cpi(|p| {
                        let ft = p.current_frame.frame_type;
                        let io =
                            ft as i32 == KEY_FRAME as i32 || ft as i32 == INTRA_ONLY_FRAME as i32;
                        let sef = core::encode_show_existing_frame(
                            *p.show_existing_frame,
                            p.features.error_resilient_mode,
                            ft,
                        );
                        (
                            io || p.features.error_resilient_mode
                                || p.ext_flags.use_primary_ref_none,
                            *p.show_frame != 0,
                            sef,
                            ft as i32 == KEY_FRAME as i32,
                            p.current_frame.refresh_frame_flags,
                            p.rc.frames_to_key,
                        )
                    });
                    let rt = self.raw_enc(54, 0, 0, 0, None, None, 0) as usize;
                    let slot = if ra {
                        self.raw_enc(
                            55,
                            if sf { GOLDEN_FRAME } else { ALTREF_FRAME } as i64,
                            0,
                            0,
                            None,
                            None,
                            0,
                        )
                    } else {
                        -1
                    };
                    let drop = !sf && self.raw_enc(57, 0, 0, 0, None, None, 0) != 0;
                    if sf && ftk != 0 {
                        self.raw_enc(56, 0, 0, 0, None, None, 0);
                    }
                    self.with_cpi_ppi_mut(|p, ppi| {
                        let pp = ppi.unwrap();
                        core::update_fb_of_context_type(
                            pp.fb_of_context_type,
                            rt,
                            ra,
                            slot,
                            sef,
                            is_kf,
                            rff,
                        );
                        if sf
                            && p.rc.frames_to_key != 0
                            && p.svc.spatial_layer_id == p.svc.number_spatial_layers - 1
                        {
                            p.rc.frames_since_key += 1;
                            p.rc.frames_to_key -= 1;
                            p.rc.frames_to_fwd_kf -= 1;
                            p.rc.frames_since_scene_change += 1;
                        }
                        if (sf || drop) && p.rc.frames_till_gf_update_due > 0 {
                            p.rc.frames_till_gf_update_due -= 1;
                        }
                        core::update_gf_group_index(p.gf_frame_index);
                    });
                    0
                }
                EncCall::SvcUpdateRefreshed => self.raw_enc(58, 0, 0, 0, None, None, 0),
                EncCall::SaveLayerContext => self.raw_enc(59, 0, 0, 0, None, None, 0),
            }
        }

        #[inline]
        fn update_cdf_disable_safe(
            &mut self,
            is_intra: bool,
            resize_pending: bool,
            cr: bool,
            cr_cnt: i32,
        ) {
            self.with_cpi_ppi(|p| {
                let ppi = p.ppi.as_ref().unwrap();
                let sel = match p.oxcf.algo_cfg.cdf_update_mode {
                    1 if p.sf.rt_sf.selective_cdf_update != 0
                        && !(p.sf.rt_sf.disable_cdf_update_non_reference_frame
                            && ppi.rtc_ref.non_reference_frame != 0
                            && p.rc.frames_since_key > 2) =>
                    {
                        true
                    }
                    2 if p.oxcf.mode as i32 != GOOD as i32
                        && p.oxcf.mode as i32 != ALLINTRA as i32 =>
                    {
                        true
                    }
                    _ => false,
                };
                let sel_dis = if sel {
                    core::selective_disable_cdf_rtc(
                        p.svc.number_spatial_layers,
                        p.svc.number_temporal_layers,
                        p.svc.temporal_layer_id,
                        is_intra,
                        resize_pending,
                        p.rc.high_source_sad,
                        p.rc.frames_since_key,
                        cr,
                        cr_cnt,
                        *p.frames_since_last_update,
                        p.rc.frame_source_sad,
                    )
                } else {
                    false
                };
                p.features.disable_cdf_update = core::compute_disable_cdf_update(
                    p.oxcf.algo_cfg.cdf_update_mode,
                    p.features.disable_cdf_update,
                    p.oxcf.mode,
                    is_intra,
                    *p.show_frame,
                    p.sf.rt_sf.disable_cdf_update_non_reference_frame,
                    ppi.rtc_ref.non_reference_frame,
                    p.rc.frames_since_key,
                    p.sf.rt_sf.selective_cdf_update,
                    sel_dis,
                );
            });
        }

        #[inline]
        pub(super) fn query_target_level_limits(
            &self,
            lvl: AV1_LEVEL,
            tier: i32,
        ) -> (f64, i32, i32, f64, Option<f64>) {
            let (mut mt, mut mtc) = (0_i32, 0_i32);
            // SAFETY: `self.cpi` has valid `ppi`, `seq_params`, and `twopass.stats_buf_ctx`.
            unsafe {
                let seq = (*self.cpi).common.seq_params;
                let br = av1_get_max_bitrate_for_level(lvl, tier, (*seq).profile) as f64;
                av1_get_max_tiles_for_level(lvl, &raw mut mt, &raw mut mtc);
                let mcr = av1_get_min_cr_for_level(lvl, tier, (*seq).still_picture as i32) as f64;
                let st = (*(*(*self.cpi).ppi).twopass.stats_buf_ctx).total_stats;
                (br, mt, mtc, mcr, (!st.is_null()).then(|| (*st).duration))
            }
        }

        #[inline]
        pub(super) fn sc_src_dims_and_fast(&self) -> (i32, i32, bool) {
            // SAFETY: `unfiltered_source` is valid for screen-content estimation.
            let (nn, w, h, f) = unsafe {
                let uf = (*self.cpi).unfiltered_source;
                (
                    !(*uf).c2rust_unnamed_4.c2rust_unnamed.y_buffer.is_null(),
                    (*uf).c2rust_unnamed.c2rust_unnamed.y_width,
                    (*uf).c2rust_unnamed_0.c2rust_unnamed.y_height,
                    (*self.cpi).sf.hl_sf.screen_detection_mode2_fast_detection != 0,
                )
            };
            c_assert!(
                nn,
                c"src != NULL",
                c"upstream/aom/av1/encoder/encoder.c",
                2061,
                c"estimate_screen_content"
            );
            (w, h, f)
        }

        #[inline]
        pub(super) fn sc_eval_block(
            &self,
            r: i32,
            c: i32,
            aa: bool,
            thresh: i32,
        ) -> (i32, bool, i32) {
            let (mut cnt, mut down, mut dil) = (
                [0_i32; 256],
                [0_u8; 256],
                [MaybeUninit::<u8>::uninit(); 256],
            );
            let (bw, bh, mut nc, nl) = (
                kBlockWidth as i32,
                kBlockHeight as i32,
                0_i32,
                ::core::ptr::null_mut(),
            );
            // SAFETY: `unfiltered_source` luma plane covers `[r..r+16, c..c+16]` with `stride`.
            let (bs, st, hbd, bd) = unsafe {
                let uf = (*self.cpi).unfiltered_source;
                let (_, _, _, _, st, s, _) = yv12_info(&*uf);
                (
                    s.offset((r as isize) * (st as isize) + c as isize),
                    st,
                    (*uf).flags & YV12_FLAG_HIGHBITDEPTH,
                    (*(*self.cpi).common.seq_params).bit_depth as i32,
                )
            };
            let mut buf = buf_2d {
                buf: bs,
                buf0: nl,
                width: 0,
                height: 0,
                stride: st,
            };
            let var_of = |b: &mut buf_2d| -> i32 {
                // SAFETY: `self.cpi` and `b` cover a 16x16 luma block.
                unsafe {
                    av1_get_perpixel_variance(
                        self.cpi,
                        &raw const (*self.cpi).td.mb.e_mbd,
                        b as *mut _,
                        BLOCK_16X16,
                        AOM_PLANE_Y,
                        hbd,
                    ) as i32
                }
            };
            if !aa {
                let z = ::core::ptr::null_mut();
                // SAFETY: `bs` covers 16x16 luma samples with stride `st`.
                unsafe {
                    if hbd != 0 {
                        av1_count_colors_highbd(
                            bs,
                            st,
                            16,
                            16,
                            bd,
                            z,
                            cnt.as_mut_ptr(),
                            &raw mut nc,
                            z,
                        );
                    } else {
                        av1_count_colors(bs, st, 16, 16, cnt.as_mut_ptr(), &raw mut nc);
                    }
                }
                return (
                    nc,
                    true,
                    if nc > 1 && nc <= thresh {
                        var_of(&mut buf)
                    } else {
                        0
                    },
                );
            }
            let slen = (bh as usize - 1) * (st as usize) + bw as usize;
            // SAFETY: `bs` covers `slen` samples (`u16` when `hbd != 0`, `u8` otherwise).
            let (bstr, bslice, mut ut) = unsafe {
                let (blk, bstr, bslice) = if hbd != 0 {
                    core::downconvert_hbd_block_16x16(
                        ::core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(bs), slen),
                        st as usize,
                        bd,
                        &mut down,
                    );
                    (down.as_ptr(), bw, &down[..])
                } else {
                    (bs as *const u8, st, ::core::slice::from_raw_parts(bs, slen))
                };
                (
                    bstr,
                    bslice,
                    av1_count_colors_with_threshold(blk, bstr, bh, bw, thresh, &raw mut nc),
                )
            };
            let var = if nc > 1 && ut {
                if nc > 4 {
                    core::dilate_block(
                        bslice,
                        bstr as usize,
                        &mut dil,
                        bw as usize,
                        bh as usize,
                        bw as usize,
                    );
                    let mut nc2 = 0_i32;
                    // SAFETY: `core::dilate_block` initialized all 256 bytes of `dil`.
                    ut = unsafe {
                        av1_count_colors_with_threshold(
                            dil.as_ptr().cast(),
                            bw,
                            bh,
                            bw,
                            6,
                            &raw mut nc2,
                        )
                    };
                }
                if ut {
                    var_of(&mut buf)
                } else {
                    0
                }
            } else {
                0
            };
            (nc, ut, var)
        }

        #[inline]
        pub(super) fn compute_frame_size_bounds(&mut self) -> (i32, i32) {
            let (mut u, mut o) = (0_i32, 0_i32);
            // SAFETY: `self.cpi` is valid.
            unsafe {
                av1_rc_compute_frame_size_bounds(
                    self.cpi,
                    (*self.cpi).rc.this_frame_target,
                    &raw mut u,
                    &raw mut o,
                );
            }
            (u, o)
        }

        #[inline]
        pub(super) fn get_cur_y_sse(&mut self) -> i64 {
            // SAFETY: `self.cpi`, `source`, and `cur_frame` are valid.
            unsafe {
                let (s, cb) = (
                    (*self.cpi).source,
                    &raw mut (*(*self.cpi).common.cur_frame).buf,
                );
                if (*(*self.cpi).common.seq_params).use_highbitdepth != 0 {
                    aom_highbd_get_y_sse(s, cb)
                } else {
                    aom_get_y_sse(s, cb)
                }
            }
        }

        #[inline]
        pub(super) fn set_size_dependent_vars(&mut self) -> (i32, i32, i32) {
            let (mut q, mut b, mut t) = (0_i32, 0_i32, 0_i32);
            // SAFETY: `self.cpi` is valid.
            unsafe {
                av1_set_size_dependent_vars(self.cpi, &raw mut q, &raw mut b, &raw mut t);
            }
            (q, b, t)
        }

        #[inline]
        pub(super) fn cm_and_unscaled_dims(&self) -> (i32, i32, i32, i32) {
            // SAFETY: `self.cpi` and `unscaled_source` are valid.
            unsafe {
                let (cm, (uw, uh, ..)) = (
                    &raw const (*self.cpi).common,
                    yv12_info(&*(*self.cpi).unscaled_source),
                );
                ((*cm).width, (*cm).height, uw, uh)
            }
        }

        #[inline]
        pub(super) fn scale_sources_and_refs(
            &mut self,
            filt: InterpFilter,
            phase: i32,
            no_rec: bool,
            resize_p: bool,
            loop_cnt: i32,
        ) {
            let (w, h, bp, pyr, io, csz, cz_sz, slsa, tne, nsl, en_sr, fpl0) =
                self.with_cpi_ppi(|p| {
                    let pp = p.ppi.as_ref().unwrap();
                    let ft = p.current_frame.frame_type as i32;
                    let io = ft == KEY_FRAME as i32 || ft == INTRA_ONLY_FRAME as i32;
                    (
                        *p.width,
                        *p.height,
                        p.oxcf.border_in_pixels,
                        *p.alloc_pyramid,
                        io,
                        (p.mi_params.mi_rows * p.mi_params.mi_cols) >> 2,
                        *p.consec_zero_mv_alloc_size,
                        *p.scaled_last_source_available,
                        p.sf.rt_sf.use_temporal_noise_estimate != 0,
                        p.svc.number_spatial_layers,
                        p.oxcf.superres_cfg.enable_superres,
                        pp.gf_group.frame_parallel_level[*p.gf_frame_index as usize] == 0,
                    )
                });
            let do_cz = no_rec && (io || resize_p);
            // SAFETY: `self.cpi` and its source/reference frame buffers and error jump scope are valid.
            // Preserves exact C order: clear `gm_info.search_done` -> scale `source` -> grow & zero
            // `consec_zero_mv` -> update `last_source` -> `av1_update_noise_estimate` -> clear invalid
            // golden/altref `ref_frame_flags` -> `av1_scale_references`.
            unsafe {
                let (cpi, cm) = (self.cpi, &raw mut (*self.cpi).common);
                if !no_rec
                    && loop_cnt > 0
                    && !(*cpi).source.is_null()
                    && (*cpi).gm_info.search_done
                    && {
                        let (sw, sh, ..) = yv12_info(&*(*cpi).source);
                        sw != w || sh != h
                    }
                {
                    (*cpi).gm_info.search_done = false;
                }
                (*cpi).source = av1_realloc_and_scale_if_required(
                    cm,
                    (*cpi).unscaled_source,
                    &raw mut (*cpi).scaled_source,
                    filt,
                    phase,
                    no_rec,
                    false,
                    bp,
                    pyr,
                );
                if do_cz {
                    if !(*cpi).consec_zero_mv.is_null() && cz_sz < csz {
                        aom_free((*cpi).consec_zero_mv as *mut _);
                        (*cpi).consec_zero_mv = ::core::ptr::null_mut();
                        (*cpi).consec_zero_mv_alloc_size = 0;
                        (*cpi).consec_zero_mv =
                            checked_alloc((*cm).error, AllocKind::Malloc(csz as usize), 21);
                        (*cpi).consec_zero_mv_alloc_size = csz;
                    }
                    c_assert!(
                        !(*cpi).consec_zero_mv.is_null(),
                        c"cpi->consec_zero_mv != NULL",
                        c"upstream/aom/av1/encoder/encoder.c",
                        3084,
                        c"encode_without_recode"
                    );
                    memset((*cpi).consec_zero_mv as *mut _, 0, csz as usize);
                }
                if no_rec && slsa != 0 {
                    (*cpi).last_source = &raw mut (*cpi).scaled_last_source;
                    (*cpi).scaled_last_source_available = 0;
                } else if !(*cpi).unscaled_last_source.is_null() {
                    (*cpi).last_source = av1_realloc_and_scale_if_required(
                        cm,
                        (*cpi).unscaled_last_source,
                        &raw mut (*cpi).scaled_last_source,
                        filt,
                        phase,
                        no_rec,
                        false,
                        bp,
                        pyr,
                    );
                }
                if no_rec && tne {
                    av1_update_noise_estimate(cpi);
                }
                if no_rec && nsl == 1 {
                    for (rf, fl, cnd) in [
                        (GOLDEN_FRAME, AOM_GOLD_FLAG as i32, !en_sr),
                        (ALTREF_FRAME, AOM_ALT_FLAG as i32, true),
                    ] {
                        if cnd
                            && (*cpi).ref_frame_flags & av1_ref_frame_flag_list[rf as usize] as i32
                                != 0
                        {
                            let r = get_ref_frame_yv12_buf(cm, rf as MV_REFERENCE_FRAME);
                            if r.is_null() || {
                                let (rw, rh, ..) = yv12_info(&*r);
                                rw != w || rh != h
                            } {
                                (*cpi).ref_frame_flags ^= fl;
                            }
                        }
                    }
                }
                if fpl0 && !io {
                    if !no_rec && loop_cnt > 0 {
                        release_scaled_references(cpi);
                    }
                    av1_scale_references(cpi, filt, phase, i32::from(no_rec));
                }
            }
        }

        #[inline]
        fn init_motion_estimation(&mut self) {
            let (w, h, fw, fh, bp) = self.with_cpi(|p| {
                (
                    *p.width,
                    *p.height,
                    p.oxcf.frm_dim_cfg.width,
                    p.oxcf.frm_dim_cfg.height,
                    p.oxcf.border_in_pixels,
                )
            });
            let y_s = aom_calc_y_stride((w + 7) & !7, bp);
            // SAFETY: `self.cpi` has valid `unscaled_source`/`lookahead` and optional `cur_frame`.
            let (la_s, fpf_s, scaled) = unsafe {
                let (cpi, cm) = (self.cpi, &raw const (*self.cpi).common);
                let src = if !(*cpi).unscaled_source.is_null() {
                    &*(*cpi).unscaled_source
                } else {
                    &(*(*(*(*cpi).ppi).lookahead).buf).img
                };
                let fpf = if !(*cm).cur_frame.is_null() {
                    yv12_info(&(*(*cm).cur_frame).buf).4
                } else {
                    y_s
                };
                (yv12_info(src).4, fpf, av1_superres_scaled(cm) != 0)
            };
            let src_s = if fw != w || fh != h || scaled {
                y_s
            } else {
                la_s
            };
            let need = self.with_cpi(|p| {
                core::should_update_motion_estimation(
                    &p.mv_search_params.search_site_cfg,
                    y_s,
                    src_s,
                    fpf_s,
                )
            });
            if !need {
                return;
            }
            self.with_cpi(|p| {
                let cfg = &mut p.mv_search_params.search_site_cfg;
                // SAFETY: `av1_init_motion_compensation[i]` and `av1_init_motion_fpf` initialize search-site config entries.
                unsafe {
                    for i in (DIAMOND as usize)..(NUM_DISTINCT_SEARCH_METHODS as usize) {
                        let (f, lvl) = (
                            av1_init_motion_compensation[i].expect("non-null"),
                            i32::from(i == NSTEP_8PT as usize || i == CLAMPED_DIAMOND as usize),
                        );
                        f(&raw mut cfg[SS_CFG_SRC as usize][i], y_s, lvl);
                        f(&raw mut cfg[SS_CFG_LOOKAHEAD as usize][i], src_s, lvl);
                    }
                    av1_init_motion_fpf(&raw mut cfg[SS_CFG_FPF as usize][DIAMOND as usize], fpf_s);
                }
                let d = cfg[SS_CFG_FPF as usize][DIAMOND as usize];
                for i in (NSTEP as usize)..(NUM_DISTINCT_SEARCH_METHODS as usize) {
                    cfg[SS_CFG_FPF as usize][i] = d;
                }
            });
        }

        #[inline]
        pub(super) fn check_overshoot_cbr(&mut self, mut q: i32) -> Option<i32> {
            // SAFETY: `self.cpi` is valid.
            unsafe { (av1_encodedframe_overshoot_cbr(self.cpi, &raw mut q) != 0).then_some(q) }
        }

        #[inline]
        pub(super) fn pack_bitstream(
            &mut self,
            dest: &mut [MaybeUninit<u8>],
            size: &mut usize,
            tid: &mut i32,
        ) -> i32 {
            // SAFETY: `self.cpi` and `dest` (writable for `dest.len()` bytes) are valid.
            unsafe {
                av1_pack_bitstream(
                    self.cpi,
                    dest.as_mut_ptr().cast::<u8>(),
                    dest.len(),
                    size as *mut usize,
                    tid as *mut i32,
                )
            }
        }

        #[inline]
        pub(super) fn postencode_drop_cbr(&mut self, size: &mut usize) -> bool {
            // SAFETY: `self.cpi` is valid.
            unsafe { av1_postencode_drop_cbr(self.cpi, size as *mut usize) != 0 }
        }

        #[inline]
        pub(super) fn superres_rdmult(&mut self) -> i64 {
            let (bd, ut, q, tun, md) = self.with_cpi_ppi(|p| {
                let pp = p.ppi.as_ref().unwrap();
                (
                    pp.seq_params.bit_depth,
                    pp.gf_group.update_type[*p.gf_frame_index as usize],
                    p.quant_params.base_qindex,
                    p.oxcf.tune_cfg.tuning,
                    p.oxcf.mode,
                )
            });
            // SAFETY: pure read-only RD multiplier lookup.
            unsafe { av1_compute_rd_mult_based_on_qindex(bd, ut, q, tun, md) as i64 }
        }

        #[inline]
        pub(super) fn run_encode_strategy(&mut self, cd: &mut AV1_COMP_DATA) -> i32 {
            let use_svc = self.with_cpi_ppi(|p| *p.ppi.as_ref().unwrap().use_svc != 0);
            let (fs, lf, ts, te, pl) = (
                &raw mut cd.frame_size,
                &raw mut cd.lib_flags,
                &raw mut cd.ts_frame_start,
                &raw mut cd.ts_frame_end,
                &raw mut cd.pop_lookahead,
            );
            let (cx, sz, tr, fl) = (
                cd.cx_data as *mut u8,
                cd.cx_data_sz,
                cd.timestamp_ratio,
                cd.flush,
            );
            // SAFETY: `self.cpi` and `cd` (`cx_data` writable for `cx_data_sz`) are valid.
            unsafe {
                let (cpi, cm) = (self.cpi, &raw mut (*self.cpi).common);
                if use_svc {
                    av1_one_pass_cbr_svc_start_layer(cpi);
                }
                av1_set_high_precision_mv(cpi, 1, 0);
                if assign_cur_frame_new_fb(cm).is_null() {
                    aom_internal_error((*cm).error, AOM_CODEC_ERROR, ERR_CUR_FB.as_ptr().cast());
                }
                av1_encode_strategy(cpi, fs, cx, sz, lf, ts, te, tr, pl, fl)
            }
        }

        #[inline]
        pub(super) fn install_roi_map(&mut self, src: &[u8]) -> i32 {
            // SAFETY: `self.cpi` is valid; allocates and copies `src.len()` bytes.
            unsafe {
                let roi = &raw mut (*self.cpi).roi;
                if !(*roi).roi_map.is_null() {
                    aom_free((*roi).roi_map as *mut _);
                    (*roi).roi_map = ::core::ptr::null_mut();
                }
                let nm = aom_malloc(src.len()) as *mut u8;
                (*roi).roi_map = nm;
                if nm.is_null() {
                    return AOM_CODEC_MEM_ERROR as i32;
                }
                ::core::ptr::copy_nonoverlapping(src.as_ptr(), nm, src.len());
                AOM_CODEC_OK as i32
            }
        }

        #[inline]
        pub(super) fn with_active_map_buf<R>(&mut self, f: impl FnOnce(&mut [u8]) -> R) -> R {
            // SAFETY: `self.cpi` is exclusively owned; `active_map.map` is allocated for
            // `mi_rows * mi_cols` initialized bytes when non-null.
            let s = unsafe {
                let mp = &(*self.cpi).common.mi_params;
                assert!(mp.mi_rows >= 0 && mp.mi_cols >= 0, "negative MI dimensions");
                let len = (mp.mi_rows as usize)
                    .checked_mul(mp.mi_cols as usize)
                    .expect("MI dimension overflow");
                let ptr = (*self.cpi).active_map.map;
                assert!(!ptr.is_null(), "active_map.map is null");
                ::core::slice::from_raw_parts_mut(ptr, len)
            };
            f(s)
        }

        #[inline]
        pub(super) fn with_seg_map_buf<R>(&self, f: impl FnOnce(Option<&[u8]>) -> R) -> R {
            // SAFETY: `self.cpi` is valid; when `active_map.enabled != 0`, `enc_seg.map` is
            // allocated for `mi_rows * mi_cols` initialized bytes.
            let s = unsafe {
                if (*self.cpi).active_map.enabled != 0 {
                    let mp = &(*self.cpi).common.mi_params;
                    assert!(mp.mi_rows >= 0 && mp.mi_cols >= 0, "negative MI dimensions");
                    let len = (mp.mi_rows as usize)
                        .checked_mul(mp.mi_cols as usize)
                        .expect("MI dimension overflow");
                    let ptr = (*self.cpi).enc_seg.map;
                    assert!(!ptr.is_null(), "enc_seg.map is null");
                    Some(::core::slice::from_raw_parts(ptr, len))
                } else {
                    None
                }
            };
            f(s)
        }

        pub(super) fn set_mv_search_params(&mut self) {
            self.with_cpi_ppi(|p| {
                let ut = p.ppi.as_ref().unwrap().gf_group.update_type[*p.gf_frame_index as usize];
                let io = p.current_frame.frame_type as i32 == KEY_FRAME as i32
                    || p.current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32;
                core::update_mv_search_params(
                    p.mv_search_params,
                    *p.width,
                    *p.height,
                    p.sf.mv_sf.auto_mv_step_size,
                    io,
                    *p.show_frame,
                    ut,
                    *p.do_frame_data_update,
                );
            });
        }

        pub(super) fn derive_skip_postproc(&mut self, ul: i32, uc: i32, us: i32, ur: i32) -> u32 {
            self.with_cpi_ppi(|p| {
                let pp = p.ppi.as_ref().unwrap();
                core::derive_skip_apply_postproc_filters(
                    pp.rtc_ref.non_reference_frame,
                    p.oxcf.algo_cfg.skip_postproc_filtering,
                    *pp.b_calculate_psnr,
                    p.oxcf.mode,
                    p.sf.lpf_sf.cdef_pick_method,
                    ul != 0,
                    uc != 0,
                    us != 0,
                    ur != 0,
                )
            })
        }

        pub(super) fn init_ref_map_pair_safe(
            &mut self,
            out: &mut [MaybeUninit<RefFrameMapPair>; 8],
        ) {
            let (is_kf, rfm) = self.with_cpi_ppi(|p| {
                (
                    p.ppi.as_ref().unwrap().gf_group.update_type[*p.gf_frame_index as usize] as i32
                        == KF_UPDATE as i32,
                    *p.ref_frame_map,
                )
            });
            let mut entries: [Option<(usize, i32, u32, u32)>; 8] = [None; 8];
            if !is_kf {
                for (i, slot) in entries.iter_mut().enumerate() {
                    let b = rfm[i];
                    if !b.is_null() {
                        // SAFETY: non-null `ref_frame_map[i]` points to an initialized `RefCntBuffer`.
                        *slot = Some(unsafe {
                            (
                                b as usize,
                                (*b).ref_count,
                                (*b).display_order_hint,
                                (*b).pyramid_level,
                            )
                        });
                    }
                }
            }
            core::init_ref_map_pair(is_kf, entries, out);
        }

        pub(super) fn get_preview_frame(&mut self, dest: &mut YV12_BUFFER_CONFIG) -> i32 {
            let (ok, w, h, sx, sy) = self.with_cpi_ppi(|p| {
                let s = p.ppi.as_ref().unwrap().seq_params;
                (
                    *p.show_frame != 0 && !p.oxcf.algo_cfg.skip_postproc_filtering,
                    *p.width,
                    *p.height,
                    s.subsampling_x,
                    s.subsampling_y,
                )
            });
            if !ok {
                return -1;
            }
            // SAFETY: `self.cpi` has valid `common.cur_frame` (checked for null).
            let Some(buf) = (unsafe {
                let cf = (*self.cpi).common.cur_frame;
                (!cf.is_null()).then(|| (*cf).buf)
            }) else {
                return -1;
            };
            *dest = buf;
            fill_preview_dims(dest, w, h, sx, sy);
            0
        }
    }
}

use env_boundary::{CfgCall, EncCall, EncEnv, EncParts, PpiCall, PpiEnv};

// ---- Boundary shims: MI callbacks, public predicates, lifecycle, and frame entry points ----

// SAFETY: `m` must be a valid, non-null pointer to an initialized `CommonModeInfoParams`.
#[inline]
unsafe extern "C-unwind" fn enc_free_mi(m: *mut CommonModeInfoParams) {
    aom_free((*m).mi_alloc as *mut _);
    aom_free((*m).mi_grid_base as *mut _);
    aom_free((*m).tx_type_map as *mut _);
    clear_mi_params_fields(&mut *m);
}

// SAFETY: `m` must be a valid, non-null pointer to an initialized `CommonModeInfoParams`.
#[inline]
unsafe extern "C-unwind" fn enc_set_mb_mi(
    m: *mut CommonModeInfoParams,
    w: i32,
    h: i32,
    min_p: BLOCK_SIZE,
) {
    (*m).mi_alloc_bsize = min_p;
    core::set_mb_mi(&mut *m, w, h);
}

// SAFETY: `m` must be a valid, non-null pointer to an initialized `CommonModeInfoParams`.
#[inline]
unsafe extern "C-unwind" fn stat_stage_set_mb_mi(
    m: *mut CommonModeInfoParams,
    w: i32,
    h: i32,
    _: BLOCK_SIZE,
) {
    (*m).mi_alloc_bsize = BLOCK_16X16;
    core::set_mb_mi(&mut *m, w, h);
}

// SAFETY: `m` must point to a valid `CommonModeInfoParams` with allocated MI/grid/tx buffers.
#[inline]
unsafe extern "C-unwind" fn enc_setup_mi(m: *mut CommonModeInfoParams) {
    let n = ((*m).mi_stride * calc_mi_size((*m).mi_rows)) as usize;
    memset(
        (*m).mi_alloc as *mut _,
        0,
        ((*m).mi_alloc_size as usize) * ::core::mem::size_of::<MB_MODE_INFO>(),
    );
    memset(
        (*m).mi_grid_base as *mut _,
        0,
        n * ::core::mem::size_of::<*mut MB_MODE_INFO>(),
    );
    memset(
        (*m).tx_type_map as *mut _,
        0,
        n * ::core::mem::size_of::<TX_TYPE>(),
    );
}

#[inline]
pub(crate) extern "C-unwind" fn get_true_pyr_level(
    frame_level: i32,
    frame_order: i32,
    max_layer_depth: i32,
) -> i32 {
    core::get_true_pyr_level(frame_level, frame_order, max_layer_depth)
}

// SAFETY: `rc_cfg` must be a valid, non-null pointer to an initialized `RateControlCfg`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_lossless_requested(rc_cfg: *const RateControlCfg) -> i32 {
    i32::from(core::is_lossless_requested(&*rc_cfg))
}

// SAFETY: `cpi` and `out` (8 writable `RefFrameMapPair` slots) must be valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn init_ref_map_pair(
    cpi: *mut AV1_COMP,
    out: *mut RefFrameMapPair,
) {
    EncEnv::new(cpi).init_ref_map_pair_safe(&mut *(out as *mut [MaybeUninit<RefFrameMapPair>; 8]));
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn frame_is_kf_gf_arf(cpi: *const AV1_COMP) -> i32 {
    i32::from(core::frame_is_kf_gf_arf(
        frame_is_intra_only(&raw const (*cpi).common) != 0,
        (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize],
    ))
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_frame_yv12_buf(
    cm: *const AV1_COMMON,
    rf: MV_REFERENCE_FRAME,
) -> *const YV12_BUFFER_CONFIG {
    let b: *const RefCntBuffer = get_ref_frame_buf(cm, rf);
    if !b.is_null() {
        &raw const (*b).buf
    } else {
        ::core::ptr::null()
    }
}

// SAFETY: `cm` and `buf` must be valid, non-null pointers to initialized `AV1_COMMON` and `RefCntBuffer`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_frame_mvs(
    cm: *mut AV1_COMMON,
    buf: *mut RefCntBuffer,
) {
    assert_enc_cond(
        !buf.is_null(),
        c"buf != NULL",
        c"upstream/aom/av1/encoder/encoder.h",
        4088,
        c"alloc_frame_mvs",
    );
    ensure_mv_buffer(buf, cm);
    ((*buf).width, (*buf).height) = ((*cm).width, (*cm).height);
}

#[inline]
pub(crate) extern "C-unwind" fn get_num_blocks(frame_length: i32, mb_length: i32) -> i32 {
    core::get_num_blocks(frame_length, mb_length)
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_stat_generation_stage(cpi: *const AV1_COMP) -> i32 {
    i32::from(core::is_stat_generation_stage(
        (*cpi).oxcf.pass,
        (*cpi).compressor_stage,
        (*(*cpi).ppi).lap_enabled,
    ))
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_stat_consumption_stage_twopass(
    cpi: *const AV1_COMP,
) -> i32 {
    i32::from(core::is_stat_consumption_stage_twopass((*cpi).oxcf.pass))
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_stat_consumption_stage(cpi: *const AV1_COMP) -> i32 {
    i32::from(core::is_stat_consumption_stage(
        (*cpi).oxcf.pass,
        (*cpi).compressor_stage,
        (*(*cpi).ppi).lap_enabled,
        (*cpi).oxcf.mode,
    ))
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn has_no_stats_stage(cpi: *const AV1_COMP) -> i32 {
    i32::from(core::has_no_stats_stage(
        (*cpi).oxcf.pass,
        (*cpi).compressor_stage,
        (*(*cpi).ppi).lap_enabled,
        (*cpi).oxcf.mode,
    ))
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_one_pass_rt_params(cpi: *const AV1_COMP) -> i32 {
    let (ns, lg, md, sl) = (
        has_no_stats_stage(cpi) != 0,
        (*cpi).oxcf.gf_cfg.lag_in_frames,
        (*cpi).oxcf.mode,
        (*cpi).svc.number_spatial_layers,
    );
    i32::from(core::is_one_pass_rt_params(ns, lg, md, sl))
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn use_rtc_reference_structure_one_layer(
    cpi: *const AV1_COMP,
) -> i32 {
    let p = (*cpi).ppi;
    i32::from(core::use_rtc_reference_structure_one_layer(
        is_one_pass_rt_params(cpi) != 0,
        (*p).number_spatial_layers,
        (*p).number_temporal_layers,
        (*p).rtc_ref.set_ref_frame_config,
    ))
}

// SAFETY: `cm` and `xd` must be valid, non-null pointers to initialized `AV1_COMMON` and `MACROBLOCKD`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_ref_ptrs(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    r0: MV_REFERENCE_FRAME,
    r1: MV_REFERENCE_FRAME,
) {
    (*xd).block_ref_scale_factors[0] = get_ref_scale_factors_const(cm, core::clamp_ref_frame(r0));
    (*xd).block_ref_scale_factors[1] = get_ref_scale_factors_const(cm, core::clamp_ref_frame(r1));
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn encode_show_existing_frame(cm: *const AV1_COMMON) -> i32 {
    i32::from(core::encode_show_existing_frame(
        (*cm).show_existing_frame,
        (*cm).features.error_resilient_mode,
        (*cm).current_frame.frame_type,
    ))
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_psnr_calc_enabled(cpi: *const AV1_COMP) -> i32 {
    i32::from(core::is_psnr_calc_enabled(
        (*(*cpi).ppi).b_calculate_psnr,
        is_stat_generation_stage(cpi) != 0,
        (*cpi).common.show_frame,
        (*cpi).is_dropped_frame,
    ))
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_frame_resize_pending(cpi: *const AV1_COMP) -> i32 {
    i32::from(core::is_frame_resize_pending(
        (*cpi).common.width,
        (*cpi).common.height,
        &*(&raw const (*cpi).resize_pending_params),
    ))
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_loopfilter_used(cm: *const AV1_COMMON) -> i32 {
    i32::from(core::is_loopfilter_used(
        (*cm).features.coded_lossless,
        (*cm).tiles.large_scale,
    ))
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON` with valid `seq_params`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_cdef_used(cm: *const AV1_COMMON) -> i32 {
    i32::from(core::is_cdef_used(
        (*(*cm).seq_params).enable_cdef,
        (*cm).features.coded_lossless,
        (*cm).tiles.large_scale,
    ))
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON` with valid `seq_params`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_restoration_used(cm: *const AV1_COMMON) -> i32 {
    i32::from(core::is_restoration_used(
        (*(*cm).seq_params).enable_restoration,
        (*cm).features.all_lossless,
        (*cm).tiles.large_scale,
    ))
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn derive_skip_apply_postproc_filters(
    cpi: *const AV1_COMP,
    ul: i32,
    uc: i32,
    us: i32,
    ur: i32,
) -> u32 {
    EncEnv::new(cpi.cast_mut()).derive_skip_postproc(ul, uc, us, ur)
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_postproc_filter_default_params(cm: *mut AV1_COMMON) {
    core::set_postproc_filter_default_params(
        &mut *(&raw mut (*cm).lf),
        &mut *(&raw mut (*cm).cdef_info),
        &mut *(&raw mut (*cm).rst_info),
    );
}

// SAFETY: `tx_sf` must be a valid, non-null pointer to an initialized `TX_SPEED_FEATURES`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_inter_tx_size_search_level_one(
    tx_sf: *const TX_SPEED_FEATURES,
) -> i32 {
    i32::from(core::is_inter_tx_size_search_level_one(&*tx_sf))
}

// SAFETY: `sf` must be a valid, non-null pointer to an initialized `SPEED_FEATURES`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_lpf_opt_level(sf: *const SPEED_FEATURES) -> i32 {
    core::get_lpf_opt_level(&*sf)
}

#[inline]
pub(crate) extern "C-unwind" fn is_switchable_motion_mode_allowed(
    allow_warped_motion: bool,
    enable_obmc: bool,
) -> bool {
    core::is_switchable_motion_mode_allowed(allow_warped_motion, enable_obmc)
}

// SAFETY: `cpi`, `dq`, `dlf`, `sk`, `rf` (8 `i32`s each), and optional `map` (`rows*cols` when dimensions match `mi_rows*mi_cols`) must be valid.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_set_roi_map(
    cpi: *mut AV1_COMP,
    map: *mut u8,
    rows: u32,
    cols: u32,
    dq: *mut i32,
    dlf: *mut i32,
    sk: *mut i32,
    rf: *mut i32,
) -> i32 {
    let mp = &(*cpi).common.mi_params;
    let dims_ok = mp.mi_rows >= 0
        && mp.mi_cols >= 0
        && mp.mi_rows as u32 == rows
        && mp.mi_cols as u32 == cols;
    let m = (!map.is_null() && dims_ok)
        .then(|| ::core::slice::from_raw_parts(map, (rows as usize) * (cols as usize)));
    core::set_roi_map(
        &mut EncEnv::new(cpi),
        m,
        rows,
        cols,
        &*(dq as *const [i32; 8]),
        &*(dlf as *const [i32; 8]),
        &*(sk as *const [i32; 8]),
        &*(rf as *const [i32; 8]),
    )
}

// SAFETY: `cpi` and optional `new_map` (`rows*cols` bytes when dimensions match `mb_rows*mb_cols`) must be valid.
pub unsafe extern "C-unwind" fn av1_set_active_map(
    cpi: *mut AV1_COMP,
    new_map: *mut u8,
    rows: i32,
    cols: i32,
) -> i32 {
    let mp = &(*cpi).common.mi_params;
    let dims_ok = rows >= 0 && cols >= 0 && rows == mp.mb_rows && cols == mp.mb_cols;
    let m = (!new_map.is_null() && dims_ok)
        .then(|| ::core::slice::from_raw_parts(new_map, (rows as usize) * (cols as usize)));
    core::set_active_map(&mut EncEnv::new(cpi), m, rows, cols)
}

// SAFETY: `cpi` and optional `new_map` (`rows*cols` writable bytes when dimensions match `mb_rows*mb_cols`) must be valid.
pub unsafe extern "C-unwind" fn av1_get_active_map(
    cpi: *mut AV1_COMP,
    new_map: *mut u8,
    rows: i32,
    cols: i32,
) -> i32 {
    let mp = &(*cpi).common.mi_params;
    let dims_ok = rows >= 0 && cols >= 0 && rows == mp.mb_rows && cols == mp.mb_cols;
    let out = (!new_map.is_null() && dims_ok).then(|| {
        ::core::slice::from_raw_parts_mut(
            new_map.cast::<MaybeUninit<u8>>(),
            (rows as usize) * (cols as usize),
        )
    });
    core::get_active_map(&mut EncEnv::new(cpi), out, rows, cols)
}

// SAFETY: initializes process-global RTCD dispatch tables and lookup tables; called once per encoder init.
pub unsafe extern "C-unwind" fn av1_initialize_enc(usage: u32, end_usage: aom_rc_mode) {
    let ai = usage == AOM_USAGE_ALL_INTRA;
    av1_rtcd();
    aom_dsp_rtcd();
    aom_scale_rtcd();
    av1_init_intra_predictors();
    av1_init_me_luts();
    if !ai {
        av1_init_wedge_masks();
    }
    if !ai || end_usage as u32 != AOM_Q as u32 {
        av1_rc_init_minq_luts();
    }
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
pub unsafe extern "C-unwind" fn av1_new_framerate(cpi: *mut AV1_COMP, framerate: f64) {
    (*cpi).framerate = core::normalize_framerate(framerate);
    av1_rc_update_framerate(cpi, (*cpi).common.width, (*cpi).common.height);
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON` with valid `seq_params`.
pub unsafe extern "C-unwind" fn av1_get_compression_ratio(cm: *const AV1_COMMON, sz: usize) -> f64 {
    core::get_compression_ratio(
        (*cm).superres_upscaled_width,
        (*cm).height,
        (*(*cm).seq_params).profile,
        sz,
    )
}

// SAFETY: `cpi` must be a valid, non-null `AV1_COMP` with valid `ppi` and `seq_params`.
pub unsafe extern "C-unwind" fn av1_update_frame_size(cpi: *mut AV1_COMP) {
    core::update_frame_size(&mut EncEnv::new(cpi));
}

// SAFETY: `ppi` must be a valid, non-null pointer to an initialized `AV1_PRIMARY`.
pub unsafe extern "C-unwind" fn av1_set_svc_seq_params(ppi: *mut AV1_PRIMARY) {
    core::set_svc_seq_params(
        &mut *(&raw mut (*ppi).seq_params),
        (*ppi).number_spatial_layers,
        (*ppi).number_temporal_layers,
    );
}

// SAFETY: `ppi`, `oxcf`, and optional `changed` must be valid.
pub unsafe extern "C-unwind" fn av1_change_config_seq(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
    changed: *mut bool,
) {
    core::change_config_seq(
        &mut PpiEnv::new(ppi),
        &*oxcf,
        (!changed.is_null()).then(|| &mut *changed),
    );
}

// SAFETY: `cpi` and `oxcf` must be valid with an active `jump::scope` on `cpi->common.error`.
pub unsafe extern "C-unwind" fn av1_change_config(
    cpi: *mut AV1_COMP,
    oxcf: *const AV1EncoderConfig,
    changed: bool,
) {
    core::change_config(&mut EncEnv::new(cpi), &*oxcf, changed);
}

// SAFETY: `oxcf` and optional `pkt_list_head` must be valid.
pub unsafe extern "C-unwind" fn av1_create_primary_compressor(
    pkt_list_head: *mut aom_codec_pkt_list,
    num_lap: i32,
    oxcf: *const AV1EncoderConfig,
) -> *mut AV1_PRIMARY {
    let ppi = aom_memalign(32, ::core::mem::size_of::<AV1_PRIMARY>()) as *mut AV1_PRIMARY;
    if ppi.is_null() {
        return ::core::ptr::null_mut();
    }
    memset(ppi as *mut _, 0, ::core::mem::size_of::<AV1_PRIMARY>());
    (*ppi).output_pkt_list = pkt_list_head;
    let res = crate::jump::scope((&raw mut (*ppi).error.jmp).cast(), || {
        (*ppi).error.setjmp = 1;
        core::create_primary_compressor_inner(&mut PpiEnv::new(ppi), num_lap, &*oxcf);
        (*ppi).error.setjmp = 0;
        ppi
    });
    if let Some(v) = res {
        v
    } else {
        (*ppi).error.setjmp = 0;
        av1_remove_primary_compressor(ppi);
        ::core::ptr::null_mut()
    }
}

// SAFETY: `ppi`, `oxcf`, and `pool` must be valid, non-null pointers to initialized structs.
pub unsafe extern "C-unwind" fn av1_create_compressor(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
    pool: *mut BufferPool,
    stage: COMPRESSOR_STAGE,
    lap_lag: i32,
) -> *mut AV1_COMP {
    let cpi = aom_memalign(32, ::core::mem::size_of::<AV1_COMP>()) as *mut AV1_COMP;
    if cpi.is_null() {
        return ::core::ptr::null_mut();
    }
    memset(cpi as *mut _, 0, ::core::mem::size_of::<AV1_COMP>());
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    ((*cpi).ppi, (*cm).seq_params, (*cm).buffer_pool) = (ppi, &raw mut (*ppi).seq_params, pool);
    (*cm).error = aom_calloc(1, ::core::mem::size_of::<aom_internal_error_info>()) as *mut _;
    if (*cm).error.is_null() {
        aom_free(cpi as *mut _);
        return ::core::ptr::null_mut();
    }
    let res = crate::jump::scope((&raw mut (*(*cm).error).jmp).cast(), || {
        (*(*cm).error).setjmp = 1;
        core::create_compressor_inner(&mut EncEnv::new(cpi), &*oxcf, stage, lap_lag);
        (*(*cm).error).setjmp = 0;
        cpi
    });
    if let Some(v) = res {
        v
    } else {
        (*(*cm).error).setjmp = 0;
        av1_remove_compressor(cpi);
        ::core::ptr::null_mut()
    }
}

// SAFETY: `ppi` may be null or a valid pointer previously returned by `av1_create_primary_compressor`.
pub unsafe extern "C-unwind" fn av1_remove_primary_compressor(ppi: *mut AV1_PRIMARY) {
    if ppi.is_null() {
        return;
    }
    let td = &raw mut (*ppi).tpl_data;
    av1_tf_info_free(&raw mut (*ppi).tf_info);
    for p in (*ppi).level_params.level_info {
        aom_free(p as *mut _);
    }
    av1_lookahead_destroy((*ppi).lookahead);
    aom_free((*ppi).tpl_sb_rdmult_scaling_factors as *mut _);
    aom_free((*td).txfm_stats_list as *mut _);
    (*ppi).tpl_sb_rdmult_scaling_factors = ::core::ptr::null_mut();
    let pool = (&raw mut (*td).tpl_rec_pool).cast::<YV12_BUFFER_CONFIG>();
    for f in 0..MAX_LAG_BUFFERS as usize {
        aom_free((*td).tpl_stats_pool[f] as *mut _);
        aom_free_frame_buffer(pool.add(f));
        aom_free_frame_buffer(&raw mut (*td).prev_gop_arf_src);
        aom_free_frame_buffer(&raw mut (*td).prev_gop_arf_tpl_recon);
        ((*td).prev_gop_arf_disp_order, (*td).tpl_stats_pool[f]) = (-1, ::core::ptr::null_mut());
    }
    av1_tpl_dealloc(&raw mut (*td).tpl_mt_sync);
    av1_terminate_workers(ppi);
    free_thread_data(ppi);
    aom_free((*ppi).p_mt_info.tile_thr_data as *mut _);
    aom_free((*ppi).p_mt_info.workers as *mut _);
    (*ppi).p_mt_info.tile_thr_data = ::core::ptr::null_mut();
    (*ppi).p_mt_info.workers = ::core::ptr::null_mut();
    (*ppi).p_mt_info.num_workers = 0;
    aom_free(ppi as *mut _);
}

// SAFETY: `cpi` may be null or a valid pointer previously returned by `av1_create_compressor`.
pub unsafe extern "C-unwind" fn av1_remove_compressor(cpi: *mut AV1_COMP) {
    if cpi.is_null() {
        return;
    }
    let (cm, mt, td, mb) = (
        &raw mut (*cpi).common,
        &raw mut (*cpi).mt_info,
        &raw mut (*cpi).td,
        &raw mut (*cpi).td.mb,
    );
    if !(*cm).error.is_null() {
        fill_err_detail(&mut (*(*cm).error).detail);
        aom_free((*cm).error as *mut _);
    }
    for m in [
        (*mt).enc_row_mt.mutex_,
        (*mt).gm_sync.mutex_,
        (*mt).tpl_row_mt.mutex_,
        (*mt).pack_bs_sync.mutex_,
    ] {
        if !m.is_null() {
            crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(m));
            aom_free(m as *mut _);
        }
    }
    if !(*mt).enc_row_mt.cond_.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::CondDestroy((*mt).enc_row_mt.cond_));
        aom_free((*mt).enc_row_mt.cond_ as *mut _);
    }
    av1_row_mt_mem_dealloc(cpi);
    if (*mt).num_workers > 1 {
        av1_row_mt_sync_mem_dealloc(&raw mut (*(*cpi).ppi).intra_row_mt_sync);
        av1_loop_filter_dealloc(&raw mut (*mt).lf_row_sync);
        av1_cdef_mt_dealloc(&raw mut (*mt).cdef_sync);
        av1_loop_restoration_dealloc(&raw mut (*mt).lr_row_sync);
        av1_tf_mt_dealloc(&raw mut (*mt).tf_sync);
    }
    let np = av1_num_planes(cm);
    dealloc_context_buffers_ext(&raw mut (*cpi).mbmi_ext_info);
    av1_cyclic_refresh_free((*cpi).cyclic_refresh);
    release_obmc_buffers(&raw mut (*mb).obmc_buffer);
    av1_free_pc_tree_recursive(
        (*td).pc_root,
        np,
        0,
        0,
        (*cpi).sf.part_sf.partition_search_type,
    );
    av1_hash_table_destroy(&raw mut (*mb).intrabc_hash_info.intrabc_hash_table);
    av1_free_pmc((*td).firstpass_ctx, np);
    tf_dealloc_data(&raw mut (*td).tf_data, (*cpi).tf_ctx.is_highbitdepth);
    tpl_dealloc_temp_buffers(&raw mut (*td).tpl_tmp_buffers);
    gm_dealloc_data(&raw mut (*td).gm_data);
    av1_cdef_dealloc_data((*cpi).cdef_search_ctx);
    av1_dealloc_mb_data(mb, np);
    av1_dealloc_mb_wiener_var_pred_buf(td);
    av1_free_txb_buf(cpi);
    av1_free_context_buffers(cm);
    av1_free_restoration_buffers(cm);
    av1_free_firstpass_data(&raw mut (*cpi).firstpass_data);
    if is_stat_generation_stage(cpi) == 0 {
        av1_free_cdef_buffers(
            cm,
            &raw mut (*(*cpi).ppi).p_mt_info.cdef_worker,
            &raw mut (*mt).cdef_sync,
        );
    }
    for pl in 0..np as usize {
        aom_free((*cpi).pick_lr_ctxt.rusi[pl] as *mut _);
    }
    for fb in [
        &raw mut (*cpi).last_frame_uf,
        &raw mut (*cpi).trial_frame_rst,
        &raw mut (*cpi).scaled_source,
        &raw mut (*cpi).scaled_last_source,
        &raw mut (*cpi).orig_source,
        &raw mut (*cpi).svc.source_last_TL0,
    ] {
        aom_free_frame_buffer(fb);
    }
    free_token_info(&raw mut (*cpi).token_info);
    av1_free_shared_coeff_buffer(&raw mut (*td).shared_coeff_buf);
    av1_free_sms_tree(td);
    release_compound_type_rd_buffers(&raw mut (*mb).comp_rd_buffer);
    if !(*cpi).denoise_and_model.is_null() {
        aom_denoise_and_model_free((*cpi).denoise_and_model);
    }
    if !(*cpi).film_grain_table.is_null() {
        aom_film_grain_table_free((*cpi).film_grain_table);
        aom_free((*cpi).film_grain_table as *mut _);
    }
    if (*(*cpi).ppi).use_svc != 0 {
        av1_free_svc_cyclic_refresh(cpi);
    }
    if (*cpi).oxcf.enable_rate_guide_deltaq != 0 {
        aom_free((*cpi).prep_rate_estimates as *mut _);
        aom_free((*cpi).ext_rate_distribution as *mut _);
    }
    for p in [
        (*td).tctx as *mut ::core::ffi::c_void,
        (*cpi).tile_data as *mut _,
        (*cpi).enc_seg.map as *mut _,
        (*cpi).active_map.map as *mut _,
        (*cpi).roi.roi_map as *mut _,
        (*cpi).ssim_rdmult_scaling_factors as *mut _,
        (*cpi).tpl_rdmult_scaling_factors as *mut _,
        (*td).mv_costs_alloc as *mut _,
        (*td).dv_costs_alloc as *mut _,
        (*mb).sb_stats_cache as *mut _,
        (*mb).sb_fp_stats as *mut _,
        (*mb).intrabc_hash_info.hash_value_buffer[0] as *mut _,
        (*mb).intrabc_hash_info.hash_value_buffer[1] as *mut _,
        (*cm).tpl_mvs as *mut _,
        (*td).pixel_gradient_info as *mut _,
        (*td).src_var_info_of_4x4_sub_blocks as *mut _,
        (*td).vt64x64 as *mut _,
        (*cpi).cdef_search_ctx as *mut _,
        (*cpi).pick_lr_ctxt.dgd_avg as *mut _,
        (*mb).palette_buffer as *mut _,
        (*mb).tmp_conv_dst as *mut _,
        (*mb).upsample_pred as *mut _,
        (*mb).tmp_pred_bufs[0] as *mut _,
        (*mb).tmp_pred_bufs[1] as *mut _,
        (*cpi).svc.layer_context as *mut _,
        (*cpi).consec_zero_mv as *mut _,
        (*cpi).src_sad_blk_64x64 as *mut _,
        (*cpi).mb_weber_stats as *mut _,
        (*cpi).mb_delta_q as *mut _,
    ] {
        aom_free(p);
    }
    ((*cpi).tile_data, (*cpi).allocated_tiles) = (::core::ptr::null_mut(), 0);
    av1_remove_common(cm);
    aom_free(cpi as *mut _);
}

// SAFETY: `out` must be writable when `flags` is in range.
pub unsafe extern "C-unwind" fn av1_use_as_reference(out: *mut i32, flags: i32) -> i32 {
    if let Some(v) = core::validate_use_as_reference(flags) {
        *out = v;
        0
    } else {
        -1
    }
}

// SAFETY: `cpi` and `sd` must be valid, non-null pointers to initialized structs.
pub unsafe extern "C-unwind" fn av1_copy_reference_enc(
    cpi: *mut AV1_COMP,
    idx: i32,
    sd: *mut YV12_BUFFER_CONFIG,
) -> i32 {
    let (cm, cfg) = (
        &raw mut (*cpi).common,
        get_ref_frame(&raw mut (*cpi).common, idx),
    );
    if !cfg.is_null() {
        aom_yv12_copy_frame_c(cfg, sd, av1_num_planes(cm));
        0
    } else {
        -1
    }
}

// SAFETY: `cpi` and `sd` must be valid, non-null pointers to initialized structs.
pub unsafe extern "C-unwind" fn av1_set_reference_enc(
    cpi: *mut AV1_COMP,
    idx: i32,
    sd: *mut YV12_BUFFER_CONFIG,
) -> i32 {
    let (cm, cfg) = (
        &raw mut (*cpi).common,
        get_ref_frame(&raw mut (*cpi).common, idx),
    );
    if !cfg.is_null() {
        aom_yv12_copy_frame_c(sd, cfg, av1_num_planes(cm));
        0
    } else {
        -1
    }
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_set_mv_search_params(cpi: *mut AV1_COMP) {
    EncEnv::new(cpi).set_mv_search_params();
}

// SAFETY: When `rows > 0 && cols > 0`, `src` must cover `(rows - 1) * stride + cols` readable bytes.
pub unsafe extern "C-unwind" fn av1_find_dominant_value(
    src: *const u8,
    stride: i32,
    rows: i32,
    cols: i32,
) -> u8 {
    if rows <= 0 || cols <= 0 {
        return 0;
    }
    let (r, c, s) = (rows as usize, cols as usize, stride as usize);
    core::find_dominant_value(::core::slice::from_raw_parts(src, (r - 1) * s + c), s, r, c)
}

// SAFETY: When `rows > 0 && cols > 0`, `src` and non-overlapping `dst` must cover `rows x cols` with their strides.
pub unsafe extern "C-unwind" fn av1_dilate_block(
    src: *const u8,
    ss: i32,
    dst: *mut u8,
    ds: i32,
    rows: i32,
    cols: i32,
) {
    if rows <= 0 || cols <= 0 {
        return;
    }
    let (r, c, ss, ds) = (rows as usize, cols as usize, ss as usize, ds as usize);
    core::dilate_block(
        ::core::slice::from_raw_parts(src, (r - 1) * ss + c),
        ss,
        ::core::slice::from_raw_parts_mut(dst.cast::<MaybeUninit<u8>>(), (r - 1) * ds + c),
        ds,
        r,
        c,
    );
}

// SAFETY: `cpi` and `features` must be valid, non-null pointers to initialized structs.
pub unsafe extern "C-unwind" fn av1_set_screen_content_options(
    cpi: *mut AV1_COMP,
    features: *mut FeatureFlags,
) {
    core::set_screen_content_options(&mut EncEnv::new(cpi));
    if !::core::ptr::eq(features, &raw mut (*cpi).common.features) {
        (
            (*features).allow_screen_content_tools,
            (*features).allow_intrabc,
        ) = (
            (*cpi).common.features.allow_screen_content_tools,
            (*cpi).common.features.allow_intrabc,
        );
    }
}

// SAFETY: `cpi` must be a valid, non-null `AV1_COMP` with valid `ppi` and `seq_params`.
pub unsafe extern "C-unwind" fn av1_check_initial_width(
    cpi: *mut AV1_COMP,
    hbd: i32,
    sx: i32,
    sy: i32,
) -> aom_codec_err_t {
    core::check_initial_width(&mut EncEnv::new(cpi), hbd, sx, sy)
}

// SAFETY: `cpi` must be a valid, non-null `AV1_COMP` with active `jump::scope` on `cm->error`.
pub unsafe extern "C-unwind" fn av1_set_frame_size(cpi: *mut AV1_COMP, w: i32, h: i32) {
    core::set_frame_size(&mut EncEnv::new(cpi), w, h);
}

// SAFETY: `cpi`, `dest` (`len` bytes), `fi`, `fp`, and `fsz` must be valid.
pub unsafe extern "C-unwind" fn av1_encode(
    cpi: *mut AV1_COMP,
    dest: *mut u8,
    len: usize,
    fi: *const EncodeFrameInput,
    fp: *const EncodeFrameParams,
    fsz: *mut usize,
) -> i32 {
    let dest_slice = ::core::slice::from_raw_parts_mut(
        if dest.is_null() {
            ::core::ptr::NonNull::dangling().as_ptr()
        } else {
            dest.cast::<MaybeUninit<u8>>()
        },
        len,
    );
    core::encode(&mut EncEnv::new(cpi), dest_slice, &*fi, &*fp, &mut *fsz)
}

// SAFETY: `cpi` and `sd` must be valid, non-null pointers to initialized structs.
pub unsafe extern "C-unwind" fn av1_receive_raw_frame(
    cpi: *mut AV1_COMP,
    fl: aom_enc_frame_flags_t,
    sd: *const YV12_BUFFER_CONFIG,
    ts: i64,
    te: i64,
) -> i32 {
    core::receive_raw_frame(&mut EncEnv::new(cpi), fl, &*sd, ts, te)
}

// SAFETY: `cpi` and `cd` must be valid, non-null pointers to initialized structs with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_post_encode_updates(
    cpi: *mut AV1_COMP,
    cd: *const AV1_COMP_DATA,
) {
    core::post_encode_updates(&mut EncEnv::new(cpi), &*cd);
}

// SAFETY: `cpi` and `cd` (`cx_data` writable for `cx_data_sz`) must be valid.
pub unsafe extern "C-unwind" fn av1_get_compressed_data(
    cpi: *mut AV1_COMP,
    cd: *mut AV1_COMP_DATA,
) -> i32 {
    let err = (*cpi).common.error;
    let res = crate::jump::scope((&raw mut (*err).jmp).cast(), || {
        (*err).setjmp = 1;
        let r = core::get_compressed_data_inner(&mut EncEnv::new(cpi), &mut *cd);
        (*err).setjmp = 0;
        r
    });
    if let Some(v) = res {
        v
    } else {
        (*err).setjmp = 0;
        (*err).error_code as i32
    }
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
pub unsafe extern "C-unwind" fn av1_release_scaled_references_fpmt(cpi: *mut AV1_COMP) {
    (*cpi).scaled_ref_buf = [::core::ptr::null_mut(); INTER_REFS_PER_FRAME as usize];
}

// SAFETY: `bp` must be valid with `frame_bufs` covering `num_frame_bufs`.
pub unsafe extern "C-unwind" fn av1_decrement_ref_counts_fpmt(bp: *mut BufferPool, map: i32) {
    for i in 0..(*bp).num_frame_bufs as i32 {
        if map & (1 << i) != 0 {
            (*(*bp).frame_bufs.offset(i as isize)).ref_count -= 1;
        }
    }
}

// SAFETY: `ppi` must be valid with `cpi` and `parallel_cpi[1..num_fp_contexts]`.
pub unsafe extern "C-unwind" fn av1_init_sc_decisions(ppi: *mut AV1_PRIMARY) {
    PpiEnv::new(ppi).init_sc_decisions();
}

// SAFETY: `ppi` and `cd` (`cx_data` writable for `cx_data_sz`) must be valid.
pub unsafe extern "C-unwind" fn av1_get_parallel_frame_enc_data(
    ppi: *mut AV1_PRIMARY,
    cd: *mut AV1_COMP_DATA,
) -> *mut AV1_COMP {
    core::get_parallel_frame_enc_data(&mut PpiEnv::new(ppi), &mut *cd);
    (*ppi).cpi
}

// SAFETY: `cd`, `ppi`, and `map` must be valid.
pub unsafe extern "C-unwind" fn av1_init_parallel_frame_context(
    cd: *const AV1_COMP_DATA,
    ppi: *mut AV1_PRIMARY,
    map: *mut i32,
) -> i32 {
    core::init_parallel_frame_context(&*cd, &mut PpiEnv::new(ppi), &mut *map)
}

// SAFETY: `cpi` and `dest` must be valid, non-null pointers to initialized structs.
pub unsafe extern "C-unwind" fn av1_get_preview_raw_frame(
    cpi: *mut AV1_COMP,
    dest: *mut YV12_BUFFER_CONFIG,
) -> i32 {
    EncEnv::new(cpi).get_preview_frame(&mut *dest)
}

// SAFETY: `cpi` and `frame` must be valid, non-null pointers to initialized structs.
pub unsafe extern "C-unwind" fn av1_get_last_show_frame(
    cpi: *mut AV1_COMP,
    frame: *mut YV12_BUFFER_CONFIG,
) -> i32 {
    if (*cpi).last_show_frame_buf.is_null() || (*cpi).oxcf.algo_cfg.skip_postproc_filtering {
        return -1;
    }
    *frame = (*(*cpi).last_show_frame_buf).buf;
    0
}

// SAFETY: `cm`, `nf`, and `sd` must be valid, non-null pointers to initialized structs.
pub unsafe extern "C-unwind" fn av1_copy_new_frame_enc(
    cm: *mut AV1_COMMON,
    nf: *mut YV12_BUFFER_CONFIG,
    sd: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    if equal_dimensions_and_border(nf, sd) == 0 {
        aom_internal_error((*cm).error, AOM_CODEC_ERROR, ERR_DIMS.as_ptr().cast());
    } else {
        aom_yv12_copy_frame_c(nf, sd, av1_num_planes(cm));
    }
    (*(*cm).error).error_code
}

// SAFETY: `oxcf` and `rp` must be valid, non-null pointers to initialized structs.
pub unsafe extern "C-unwind" fn av1_set_internal_size(
    oxcf: *mut AV1EncoderConfig,
    rp: *mut ResizePendingParams,
    hm: AOM_SCALING_MODE,
    vm: AOM_SCALING_MODE,
) -> i32 {
    apply_internal_size_safe(&mut *oxcf, &mut *rp, hm, vm)
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
pub unsafe extern "C-unwind" fn av1_get_quantizer(cpi: *mut AV1_COMP) -> i32 {
    (*cpi).common.quant_params.base_qindex
}

// SAFETY: `frame_size` must be writable with `*frame_size <= buffer_size` and `buffer` writable for `buffer_size` bytes.
pub unsafe extern "C-unwind" fn av1_convert_sect5obus_to_annexb(
    buffer: *mut u8,
    buffer_size: usize,
    frame_size: *mut usize,
) -> i32 {
    let buf = (!buffer.is_null() && *frame_size > 0)
        .then(|| ::core::slice::from_raw_parts_mut(buffer.cast::<MaybeUninit<u8>>(), buffer_size));
    convert_sect5obus_to_annexb_safe(buf, buffer_size, &mut *frame_size)
}

// SAFETY: `cpi` must be a valid, non-null `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_apply_encoding_flags(
    cpi: *mut AV1_COMP,
    flags: aom_enc_frame_flags_t,
) {
    core::apply_encoding_flags(
        flags,
        &*(&raw const (*cpi).oxcf.tool_cfg),
        &*(&raw const (*cpi).oxcf.kf_cfg),
        &mut *(&raw mut (*(*cpi).ppi).rtc_ref),
        &mut *(&raw mut (*cpi).ext_flags),
    );
}

// SAFETY: `ppi` may be null or a valid `AV1_PRIMARY` with valid `cpi`; returns a `malloc`-allocated `aom_fixed_buf_t` or null.
pub unsafe extern "C-unwind" fn av1_get_global_headers(
    ppi: *mut AV1_PRIMARY,
) -> *mut aom_fixed_buf_t {
    if ppi.is_null() {
        ::core::ptr::null_mut()
    } else {
        PpiEnv::new(ppi).get_global_headers()
    }
}

// ---- Bottom pub(crate) helpers ----

// SAFETY: `cpi` must be a valid, non-null `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_need_dv_costs(cpi: *const AV1_COMP) -> bool {
    core::need_dv_costs(
        (*cpi).sf.rt_sf.use_nonrd_pick_mode,
        (*cpi).sf.rt_sf.rt_use_intrabc,
        av1_allow_intrabc(&raw const (*cpi).common) != 0,
        is_stat_generation_stage(cpi) != 0,
    )
}

#[inline]
pub(crate) extern "C-unwind" fn av1_pixels_to_mi(pixels: i32) -> i32 {
    core::pixels_to_mi(pixels)
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_resize_scaled(cm: *const AV1_COMMON) -> i32 {
    i32::from(core::resize_scaled(
        (*cm).superres_upscaled_width,
        (*cm).superres_upscaled_height,
        (*cm).render_width,
        (*cm).render_height,
    ))
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_use_hash_me(cpi: *const AV1_COMP) -> i32 {
    let cm = &raw const (*cpi).common;
    i32::from(core::use_hash_me(
        (*cm).features.allow_screen_content_tools,
        (*cm).features.allow_intrabc,
        frame_is_intra_only(cm) != 0,
    ))
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn cond_cost_list(
    cpi: *const AV1_COMP,
    cl: *mut i32,
) -> *mut i32 {
    if core::use_fullpel_cost_list(
        (*cpi).sf.mv_sf.subpel_search_method,
        (*cpi).sf.mv_sf.use_fullpel_costlist,
    ) {
        cl
    } else {
        ::core::ptr::null_mut()
    }
}

#[inline]
pub(crate) extern "C-unwind" fn get_chessboard_index(frame_index: i32) -> i32 {
    core::get_chessboard_index(frame_index)
}

// SAFETY: `g` must be valid with `i` in `0..MAX_STATIC_GF_GROUP_LENGTH`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_frame_update_type(
    g: *const GF_GROUP,
    i: i32,
) -> FRAME_UPDATE_TYPE {
    (*g).update_type[i as usize]
}

#[inline]
pub(crate) extern "C-unwind" fn get_mi_ext_idx(
    mi_row: i32,
    mi_col: i32,
    mi_alloc_bsize: BLOCK_SIZE,
    mbmi_ext_stride: i32,
) -> i32 {
    core::get_mi_ext_idx(mi_row, mi_col, mi_alloc_bsize, mbmi_ext_stride)
}

// SAFETY: `sf` and `rf` (7 readable pointers) must be valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_frame_flags(
    sf: *const SPEED_FEATURES,
    rt: i32,
    rf: *mut *const YV12_BUFFER_CONFIG,
    ext: i32,
) -> i32 {
    let addrs = ::core::array::from_fn(|i| (*rf.add(i)) as usize);
    core::get_ref_frame_flags(rt != 0, (*sf).rt_sf.use_nonrd_altref_frame, &addrs, ext)
}

#[inline]
pub(crate) extern "C-unwind" fn is_altref_enabled(
    lag_in_frames: i32,
    enable_auto_arf: bool,
) -> i32 {
    i32::from(core::is_altref_enabled(lag_in_frames, enable_auto_arf))
}

// SAFETY: `g` must be valid with `idx` in range.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_frame_eligible_for_ref_pruning(
    g: *const GF_GROUP,
    sel: i32,
    pr: i32,
    idx: i32,
) -> i32 {
    i32::from(core::is_frame_eligible_for_ref_pruning(
        (*g).update_type[idx as usize],
        sel,
        pr,
    ))
}

// SAFETY: `g` must be valid with `i` in range.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_frame_tpl_eligible(g: *const GF_GROUP, i: u8) -> i32 {
    i32::from(core::is_frame_tpl_eligible((*g).update_type[i as usize]))
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_one_pass_rt_lag_params(cpi: *const AV1_COMP) -> i32 {
    i32::from(core::is_one_pass_rt_lag_params(
        (*cpi).oxcf.pass,
        (*cpi).oxcf.gf_cfg.lag_in_frames,
        (*cpi).oxcf.mode,
    ))
}

// SAFETY: `m`, `e`, `x`, and `xd` must be valid for `(r, c)`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_mode_info_offsets(
    m: *const CommonModeInfoParams,
    e: *const MBMIExtFrameBufferInfo,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    r: i32,
    c: i32,
) {
    set_mi_offsets(m, xd, r, c);
    (*x).mbmi_ext_frame =
        (*e).frame_base
            .offset(core::get_mi_ext_idx(r, c, (*m).mi_alloc_bsize, (*e).stride) as isize);
}

// SAFETY: `x` must be a valid, non-null writable pointer to an initialized `MACROBLOCK`.
#[inline]
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe extern "C-unwind" fn set_pixels_to_frame_edge(
    x: *mut MACROBLOCK,
    bw: i32,
    bh: i32,
    mc: i32,
    mr: i32,
    mcs: i32,
    mrs: i32,
    fw: i32,
    fh: i32,
    pad: bool,
) {
    ((*x).pix_to_bottom_edge, (*x).pix_to_right_edge) =
        core::compute_pixels_to_frame_edge(bw, bh, mc, mr, mcs, mrs, fw, fh, pad);
}

// SAFETY: `r` must be a valid, non-null pointer with `num != 0`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn ticks_to_timebase_units(
    r: *const aom_rational64_t,
    n: i64,
) -> i64 {
    core::ticks_to_timebase_units(&*r, n)
}

// SAFETY: `cpi` and `mi` must be valid, non-null pointers to initialized `AV1_COMP` and `MB_MODE_INFO`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn warped_motion_update_num_proj_ref(
    cpi: *const AV1_COMP,
    mi: *const MB_MODE_INFO,
) -> i32 {
    let (aw, ib, sm, mv, sr) = (
        (*cpi).oxcf.motion_mode_cfg.allow_warped_motion,
        is_inter_block(mi) != 0,
        (*mi).skip_mode(),
        is_motion_variation_allowed_bsize((*mi).bsize) != 0,
        has_second_ref(mi) != 0,
    );
    i32::from(core::warped_motion_update_num_proj_ref(aw, ib, sm, mv, sr))
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn test_level_selection_and_compression_ratio() {
        assert_eq!(
            core::select_base_level(320, 240, 30.0),
            SEQ_LEVEL_2_0 as i32 as AV1_LEVEL
        );
        assert_eq!(
            core::select_base_level(1920, 1080, 30.0),
            SEQ_LEVEL_4_0 as i32 as AV1_LEVEL
        );
        assert_eq!(
            core::select_base_level(1920, 1080, 60.0),
            SEQ_LEVEL_4_1 as i32 as AV1_LEVEL
        );
        assert_eq!(
            core::select_base_level(3840, 2160, 60.0),
            SEQ_LEVEL_5_1 as i32 as AV1_LEVEL
        );
        assert_eq!(
            core::select_base_level(16384, 16384, 120.0),
            SEQ_LEVEL_MAX as i32 as AV1_LEVEL
        );

        let cr0 = core::get_compression_ratio(1000, 1000, PROFILE_0 as BITSTREAM_PROFILE, 1128);
        // (1_000_000 * 15 >> 3) / (1128 - 128) = 1_875_000 / 1000 = 1875.0
        assert!((cr0 - 1875.0).abs() < 1e-9);
        // Small encoded size clamps denominator to 1
        let cr_small = core::get_compression_ratio(16, 16, PROFILE_1 as BITSTREAM_PROFILE, 64);
        assert!((cr_small - ((256_i64 * 30) >> 3) as f64).abs() < 1e-9);
    }

    #[test]
    fn test_tile_balancing_and_custom_tiles() {
        let mut tiles: CommonTileParams = unsafe { ::core::mem::zeroed() };
        tiles.max_width_sb = 64;
        tiles.max_height_sb = 64;
        tiles.min_log2_cols = 0;
        tiles.max_log2_cols = 4;
        tiles.min_log2_rows = 0;
        tiles.max_log2_rows = 4;

        // Auto-balance 10 SBs across 4 columns: sizes 2, 2, 3, 3 -> starts [0, 2, 4, 7, 10]
        core::auto_tile_size_balancing(&mut tiles, 10, 2, true);
        assert_eq!(tiles.uniform_spacing, 0);
        assert_eq!(tiles.cols, 4);
        assert_eq!(&tiles.col_start_sb[..5], &[0, 2, 4, 7, 10]);

        // Custom widths cycling across 11 SBs: [3, 4] -> starts [0, 3, 7, 10, 11]
        let mut tile_cfg: TileConfig = unsafe { ::core::mem::zeroed() };
        tile_cfg.tile_width_count = 2;
        tile_cfg.tile_height_count = 1;
        tile_cfg.tile_widths[0] = 3;
        tile_cfg.tile_widths[1] = 4;
        tile_cfg.tile_heights[0] = 5;
        core::configure_tile_cols(&mut tiles, &tile_cfg, 11, SCALE_NUMERATOR as u8);
        assert_eq!(tiles.cols, 4);
        assert_eq!(&tiles.col_start_sb[..5], &[0, 3, 7, 10, 11]);
        core::configure_tile_rows(&mut tiles, &tile_cfg, 12);
        assert_eq!(tiles.rows, 3);
        assert_eq!(&tiles.row_start_sb[..4], &[0, 5, 10, 12]);
    }

    #[test]
    fn test_scale_to_ratio_and_internal_size() {
        let mut oxcf: AV1EncoderConfig = unsafe { ::core::mem::zeroed() };
        oxcf.frm_dim_cfg.width = 1920;
        oxcf.frm_dim_cfg.height = 1080;
        oxcf.algo_cfg.enable_tpl_model = true;
        let mut pending = ResizePendingParams {
            width: 0,
            height: 0,
        };
        let ret = unsafe {
            av1_set_internal_size(&raw mut oxcf, &raw mut pending, AOME_THREEFOUR, AOME_ONETWO)
        };
        assert_eq!(ret, 0);
        assert_eq!(pending.width, (4 - 1 + 1920 * 3) / 4);
        assert_eq!(pending.height, (2 - 1 + 1080) / 2);
        assert_eq!(oxcf.resize_cfg.resize_mode as i32, RESIZE_FIXED as i32);
        assert!(!oxcf.algo_cfg.enable_tpl_model);

        let bad = unsafe {
            av1_set_internal_size(
                &raw mut oxcf,
                &raw mut pending,
                (AOME_ONETHREE as u32 + 1) as AOM_SCALING_MODE,
                AOME_NORMAL,
            )
        };
        assert_eq!(bad, -1);
    }

    #[test]
    fn test_recode_loop_q_updates_and_superres_rdcost() {
        let mut q = 80;
        let mut q_low = 0;
        let mut q_high = 200;
        let (seen, should_loop) =
            core::recode_update_q_for_min_cr(1.0, 200, 255, &mut q, &mut q_low, &mut q_high);
        assert!(seen);
        assert!(should_loop);
        // cr_ratio = 2.0 -> projected_q = 80 * 4 = 320, clamped to q + 32 = 112
        assert_eq!(q, 112);
        assert_eq!(q_low, 112);
        assert_eq!(q_high, 200);

        let mut q2 = 100;
        let mut ql2 = 20;
        let mut qh2 = 200;
        let changed = core::recode_update_q_for_forced_kf(
            10_000, 4_000, 500, 1_000, 200, &mut q2, &mut ql2, &mut qh2,
        );
        assert!(changed);
        assert_eq!(qh2, 99);
        assert_eq!(q2, 40);

        let sses = [1000, 900, 500, 800, 1200, 1300, 1400, 1500];
        let rates = [100, 100, 80, 100, 100, 100, 100, 100];
        let tile_ids = [0, 1, 2, 3, 4, 5, 6, 7];
        let (best_denom, best_sse, best_rate, best_tile, _) =
            core::select_best_superres_denom(&sses, &rates, &tile_ids, 256, AOM_BITS_10);
        assert_eq!(best_denom, SCALE_NUMERATOR + 3);
        assert_eq!(best_sse, 500);
        assert_eq!(best_rate, 80);
        assert_eq!(best_tile, 2);
    }

    #[test]
    fn test_annexb_conversion_with_uninit_tail_under_miri() {
        // Construct two Section 5 OBUs with obu_has_size_field = 1 (bit 1 set):
        // OBU 1: header 0x12 (type=2, ext=0, has_size=1), payload_size=3, payload=[0xAA, 0xBB, 0xCC]
        // OBU 2: header 0x36 (type=6, ext=1, has_size=1), ext=0x00, payload_size=2, payload=[0x11, 0x22]
        let input: [u8; 10] = [0x12, 0x03, 0xAA, 0xBB, 0xCC, 0x36, 0x00, 0x02, 0x11, 0x22];
        // Leave trailing capacity genuinely uninitialized to verify -Zmiri-recursive-validation.
        let mut buf: [MaybeUninit<u8>; 32] = [MaybeUninit::uninit(); 32];
        for (dst, &src) in buf[..input.len()].iter_mut().zip(input.iter()) {
            dst.write(src);
        }
        let mut frame_size = input.len();
        let rc = unsafe {
            av1_convert_sect5obus_to_annexb(
                buf.as_mut_ptr().cast::<u8>(),
                buf.len(),
                &raw mut frame_size,
            )
        };
        assert_eq!(rc, AOM_CODEC_OK as i32);
        // Annex B output:
        // OBU 1: size=4 (1+3), header=0x10 (has_size cleared), payload=[0xAA, 0xBB, 0xCC] -> 5 bytes
        // OBU 2: size=4 (2+2), header=[0x34, 0x00], payload=[0x11, 0x22] -> 5 bytes
        let expected: [u8; 10] = [0x04, 0x10, 0xAA, 0xBB, 0xCC, 0x04, 0x34, 0x00, 0x11, 0x22];
        assert_eq!(frame_size, expected.len());
        let actual: Vec<u8> = buf[..frame_size]
            .iter()
            .map(|b| unsafe { b.assume_init_read() })
            .collect();
        assert_eq!(actual, expected);

        // Truncated OBU payload must return AOM_CODEC_ERROR cleanly without reading OOB.
        let mut bad_buf: [MaybeUninit<u8>; 8] = [MaybeUninit::uninit(); 8];
        bad_buf[0].write(0x12);
        bad_buf[1].write(0x05); // claims 5 payload bytes, only 1 present
        bad_buf[2].write(0xFF);
        let mut bad_sz = 3;
        let bad_rc = unsafe {
            av1_convert_sect5obus_to_annexb(
                bad_buf.as_mut_ptr().cast::<u8>(),
                bad_buf.len(),
                &raw mut bad_sz,
            )
        };
        assert_eq!(bad_rc, AOM_CODEC_ERROR as i32);
    }

    #[test]
    fn test_find_dominant_value_and_dilate_block_uninit_dst() {
        // 3x3 block with stride 5 (extra 2 padding bytes per row, never read on last row)
        // Dominant value is 7 (appears 5 times), non-dominant is 1 (appears 4 times).
        let src: [u8; 13] = [
            1, 1, 7, 99, 99, // row 0
            1, 7, 7, 99, 99, // row 1
            1, 7, 7, // row 2 (tightly sized, no trailing padding)
        ];
        let dom = unsafe { av1_find_dominant_value(src.as_ptr(), 5, 3, 3) };
        assert_eq!(dom, 7);
        assert_eq!(unsafe { av1_find_dominant_value(src.as_ptr(), 5, 0, 3) }, 0);

        // Genuinely uninitialized output buffer with dilated_stride = 4 (> cols = 3)
        let mut dst: [MaybeUninit<u8>; 11] = [MaybeUninit::uninit(); 11];
        unsafe {
            av1_dilate_block(src.as_ptr(), 5, dst.as_mut_ptr().cast::<u8>(), 4, 3, 3);
        }
        // Every cell is 8-connected to a 7 except (0,0) which is neighbor of (1,1)=7 -> all 9 become 7!
        for r in 0..3 {
            for c in 0..3 {
                let val = unsafe { dst[r * 4 + c].assume_init_read() };
                assert_eq!(val, 7, "mismatch at ({r}, {c})");
            }
        }
    }

    #[test]
    fn test_active_map_roundtrip_and_uninit_output() {
        let mut cpi_box = unsafe { Box::<AV1_COMP>::new_zeroed().assume_init() };
        let mut active_buf = vec![0_u8; 64]; // 8x8 MI (2x2 MB)
        let mut seg_buf = vec![AM_SEGMENT_ID_INACTIVE as u8; 64];
        // Mark top-right 16x16 MB (r=0, c=1) as active via one 8x8 sub-entry (row 0, col 3)
        seg_buf[3] = AM_SEGMENT_ID_ACTIVE as u8;

        let cpi_ptr = Box::into_raw(cpi_box);
        unsafe {
            (*cpi_ptr).common.mi_params.mi_rows = 8;
            (*cpi_ptr).common.mi_params.mi_cols = 8;
            (*cpi_ptr).common.mi_params.mb_rows = 2;
            (*cpi_ptr).common.mi_params.mb_cols = 2;
            (*cpi_ptr).active_map.map = active_buf.as_mut_ptr();
            (*cpi_ptr).enc_seg.map = seg_buf.as_mut_ptr();

            let mut map_in: [u8; 4] = [1, 0, 0, 1];
            assert_eq!(av1_set_active_map(cpi_ptr, map_in.as_mut_ptr(), 2, 2), 0);
            assert_eq!((*cpi_ptr).active_map.enabled, 1);
            assert_eq!((*cpi_ptr).active_map.update, 1);
            assert_eq!((*cpi_ptr).rc.percent_blocks_inactive, 50);

            // Genuinely uninitialized output buffer for av1_get_active_map
            let mut map_out: [MaybeUninit<u8>; 4] = [MaybeUninit::uninit(); 4];
            assert_eq!(
                av1_get_active_map(cpi_ptr, map_out.as_mut_ptr().cast::<u8>(), 2, 2),
                0
            );
            let got: [u8; 4] = [
                map_out[0].assume_init_read(),
                map_out[1].assume_init_read(),
                map_out[2].assume_init_read(),
                map_out[3].assume_init_read(),
            ];
            assert_eq!(got, [0, 1, 0, 0]);

            // Disabled active map fills output with 1s
            (*cpi_ptr).active_map.enabled = 0;
            let mut map_out2: [MaybeUninit<u8>; 4] = [MaybeUninit::uninit(); 4];
            assert_eq!(
                av1_get_active_map(cpi_ptr, map_out2.as_mut_ptr().cast::<u8>(), 2, 2),
                0
            );
            for slot in &map_out2 {
                assert_eq!(slot.assume_init_read(), 1);
            }

            // Dimension mismatch returns -1
            assert_eq!(av1_set_active_map(cpi_ptr, map_in.as_mut_ptr(), 3, 2), -1);
            cpi_box = Box::from_raw(cpi_ptr);
        }
        drop(cpi_box);
        // Verify active_buf 4x4 expansion: top-left 4x4 is ACTIVE (0), top-right 4x4 is INACTIVE (3)
        assert_eq!(active_buf[0], AM_SEGMENT_ID_ACTIVE as u8);
        assert_eq!(active_buf[4], AM_SEGMENT_ID_INACTIVE as u8);
        assert_eq!(active_buf[4 * 8 + 4], AM_SEGMENT_ID_ACTIVE as u8);
    }

    #[test]
    fn test_init_ref_map_pair_deduplication_and_uninit_out() {
        let ppi_ptr = Box::into_raw(unsafe { Box::<AV1_PRIMARY>::new_zeroed().assume_init() });
        let cpi_ptr = Box::into_raw(unsafe { Box::<AV1_COMP>::new_zeroed().assume_init() });
        let buf_a = Box::into_raw(unsafe { Box::<RefCntBuffer>::new_zeroed().assume_init() });
        let buf_b = Box::into_raw(unsafe { Box::<RefCntBuffer>::new_zeroed().assume_init() });

        unsafe {
            (*cpi_ptr).ppi = ppi_ptr;
            (*cpi_ptr).gf_frame_index = 0;
            (*ppi_ptr).gf_group.update_type[0] = LF_UPDATE as i32 as FRAME_UPDATE_TYPE;
            (*buf_a).ref_count = 2;
            (*buf_a).display_order_hint = 10;
            (*buf_a).pyramid_level = 1;
            (*buf_b).ref_count = 1;
            (*buf_b).display_order_hint = 20;
            (*buf_b).pyramid_level = 2;

            (*cpi_ptr).common.ref_frame_map[0] = buf_a;
            (*cpi_ptr).common.ref_frame_map[1] = buf_b;
            (*cpi_ptr).common.ref_frame_map[2] = buf_a; // duplicate of slot 0
                                                        // slots 3..8 are null

            let mut out: [MaybeUninit<RefFrameMapPair>; 8] = [MaybeUninit::uninit(); 8];
            init_ref_map_pair(cpi_ptr, out.as_mut_ptr().cast::<RefFrameMapPair>());
            let p0 = out[0].assume_init_read();
            let p1 = out[1].assume_init_read();
            let p2 = out[2].assume_init_read();
            let p3 = out[3].assume_init_read();
            assert_eq!((p0.disp_order, p0.pyr_level), (10, 1));
            assert_eq!((p1.disp_order, p1.pyr_level), (20, 2));
            assert_eq!((p2.disp_order, p2.pyr_level), (-1, -1));
            assert_eq!((p3.disp_order, p3.pyr_level), (-1, -1));

            // KF_UPDATE fills all slots with -1
            (*ppi_ptr).gf_group.update_type[0] = KF_UPDATE as i32 as FRAME_UPDATE_TYPE;
            let mut out_kf: [MaybeUninit<RefFrameMapPair>; 8] = [MaybeUninit::uninit(); 8];
            init_ref_map_pair(cpi_ptr, out_kf.as_mut_ptr().cast::<RefFrameMapPair>());
            for slot in &out_kf {
                let p = slot.assume_init_read();
                assert_eq!((p.disp_order, p.pyr_level), (-1, -1));
            }

            drop(Box::from_raw(buf_b));
            drop(Box::from_raw(buf_a));
            drop(Box::from_raw(cpi_ptr));
            drop(Box::from_raw(ppi_ptr));
        }
    }

    #[test]
    fn test_encoding_flags_and_ref_frame_flags() {
        let tool_cfg: ToolCfg = ToolCfg {
            enable_ref_frame_mvs: true,
            error_resilient_mode: false,
            ..unsafe { ::core::mem::zeroed() }
        };
        let kf_cfg: KeyFrameCfg = unsafe { ::core::mem::zeroed() };
        let mut rtc_ref: RTC_REF = unsafe { ::core::mem::zeroed() };
        let mut ext_flags: ExternalFlags = unsafe { ::core::mem::zeroed() };

        let flags = (AOM_EFLAG_NO_REF_LAST
            | AOM_EFLAG_NO_REF_ARF
            | AOM_EFLAG_NO_UPD_GF
            | AOM_EFLAG_NO_UPD_ENTROPY
            | AOM_EFLAG_ERROR_RESILIENT) as aom_enc_frame_flags_t;
        core::apply_encoding_flags(flags, &tool_cfg, &kf_cfg, &mut rtc_ref, &mut ext_flags);

        let expected_ref = AOM_REFFRAME_ALL as i32
            ^ AOM_LAST_FLAG as i32
            ^ AOM_ALT_FLAG as i32
            ^ AOM_BWD_FLAG as i32
            ^ AOM_ALT2_FLAG as i32;
        assert_eq!(ext_flags.ref_frame_flags, expected_ref);
        assert!(ext_flags.refresh_frame.update_pending);
        assert!(ext_flags.refresh_frame.last_frame);
        assert!(!ext_flags.refresh_frame.golden_frame);
        assert!(ext_flags.use_ref_frame_mvs);
        assert!(ext_flags.use_error_resilient);
        assert!(!ext_flags.refresh_frame_context);
        assert!(ext_flags.refresh_frame_context_pending);

        // Duplicate reference frame pointers should drop lower-priority duplicate flags
        let addrs = [0x1000, 0x2000, 0x1000, 0x3000, 0x4000, 0x5000, 0x6000];
        let dedup = core::get_ref_frame_flags(false, 0, &addrs, AOM_REFFRAME_ALL as i32);
        // Priority slot 2 is BWDREF_FRAME (bit 4), which duplicates slot 0 (LAST_FRAME)
        assert_eq!(dedup & (1 << (BWDREF_FRAME as i32 - 1)), 0);
        assert_ne!(dedup & (1 << (LAST_FRAME as i32 - 1)), 0);
    }

    #[test]
    fn test_profile_validation_noise_clamping_and_global_header_pack() {
        assert!(core::validate_raw_frame_profile(
            PROFILE_0 as BITSTREAM_PROFILE,
            0,
            AOM_BITS_8,
            1,
            1
        )
        .is_ok());
        assert!(core::validate_raw_frame_profile(
            PROFILE_0 as BITSTREAM_PROFILE,
            0,
            AOM_BITS_8,
            0,
            0
        )
        .is_err());
        assert!(core::validate_raw_frame_profile(
            PROFILE_1 as BITSTREAM_PROFILE,
            0,
            AOM_BITS_10,
            0,
            0
        )
        .is_ok());
        assert!(core::validate_raw_frame_profile(
            PROFILE_1 as BITSTREAM_PROFILE,
            0,
            AOM_BITS_10,
            1,
            1
        )
        .is_err());
        assert!(core::validate_raw_frame_profile(
            PROFILE_2 as BITSTREAM_PROFILE,
            0,
            AOM_BITS_10,
            1,
            0
        )
        .is_ok());
        assert!(core::validate_raw_frame_profile(
            PROFILE_2 as BITSTREAM_PROFILE,
            0,
            AOM_BITS_10,
            1,
            1
        )
        .is_err());
        assert!(core::validate_raw_frame_profile(
            PROFILE_2 as BITSTREAM_PROFILE,
            0,
            AOM_BITS_12,
            1,
            1
        )
        .is_ok());

        assert_eq!(core::adjust_allintra_noise_level(0.05), 0.0);
        assert!((core::adjust_allintra_noise_level(1.1) - 1.5).abs() < 1e-6);
        assert_eq!(core::adjust_allintra_noise_level(9.0), 5.0);

        let mut header_buf = [0_u8; 512];
        header_buf[0] = 0xAA;
        header_buf[1] = 0xBB;
        header_buf[2] = 0xCC;
        let total = core::pack_global_header_obu(&mut header_buf, 3, |buf| {
            buf[0] = 0x0A; // OBU_SEQUENCE_HEADER with size field
            1
        })
        .unwrap();
        assert_eq!(total, 5);
        assert_eq!(&header_buf[..5], &[0x0A, 0x03, 0xAA, 0xBB, 0xCC]);
    }

    #[test]
    fn test_var_fn_tables_and_highbd_sad_shift_wrappers() {
        let mut fn_ptr = [unsafe { ::core::mem::zeroed::<aom_variance_fn_ptr_t>() }; 22];
        let dummy_vf = [None; 22];
        core::init_lowbd_var_fns(&mut fn_ptr, &dummy_vf);
        for bs in 0..22 {
            assert!(fn_ptr[bs].sdf.is_some());
            assert!(fn_ptr[bs].svf.is_some());
            assert!(fn_ptr[bs].osdf.is_some());
            assert!(fn_ptr[bs].msdf.is_some());
        }
        for bd in [8_u32, 10, 12] {
            core::init_highbd_var_fns(&mut fn_ptr, bd, &dummy_vf);
            for bs in 0..22 {
                assert!(fn_ptr[bs].sdf.is_some());
                assert!(fn_ptr[bs].sdx4df.is_some());
                assert!(fn_ptr[bs].sdx3df.is_some());
            }
        }
        // Verify 10-bit (>> 2) and 12-bit (>> 4) wrapper shift semantics on 4x4 block.
        let src16 = [100_u16; 16];
        let ref16 = [84_u16; 16]; // diff = 16 per pixel -> sum = 256
        let src_ptr = ((src16.as_ptr() as usize) >> 1) as *const u8;
        let ref_ptr = ((ref16.as_ptr() as usize) >> 1) as *const u8;
        unsafe {
            let s8 = aom_highbd_sad4x4_c(src_ptr, 4, ref_ptr, 4);
            let s10 = aom_highbd_sad4x4_bits10(src_ptr, 4, ref_ptr, 4);
            let s12 = aom_highbd_sad4x4_bits12(src_ptr, 4, ref_ptr, 4);
            assert_eq!(s8, 256);
            assert_eq!(s10, 256 >> 2);
            assert_eq!(s12, 256 >> 4);

            let refs = [ref_ptr; 4];
            let mut sads10 = [0_u32; 4];
            aom_highbd_sad4x4x4d_bits10(src_ptr, 4, refs.as_ptr(), 4, sads10.as_mut_ptr());
            assert_eq!(sads10, [64; 4]);
            let mut sads12 = [0_u32; 4];
            aom_highbd_sad4x4x4d_bits12(src_ptr, 4, refs.as_ptr(), 4, sads12.as_mut_ptr());
            assert_eq!(sads12, [16; 4]);
        }
    }

    #[test]
    fn test_order_hint_svc_and_stats_helpers() {
        let (disp, oh, pyr) = core::compute_order_hint_and_pyramid(120, 10, 6, 2, 4);
        assert_eq!(disp, 130);
        assert_eq!(oh, 130 % 128);
        assert_eq!(pyr, 2);

        let mut seq: SequenceHeader = unsafe { ::core::mem::zeroed() };
        seq.operating_points_cnt_minus_1 = 3; // 2 spatial x 2 temporal - 1
        core::set_svc_seq_params(&mut seq, 2, 2);
        assert!(seq.has_nonzero_operating_point_idc);
        assert_eq!(
            &seq.operating_point_idc[..4],
            &[0x0303, 0x0301, 0x0103, 0x0101]
        );

        let mut sec: FIRSTPASS_STATS = unsafe { ::core::mem::zeroed() };
        sec.frame = 10.0;
        sec.coded_error = 500.0;
        sec.duration = 1000.0;
        let mut frm: FIRSTPASS_STATS = unsafe { ::core::mem::zeroed() };
        frm.frame = 1.0;
        frm.coded_error = 125.0;
        frm.duration = 250.0;
        core::subtract_stats(&mut sec, &frm);
        assert_eq!(sec.frame, 9.0);
        assert_eq!(sec.coded_error, 375.0);
        assert_eq!(sec.duration, 750.0);

        let ratio = aom_rational64_t { num: 1000, den: 30 };
        assert_eq!(core::ticks_to_timebase_units(&ratio, 100), 3);
    }

    #[test]
    fn test_recode_update_q_for_smooth_buf_stops_at_worst_quality() {
        // Below worst_quality: step up by 10 (clamped to worst_quality) and request recode.
        let mut q = 148;
        let mut q_low = 120;
        let mut q_high = 152;
        assert!(core::recode_update_q_for_smooth_buf(
            160,
            &mut q,
            &mut q_low,
            &mut q_high
        ));
        assert_eq!((q, q_low, q_high), (158, 158, 158));

        // Next step hits worst_quality and still requests one final recode at worst_quality.
        assert!(core::recode_update_q_for_smooth_buf(
            160,
            &mut q,
            &mut q_low,
            &mut q_high
        ));
        assert_eq!((q, q_low, q_high), (160, 160, 160));

        // Once q == worst_quality (or above), must NOT request another recode and must not alter q.
        let mut q_low_at_cap = 100;
        let mut q_high_at_cap = 160;
        assert!(!core::recode_update_q_for_smooth_buf(
            160,
            &mut q,
            &mut q_low_at_cap,
            &mut q_high_at_cap
        ));
        assert_eq!((q, q_low_at_cap, q_high_at_cap), (160, 100, 160));

        let mut q_above = 170;
        assert!(!core::recode_update_q_for_smooth_buf(
            160,
            &mut q_above,
            &mut q_low_at_cap,
            &mut q_high_at_cap
        ));
        assert_eq!((q_above, q_low_at_cap, q_high_at_cap), (170, 100, 160));
    }

    #[test]
    fn test_enc_env_concurrent_fpmt_shared_ppi_miri() {
        fn boxed_zeroed<T>() -> Box<T> {
            let layout = ::core::alloc::Layout::new::<T>();
            // SAFETY: all-zero bit pattern is valid for the C struct fields inspected below.
            unsafe {
                let ptr = std::alloc::alloc_zeroed(layout).cast::<T>();
                assert!(!ptr.is_null());
                Box::from_raw(ptr)
            }
        }

        let mut ppi = boxed_zeroed::<AV1_PRIMARY>();
        ppi.seq_params.monochrome = 0;
        ppi.seq_params.enable_cdef = 1;
        ppi.seq_params.enable_restoration = 1;
        ppi.lap_enabled = 0;
        ppi.use_svc = 0;
        ppi.gf_group.frame_parallel_level[1] = 1;
        ppi.gf_group.frame_parallel_level[2] = 2;

        let mut cpi0 = boxed_zeroed::<AV1_COMP>();
        let mut cpi1 = boxed_zeroed::<AV1_COMP>();
        cpi0.ppi = &raw mut *ppi;
        cpi1.ppi = &raw mut *ppi;
        cpi0.gf_frame_index = 1;
        cpi1.gf_frame_index = 2;

        #[derive(Copy, Clone)]
        struct SendPtr<T>(*mut T);
        impl<T> SendPtr<T> {
            fn get(self) -> *mut T {
                self.0
            }
        }
        // SAFETY: test-only wrapper passing disjoint raw pointers into `std::thread::scope`.
        unsafe impl<T> Send for SendPtr<T> {}
        // SAFETY: test-only wrapper sharing disjoint raw pointers across `std::thread::scope`.
        unsafe impl<T> Sync for SendPtr<T> {}

        let cpi0_ptr = SendPtr(&raw mut *cpi0);
        let cpi1_ptr = SendPtr(&raw mut *cpi1);
        let barrier = std::sync::Barrier::new(2);

        std::thread::scope(|s| {
            let b_ref = &barrier;
            let worker = s.spawn(move || {
                b_ref.wait();
                for i in 0..8 {
                    // SAFETY: `cpi1_ptr` is exclusively owned by worker 1; `ppi` is shared
                    // read-only across concurrent FPMT workers via `with_cpi_ppi`.
                    let (fpl, np, cdef) = unsafe {
                        let mut env = EncEnv::new(cpi1_ptr.get());
                        env.with_cpi(|p| {
                            *p.speed = i;
                            *p.num_frame_recode = i;
                        });
                        env.with_cpi_ppi(|p| {
                            let q = p.ppi.as_ref().expect("ppi");
                            (
                                q.gf_group.frame_parallel_level[*p.gf_frame_index as usize],
                                core::num_planes_p(p),
                                core::is_cdef_used_p(p),
                            )
                        })
                    };
                    assert_eq!((fpl, np, cdef), (2, 3, true));
                }
            });

            barrier.wait();
            for i in 0..8 {
                // SAFETY: `cpi0_ptr` is exclusively owned by worker 0; `ppi` is shared
                // read-only across concurrent FPMT workers via `with_cpi_ppi`.
                let (fpl, np, lr) = unsafe {
                    let mut env = EncEnv::new(cpi0_ptr.0);
                    env.with_cpi(|p| {
                        *p.speed = i + 1;
                        p.features.disable_cdf_update = (i & 1) != 0;
                    });
                    env.with_cpi_ppi(|p| {
                        let q = p.ppi.as_ref().expect("ppi");
                        (
                            q.gf_group.frame_parallel_level[*p.gf_frame_index as usize],
                            core::num_planes_p(p),
                            core::is_restoration_used_p(p),
                        )
                    })
                };
                assert_eq!((fpl, np, lr), (1, 3, true));
            }
            worker.join().expect("worker panicked");
        });
    }

    #[cfg(all(feature = "encode", not(miri)))]
    #[test]
    fn test_recode_loop_smooth_buf_terminates_at_capped_max_q() {
        use crate::{
            EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame, Packet, PixelFormat,
            RateControlMode, Usage,
        };

        const WIDTH: u32 = 256;
        const HEIGHT: u32 = 160;
        const FRAMES: usize = 45;

        let mut cfg = EncodeConfig::default_for(Usage::GoodQuality).expect("default config");
        cfg.set_size(WIDTH, HEIGHT)
            .set_bit_depth(8)
            .set_threads(1)
            .set_end_usage(RateControlMode::Vbr)
            .set_target_bitrate(1400)
            .set_quantizer_range(0, 40)
            .set_lag_in_frames(35);

        let mut enc = Encoder::open(&cfg).expect("open encoder");
        enc.set_control(EncoderControl::CpuUsed(5))
            .expect("set cpu-used");
        enc.set_option("target-seq-level-idx", "0")
            .expect("set target-seq-level-idx=0");

        let y_len = (WIDTH * HEIGHT) as usize;
        let uv_len = ((WIDTH / 2) * (HEIGHT / 2)) as usize;
        let mut y = vec![0_u8; y_len];
        let mut u = vec![0_u8; uv_len];
        let mut v = vec![0_u8; uv_len];
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next_byte = || -> u8 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 56) as u8
        };

        let mut emitted_frames = 0_usize;
        for pts in 0..FRAMES {
            for b in &mut y {
                *b = next_byte();
            }
            for b in &mut u {
                *b = next_byte();
            }
            for b in &mut v {
                *b = next_byte();
            }
            let frame = Frame::from_u8(
                WIDTH,
                HEIGHT,
                PixelFormat::I420,
                [&y, &u, &v],
                [WIDTH as usize, (WIDTH / 2) as usize, (WIDTH / 2) as usize],
            )
            .expect("build frame");
            let mut packets = enc
                .encode(&frame, pts as i64, 1, EncodeFlags::NONE)
                .expect("encode frame");
            while let Some(pkt) = packets.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    assert!(!fp.data.is_empty());
                    emitted_frames += 1;
                }
            }
        }

        loop {
            let mut flushed = enc.flush(-1, 1, EncodeFlags::NONE).expect("flush encoder");
            let mut got_any = false;
            while let Some(pkt) = flushed.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    assert!(!fp.data.is_empty());
                    emitted_frames += 1;
                    got_any = true;
                }
            }
            if !got_any {
                break;
            }
        }
        assert_eq!(emitted_frames, FRAMES);
    }
}
