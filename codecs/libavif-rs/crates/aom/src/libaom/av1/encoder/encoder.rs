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
    get_ref_frame, get_ref_frame_buf, get_ref_scale_factors, get_ref_scale_factors_const,
    is_valid_seq_level_idx, set_mi_offsets,
};
use crate::av1::common::av1_loopfilter::av1_loop_filter_init;
use crate::av1::common::av1_rtcd::av1_rtcd;
use crate::av1::common::blockd::is_motion_variation_allowed_bsize;
use crate::av1::common::cdef::{av1_cdef_frame, av1_cdef_init_fb_row};
use crate::av1::common::cfl::cfl_init;
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high, mi_size_high_log2, mi_size_wide,
    mi_size_wide_log2,
};
use crate::av1::common::entropy::{av1_default_coef_probs, av1_reset_cdf_symbol_counters};
use crate::av1::common::entropymode::av1_setup_frame_contexts;
use crate::av1::common::mv::default_warp_params;
use crate::av1::common::reconinter::av1_init_wedge_masks;
use crate::av1::common::reconintra::av1_init_intra_predictors;
use crate::av1::common::resize::{av1_realloc_and_scale_if_required, superres_scaled};
use crate::av1::common::restoration::{
    av1_loop_restoration_filter_frame, av1_loop_restoration_precal,
    av1_loop_restoration_save_boundary_lines,
};
use crate::av1::common::thread_common::{
    av1_cdef_frame_mt, av1_cdef_init_fb_row_mt, av1_loop_filter_dealloc, av1_loop_filter_frame_mt,
    av1_loop_restoration_dealloc, av1_loop_restoration_filter_frame_mt,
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
use crate::av1::encoder::bitstream::av1_pack_bitstream;
use crate::av1::encoder::context_tree::{
    av1_alloc_pmc, av1_free_pc_tree_recursive, av1_free_pmc, av1_free_shared_coeff_buffer,
    av1_free_sms_tree, av1_setup_shared_coeff_buffer, av1_setup_sms_tree,
};
use crate::av1::encoder::dwt::av1_haar_ac_sad_mxn_uint8_input;
use crate::av1::encoder::encode_strategy::{
    av1_calc_refresh_idx_for_intnl_arf, av1_encode_strategy, av1_get_ref_frames,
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
    av1_finalize_encoded_frame, av1_get_enc_border_size, av1_is_integer_mv,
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
use crate::av1::encoder::segmentation::av1_reset_segment_features;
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

#[inline(always)]
fn shift_sad4(a: &mut [u32; 4], sh: u32) {
    for v in a {
        *v >>= sh;
    }
}

macro_rules! define_highbd_sad_wrappers {
    ($(($b10:ident, $b12:ident, $f:ident)),* $(,)?) => {
        $(
            // SAFETY: Caller supplies valid high-bitdepth source/reference plane pointers and
            // strides satisfying the block dimensions of `$f`.
            unsafe extern "C-unwind" fn $b10(s: *const u8, ss: i32, r: *const u8, rs: i32) -> u32 {
                $f(s, ss, r, rs) >> 2
            }

            // SAFETY: Caller supplies valid high-bitdepth source/reference plane pointers and
            // strides satisfying the block dimensions of `$f`.
            unsafe extern "C-unwind" fn $b12(s: *const u8, ss: i32, r: *const u8, rs: i32) -> u32 {
                $f(s, ss, r, rs) >> 4
            }
        )*
    };
}

macro_rules! define_highbd_sad_avg_wrappers {
    ($(($b10:ident, $b12:ident, $f:ident)),* $(,)?) => {
        $(
            // SAFETY: Caller supplies valid high-bitdepth source, reference, and second_pred
            // plane pointers and strides satisfying the block dimensions of `$f`.
            unsafe extern "C-unwind" fn $b10(s: *const u8, ss: i32, r: *const u8, rs: i32, p: *const u8) -> u32 {
                $f(s, ss, r, rs, p) >> 2
            }

            // SAFETY: Caller supplies valid high-bitdepth source, reference, and second_pred
            // plane pointers and strides satisfying the block dimensions of `$f`.
            unsafe extern "C-unwind" fn $b12(s: *const u8, ss: i32, r: *const u8, rs: i32, p: *const u8) -> u32 {
                $f(s, ss, r, rs, p) >> 4
            }
        )*
    };
}

macro_rules! define_highbd_sad_multi_d_wrappers {
    ($(($b10:ident, $b12:ident, $f:ident)),* $(,)?) => {
        $(
            // SAFETY: Caller supplies valid high-bitdepth source/ref pointer arrays and a
            // writable 4-element `a` initialized to valid `u32` values.
            unsafe extern "C-unwind" fn $b10(s: *const u8, ss: i32, r: *const *const u8, rs: i32, a: *mut u32) {
                $f(s, ss, r, rs, a);
                shift_sad4(&mut *a.cast(), 2);
            }

            // SAFETY: Caller supplies valid high-bitdepth source/ref pointer arrays and a
            // writable 4-element `a` initialized to valid `u32` values.
            unsafe extern "C-unwind" fn $b12(s: *const u8, ss: i32, r: *const *const u8, rs: i32, a: *mut u32) {
                $f(s, ss, r, rs, a);
                shift_sad4(&mut *a.cast(), 4);
            }
        )*
    };
}

macro_rules! define_highbd_masked_sad_wrappers {
    ($(($b10:ident, $b12:ident, $f:ident)),* $(,)?) => {
        $(
            // SAFETY: Caller supplies valid high-bitdepth source, reference, second_pred, and
            // mask buffers and strides satisfying the block dimensions of `$f`.
            unsafe extern "C-unwind" fn $b10(s: *const u8, ss: i32, r: *const u8, rs: i32, sp: *const u8, m: *const u8, ms: i32, iv: i32) -> u32 {
                $f(s, ss, r, rs, sp, m, ms, iv) >> 2
            }

            // SAFETY: Caller supplies valid high-bitdepth source, reference, second_pred, and
            // mask buffers and strides satisfying the block dimensions of `$f`.
            unsafe extern "C-unwind" fn $b12(s: *const u8, ss: i32, r: *const u8, rs: i32, sp: *const u8, m: *const u8, ms: i32, iv: i32) -> u32 {
                $f(s, ss, r, rs, sp, m, ms, iv) >> 4
            }
        )*
    };
}

macro_rules! define_highbd_obmc_sad_wrappers {
    ($(($b10:ident, $b12:ident, $f:ident)),* $(,)?) => {
        $(
            // SAFETY: Caller supplies valid high-bitdepth reference, weighted source, and mask
            // buffers satisfying the block dimensions of `$f`.
            unsafe extern "C-unwind" fn $b10(r: *const u8, rs: i32, w: *const i32, m: *const i32) -> u32 {
                $f(r, rs, w, m) >> 2
            }

            // SAFETY: Caller supplies valid high-bitdepth reference, weighted source, and mask
            // buffers satisfying the block dimensions of `$f`.
            unsafe extern "C-unwind" fn $b12(r: *const u8, rs: i32, w: *const i32, m: *const i32) -> u32 {
                $f(r, rs, w, m) >> 4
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
    ) -> [RefFrameMapPair; 8] {
        if is_kf_update {
            return [RefFrameMapPair {
                pyr_level: -1,
                disp_order: -1,
            }; 8];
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
        pairs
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
    ) -> Result<(), &'static ::core::ffi::CStr> {
        if profile as i32 == PROFILE_0 as i32
            && monochrome == 0
            && (subsampling_x != 1 || subsampling_y != 1)
        {
            return Err(c"Non-4:2:0 color format requires profile 1 or 2");
        }
        if profile as i32 == PROFILE_1 as i32 && !(subsampling_x == 0 && subsampling_y == 0) {
            return Err(c"Profile 1 requires 4:4:4 color format");
        }
        if profile as i32 == PROFILE_2 as i32
            && bit_depth as u32 <= AOM_BITS_10 as i32 as u32
            && !(subsampling_x == 1 && subsampling_y == 0)
        {
            return Err(c"Profile 2 bit-depth <= 10 requires 4:2:2 color format");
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
                c"AV1 does not support this combination of profile, level, and tier.",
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
        let need = env.with_cpi(|p| {
            let (mc, mr) = max_mi_dims(
                p.mi_params.mi_cols,
                p.mi_params.mi_rows,
                p.oxcf.frm_dim_cfg.forced_max_frame_width,
                p.oxcf.frm_dim_cfg.forced_max_frame_height,
            );
            let (nc, nr) = num_16x16_blocks(mc, mr);
            (nr * nc) as usize
        });
        env.call_cfg(super::CfgCall::GrowSsimFactors(need));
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
                c"av1_check_initial_width() failed",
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
        sd: &super::Live<&YV12_BUFFER_CONFIG>,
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
                c"av1_lookahead_push() failed",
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
        cpi_data: &mut super::Live<&mut AV1_COMP_DATA>,
    ) -> i32 {
        env.with_cpi(|p| {
            *p.is_dropped_frame = false;
            *p.showable_frame = 0;
            cpi_data.clear_frame_size();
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
                c"Failed to encode frame",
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
        first_cpi_data: &mut super::Live<&mut AV1_COMP_DATA>,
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
                c"first_cpi_data->cx_data buffer full",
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

impl AllocKind {
    fn bytes(self) -> usize {
        match self {
            AllocKind::Calloc(n, z) => n.checked_mul(z).expect("allocation size overflow"),
            AllocKind::Malloc(n) | AllocKind::Memalign(_, n) => n,
        }
    }
}

struct OomSpec {
    dbg: &'static ::core::ffi::CStr,
    rel: &'static ::core::ffi::CStr,
    file: &'static ::core::ffi::CStr,
    line: i32,
}

const F_ENC: &::core::ffi::CStr = c"upstream/aom/av1/encoder/encoder.c";
const F_ALLOC: &::core::ffi::CStr = c"upstream/aom/av1/encoder/encoder_alloc.h";
const ERR_SMS: &::core::ffi::CStr = c"Failed to allocate SMS tree";
const ERR_PMC: &::core::ffi::CStr = c"Failed to allocate PICK_MODE_CONTEXT";
const ERR_CTX: &::core::ffi::CStr = c"Failed to allocate context buffers";
const ERR_FB: &::core::ffi::CStr = c"Failed to allocate frame buffer";
const ERR_REF: &::core::ffi::CStr = c"Can't find at least one reference frame with valid size";
const ERR_TL0: &::core::ffi::CStr = c"Failed to allocate buffer for source_last_TL0";
const ERR_ORIG: &::core::ffi::CStr = c"Failed to allocate cpi->orig_source buffer";
const ERR_TPL_SRC: &::core::ffi::CStr = c"Failed to allocate tpl prev_gop_arf_src buf.";
const ERR_TPL_REC: &::core::ffi::CStr = c"Failed to allocate tpl prev_gop_arf_tpl_recon buf.";
const ERR_DNM: &::core::ffi::CStr = c"Error allocating denoise and model";
const ERR_FGT: &::core::ffi::CStr = c"Error allocating grain table";
const ERR_CUR_FB: &::core::ffi::CStr = c"Failed to allocate new cur_frame";
const ERR_DIMS: &::core::ffi::CStr = c"Incorrect buffer dimensions";

const OOM_SPECS: &[OomSpec] = &[
    OomSpec {
        dbg: c"Failed to allocate ppi->tpl_sb_rdmult_scaling_factors at %s:%d",
        rel: c"Failed to allocate ppi->tpl_sb_rdmult_scaling_factors",
        file: F_ENC,
        line: 1426,
    },
    OomSpec {
        dbg: c"Failed to allocate cpi->enc_seg.map at %s:%d",
        rel: c"Failed to allocate cpi->enc_seg.map",
        file: F_ALLOC,
        line: 121,
    },
    OomSpec {
        dbg: c"Failed to allocate cpi->cyclic_refresh at %s:%d",
        rel: c"Failed to allocate cpi->cyclic_refresh",
        file: F_ALLOC,
        line: 126,
    },
    OomSpec {
        dbg: c"Failed to allocate cpi->active_map.map at %s:%d",
        rel: c"Failed to allocate cpi->active_map.map",
        file: F_ALLOC,
        line: 131,
    },
    OomSpec {
        dbg: c"Failed to allocate level_params->level_info[i] at %s:%d",
        rel: c"Failed to allocate level_params->level_info[i]",
        file: F_ENC,
        line: 923,
    },
    OomSpec {
        dbg: c"Failed to allocate x->palette_buffer at %s:%d",
        rel: c"Failed to allocate x->palette_buffer",
        file: F_ENC,
        line: 958,
    },
    OomSpec {
        dbg: c"Failed to allocate x->tmp_conv_dst at %s:%d",
        rel: c"Failed to allocate x->tmp_conv_dst",
        file: F_ENC,
        line: 964,
    },
    OomSpec {
        dbg: c"Failed to allocate x->tmp_pred_bufs[i] at %s:%d",
        rel: c"Failed to allocate x->tmp_pred_bufs[i]",
        file: F_ENC,
        line: 979,
    },
    OomSpec {
        dbg: c"Failed to allocate x->upsample_pred at %s:%d",
        rel: c"Failed to allocate x->upsample_pred",
        file: F_ENC,
        line: 989,
    },
    OomSpec {
        dbg: c"Failed to allocate cpi->td.mv_costs_alloc at %s:%d",
        rel: c"Failed to allocate cpi->td.mv_costs_alloc",
        file: F_ALLOC,
        line: 75,
    },
    OomSpec {
        dbg: c"Failed to allocate cpi->cyclic_refresh->map at %s:%d",
        rel: c"Failed to allocate cpi->cyclic_refresh->map",
        file: F_ENC,
        line: 1068,
    },
    OomSpec {
        dbg: c"Failed to allocate lc->map at %s:%d",
        rel: c"Failed to allocate lc->map",
        file: F_ENC,
        line: 1080,
    },
    OomSpec {
        dbg: c"Failed to allocate cm->fc at %s:%d",
        rel: c"Failed to allocate cm->fc",
        file: F_ENC,
        line: 1528,
    },
    OomSpec {
        dbg: c"Failed to allocate cm->default_frame_context at %s:%d",
        rel: c"Failed to allocate cm->default_frame_context",
        file: F_ENC,
        line: 1531,
    },
    OomSpec {
        dbg: c"Failed to allocate cpi->td.mb.intrabc_hash_info.hash_value_buffer[x] at %s:%d",
        rel: c"Failed to allocate cpi->td.mb.intrabc_hash_info.hash_value_buffer[x]",
        file: F_ENC,
        line: 1609,
    },
    OomSpec {
        dbg: c"Failed to allocate cpi->consec_zero_mv at %s:%d",
        rel: c"Failed to allocate cpi->consec_zero_mv",
        file: F_ENC,
        line: 1629,
    },
    OomSpec {
        dbg: c"Failed to allocate cpi->ssim_rdmult_scaling_factors at %s:%d",
        rel: c"Failed to allocate cpi->ssim_rdmult_scaling_factors",
        file: F_ENC,
        line: 1645,
    },
    OomSpec {
        dbg: c"Failed to allocate cpi->tpl_rdmult_scaling_factors at %s:%d",
        rel: c"Failed to allocate cpi->tpl_rdmult_scaling_factors",
        file: F_ENC,
        line: 1648,
    },
    OomSpec {
        dbg: c"Failed to allocate pixel_gradient_info at %s:%d",
        rel: c"Failed to allocate pixel_gradient_info",
        file: F_ALLOC,
        line: 402,
    },
    OomSpec {
        dbg: c"Failed to allocate source_variance_info at %s:%d",
        rel: c"Failed to allocate source_variance_info",
        file: F_ALLOC,
        line: 419,
    },
    OomSpec {
        dbg: c"Failed to allocate cpi->td.vt64x64 at %s:%d",
        rel: c"Failed to allocate cpi->td.vt64x64",
        file: F_ALLOC,
        line: 437,
    },
    OomSpec {
        dbg: c"Failed to allocate cpi->consec_zero_mv at %s:%d",
        rel: c"Failed to allocate cpi->consec_zero_mv",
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
fn yv12_info(b: &YV12_BUFFER_CONFIG) -> (i32, i32, i32, i32, i32, *mut u8, [i32; 2]) {
    let (u0, u1, u2, u3, u4, u5) = (
        &b.c2rust_unnamed_1,
        &b.c2rust_unnamed_2,
        &b.c2rust_unnamed,
        &b.c2rust_unnamed_0,
        &b.c2rust_unnamed_3,
        &b.c2rust_unnamed_4,
    );
    // SAFETY: `YV12_BUFFER_CONFIG` C2Rust union fields are plain scalar/pointer layouts initialized by libaom.
    let (a, b, c, d, e, f, ch) = unsafe {
        let (a, b) = (u0.c2rust_unnamed, u1.c2rust_unnamed);
        let (c, d) = (u2.c2rust_unnamed, u3.c2rust_unnamed);
        (
            a,
            b,
            c,
            d,
            u4.c2rust_unnamed,
            u5.c2rust_unnamed,
            u1.crop_heights,
        )
    };
    (
        a.y_crop_width,
        b.y_crop_height,
        c.y_width,
        d.y_height,
        e.y_stride,
        f.y_buffer,
        ch,
    )
}

#[inline(always)]
pub(crate) fn yv12_crop_wh(b: &YV12_BUFFER_CONFIG) -> (i32, i32) {
    let (cw, ch, ..) = yv12_info(b);
    (cw, ch)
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

#[inline]
fn oom_spec_ptrs(
    id: usize,
) -> (
    *const ::core::ffi::c_char,
    *const ::core::ffi::c_char,
    *const ::core::ffi::c_char,
    i32,
) {
    let s = &OOM_SPECS[id];
    (
        s.dbg.as_ptr().cast(),
        s.file.as_ptr().cast(),
        s.rel.as_ptr().cast(),
        s.line,
    )
}

#[inline]
fn alloc_kind_raw<T>(kind: AllocKind) -> *mut T {
    match kind {
        AllocKind::Calloc(n, z) => aom_calloc(n, z),
        AllocKind::Malloc(b) => aom_malloc(b),
        AllocKind::Memalign(a, b) => aom_memalign(a, b),
    }
    .cast()
}

#[inline]
#[allow(clippy::type_complexity)]
fn checked_alloc_prep<T>(
    setjmp: i32,
    kind: AllocKind,
    id: usize,
) -> (
    *mut T,
    *const ::core::ffi::c_char,
    *const ::core::ffi::c_char,
    *const ::core::ffi::c_char,
    i32,
) {
    let (dg, fl, rl, ln) = oom_spec_ptrs(id);
    assert_setjmp_kind(setjmp, kind, ln);
    (alloc_kind_raw::<T>(kind), dg, fl, rl, ln)
}

// SAFETY: `err` must point to a valid `aom_internal_error_info` with `setjmp != 0`.
#[inline]
unsafe fn checked_alloc<T>(
    err: *mut aom_internal_error_info,
    kind: AllocKind,
    id: usize,
) -> *mut T {
    let (p, dg, fl, rl, ln) = checked_alloc_prep::<T>((*err).setjmp, kind, id);
    if p.is_null() {
        #[cfg(debug_assertions)]
        aom_internal_error(err, AOM_CODEC_MEM_ERROR, dg, fl, ln);
        #[cfg(not(debug_assertions))]
        aom_internal_error(err, AOM_CODEC_MEM_ERROR, rl);
    }
    p
}

#[inline]
fn copy_seg_safe(d: &mut segmentation, s: &segmentation) {
    crate::av1::common::seg_common::copy_segfeatures(d, s);
    d.enabled = s.enabled;
}

#[inline]
fn pack_u8_pair(b0: u8, b1: u8) -> i64 {
    i64::from(b0) | (i64::from(b1) << 8)
}

#[inline]
fn copy_plane_quant_safe(pl: &mut macroblockd_plane, idx: usize, qp: &CommonQuantParams) {
    core::copy_macroblockd_plane_quant(
        pl.plane_type,
        idx,
        &mut pl.seg_dequant_QTX,
        &mut pl.seg_iqmatrix,
        qp,
    );
}

#[inline]
fn reset_layer_ctx_safe(lc: &mut LAYER_CONTEXT) {
    (
        lc.sb_index,
        lc.actual_num_seg1_blocks,
        lc.actual_num_seg2_blocks,
        lc.counter_encode_maxq_scene_change,
    ) = (0, 0, 0, 0);
}

#[inline]
fn setup_ref_scale_safe(sf: &mut scale_factors, b: i64, w: i32, h: i32) -> (bool, bool) {
    crate::av1::common::scale::setup_scale_factors_for_frame(sf, (b >> 32) as i32, b as i32, w, h);
    (
        crate::av1::common::scale::is_scaled(sf),
        crate::av1::common::scale::is_valid_scale(sf),
    )
}

#[inline]
fn check_pool_zero_safe(bufs: &[RefCntBuffer]) {
    #[cfg(debug_assertions)]
    for b in bufs {
        assert_enc_cond(
            b.ref_count == 0,
            c"pool->frame_bufs[i].ref_count == 0",
            c"upstream/aom/av1/encoder/encoder.c",
            2570,
            c"init_ref_frame_bufs",
        );
    }
    let _ = bufs;
}

/// Typed raw-pointer projections shared by the boundary adapters of the encoder modules.
///
/// A hand-written `offset_of!` plus `cast::<T>()` compiles for any `T`; these helpers take the
/// type from the field, so the compiler rejects a wrong one.
pub(crate) mod field {
    /// The byte offset of a field of type `T` inside `S`.
    pub(crate) struct Field<S, T>(usize, ::core::marker::PhantomData<fn(&S) -> &T>);

    impl<S, T> Copy for Field<S, T> {}
    impl<S, T> Clone for Field<S, T> {
        #[inline(always)]
        fn clone(&self) -> Self {
            *self
        }
    }

    impl<S, T> Field<S, T> {
        // SAFETY: caller guarantees that every `S` has a field of type `T` at byte `off`.
        // `fld!` is the only intended caller.
        pub(crate) const unsafe fn new(off: usize, _: fn(&S) -> &T) -> Self {
            Self(off, ::core::marker::PhantomData)
        }

        /// The field `f` of this field.
        #[inline(always)]
        pub(crate) fn dot<U>(self, f: Field<T, U>) -> Field<S, U> {
            Field(self.0 + f.0, ::core::marker::PhantomData)
        }
    }

    impl<S, T, const N: usize> Field<S, [T; N]> {
        /// Element `i` of this array field, bounds-checked. Reading it leaves the rest alone, while
        /// reading the array and then indexing it copies every element.
        #[inline(always)]
        pub(crate) fn nth(self, i: usize) -> Field<S, T> {
            assert!(i < N, "array projection out of bounds");
            Field(
                self.0 + i * ::core::mem::size_of::<T>(),
                ::core::marker::PhantomData,
            )
        }
    }

    macro_rules! fld {
        ($S:ty, $($p:tt)+) => {{
            // The caller may already be inside an unsafe block.
            #[allow(unused_unsafe)]
            // SAFETY: the offset and the closure name the same field path of `$S`, so the
            // closure's return type is the type of the field at that offset.
            let field = unsafe {
                $crate::av1::encoder::encoder::field::Field::new(
                    ::core::mem::offset_of!($S, $($p)+),
                    |s: &$S| &s.$($p)+,
                )
            };
            field
        }};
    }
    pub(crate) use fld;

    /// Projects a raw pointer to a struct onto one of its fields without creating a reference.
    pub(crate) trait Project<S> {
        type Ptr<T>;
        fn at<T>(self, f: Field<S, T>) -> Self::Ptr<T>;
    }

    impl<S> Project<S> for *const S {
        type Ptr<T> = *const T;
        #[inline(always)]
        fn at<T>(self, f: Field<S, T>) -> *const T {
            self.wrapping_byte_add(f.0).cast()
        }
    }

    impl<S> Project<S> for *mut S {
        type Ptr<T> = *mut T;
        #[inline(always)]
        fn at<T>(self, f: Field<S, T>) -> *mut T {
            self.wrapping_byte_add(f.0).cast()
        }
    }

    /// Projects a raw pointer to an array onto one of its elements, bounds-checked.
    pub(crate) trait Element {
        type Ptr;
        fn elem(self, i: usize) -> Self::Ptr;
    }

    impl<T, const N: usize> Element for *const [T; N] {
        type Ptr = *const T;
        #[inline(always)]
        fn elem(self, i: usize) -> *const T {
            assert!(i < N, "array projection out of bounds");
            self.cast::<T>().wrapping_add(i)
        }
    }

    impl<T, const N: usize> Element for *mut [T; N] {
        type Ptr = *mut T;
        #[inline(always)]
        fn elem(self, i: usize) -> *mut T {
            assert!(i < N, "array projection out of bounds");
            self.cast::<T>().wrapping_add(i)
        }
    }
}

mod env_boundary {
    use super::*;
    use crate::platform::{sync_op, SyncOp};

    use crate::av1::encoder::encoder::field::{fld, Element as _, Field, Project as _};

    trait CmRdRoot: Sized {
        fn cm_rd_ptr(c: &CmRef<'_>) -> *const Self;
    }

    pub(super) struct CmRef<'a>(
        *const AV1_COMMON,
        ::core::marker::PhantomData<&'a AV1_COMMON>,
    );

    impl CmRdRoot for AV1_COMMON {
        #[inline(always)]
        fn cm_rd_ptr(c: &CmRef<'_>) -> *const Self {
            c.0
        }
    }

    impl CmRdRoot for SequenceHeader {
        #[inline(always)]
        fn cm_rd_ptr(c: &CmRef<'_>) -> *const Self {
            c.rd(fld!(AV1_COMMON, seq_params)).cast_const()
        }
    }

    impl CmRef<'_> {
        // SAFETY: `cm` must be a valid, non-null `AV1_COMMON` whose queried scalar fields are readable.
        #[inline(always)]
        pub(super) unsafe fn new(cm: *const AV1_COMMON) -> Self {
            assert!(!cm.is_null(), "CmRef::new null cm");
            Self(cm, ::core::marker::PhantomData)
        }

        #[inline(always)]
        fn rd<S: CmRdRoot, T: Copy>(&self, f: Field<S, T>) -> T {
            let p = S::cm_rd_ptr(self);
            assert!(!p.is_null(), "CmRef::rd null root");
            // SAFETY: `p` is a valid root per `CmRef::new` and `f` names a field of `S`.
            unsafe { p.at(f).read() }
        }

        #[inline]
        pub(super) fn encode_show_existing(&self) -> i32 {
            i32::from(core::encode_show_existing_frame(
                self.rd(fld!(AV1_COMMON, show_existing_frame)),
                self.rd(fld!(AV1_COMMON, features.error_resilient_mode)),
                self.rd(fld!(AV1_COMMON, current_frame.frame_type)),
            ))
        }

        #[inline]
        pub(super) fn resize_scaled(&self) -> i32 {
            i32::from(core::resize_scaled(
                self.rd(fld!(AV1_COMMON, superres_upscaled_width)),
                self.rd(fld!(AV1_COMMON, superres_upscaled_height)),
                self.rd(fld!(AV1_COMMON, render_width)),
                self.rd(fld!(AV1_COMMON, render_height)),
            ))
        }

        #[inline]
        pub(super) fn is_loopfilter_used(&self) -> i32 {
            i32::from(core::is_loopfilter_used(
                self.rd(fld!(AV1_COMMON, features.coded_lossless)),
                self.rd(fld!(AV1_COMMON, tiles.large_scale)),
            ))
        }

        #[inline]
        pub(super) fn is_cdef_used(&self) -> i32 {
            i32::from(core::is_cdef_used(
                self.rd(fld!(SequenceHeader, enable_cdef)),
                self.rd(fld!(AV1_COMMON, features.coded_lossless)),
                self.rd(fld!(AV1_COMMON, tiles.large_scale)),
            ))
        }

        #[inline]
        pub(super) fn is_restoration_used(&self) -> i32 {
            i32::from(core::is_restoration_used(
                self.rd(fld!(SequenceHeader, enable_restoration)),
                self.rd(fld!(AV1_COMMON, features.all_lossless)),
                self.rd(fld!(AV1_COMMON, tiles.large_scale)),
            ))
        }

        #[inline]
        pub(super) fn compression_ratio(&self, sz: usize) -> f64 {
            core::get_compression_ratio(
                self.rd(fld!(AV1_COMMON, superres_upscaled_width)),
                self.rd(fld!(AV1_COMMON, height)),
                self.rd(fld!(SequenceHeader, profile)),
                sz,
            )
        }
    }

    trait EncRdRoot: Sized {
        fn rd_ptr(e: &EncEnv<'_>) -> *const Self;
    }

    trait EncWrRoot: Sized {
        fn wr_ptr(e: &mut EncEnv<'_>) -> *mut Self;
    }

    impl EncRdRoot for AV1_COMP {
        #[inline(always)]
        fn rd_ptr(e: &EncEnv<'_>) -> *const Self {
            e.cpi
        }
    }

    impl EncRdRoot for AV1_PRIMARY {
        #[inline(always)]
        fn rd_ptr(e: &EncEnv<'_>) -> *const Self {
            e.rd(fld!(AV1_COMP, ppi)).cast_const()
        }
    }

    impl EncRdRoot for SequenceHeader {
        #[inline(always)]
        fn rd_ptr(e: &EncEnv<'_>) -> *const Self {
            e.rd(fld!(AV1_COMP, common.seq_params)).cast_const()
        }
    }

    impl EncRdRoot for RefCntBuffer {
        #[inline(always)]
        fn rd_ptr(e: &EncEnv<'_>) -> *const Self {
            e.rd(fld!(AV1_COMP, common.cur_frame)).cast_const()
        }
    }

    impl EncRdRoot for CYCLIC_REFRESH {
        #[inline(always)]
        fn rd_ptr(e: &EncEnv<'_>) -> *const Self {
            e.rd(fld!(AV1_COMP, cyclic_refresh)).cast_const()
        }
    }

    impl EncRdRoot for aom_internal_error_info {
        #[inline(always)]
        fn rd_ptr(e: &EncEnv<'_>) -> *const Self {
            e.rd(fld!(AV1_COMP, common.error)).cast_const()
        }
    }

    impl EncWrRoot for AV1_COMP {
        #[inline(always)]
        fn wr_ptr(e: &mut EncEnv<'_>) -> *mut Self {
            e.cpi
        }
    }

    impl EncWrRoot for RefCntBuffer {
        #[inline(always)]
        fn wr_ptr(e: &mut EncEnv<'_>) -> *mut Self {
            e.rd(fld!(AV1_COMP, common.cur_frame))
        }
    }

    impl EncWrRoot for AV1_PRIMARY {
        #[inline(always)]
        fn wr_ptr(e: &mut EncEnv<'_>) -> *mut Self {
            e.rd(fld!(AV1_COMP, ppi))
        }
    }

    #[derive(Copy, Clone)]
    enum YvSlot {
        Source,
        UnscaledSource,
        UnfilteredSource,
        UnscaledLastSource,
        OrigSource,
        ScaledSource,
        ScaledLastSource,
        SourceLastTl0,
        CurFrameBuf,
        LookaheadBuf,
        PrevGopArfSrc,
        PrevGopArfRecon,
        TplRecPic(usize),
        RefFrame(MV_REFERENCE_FRAME),
    }

    /// What [`EncEnv::yv_pair`] does with two frame buffers.
    enum YvPair<'a> {
        /// Copies the first planes at their aligned size, with border extension.
        Copy(i32),
        /// Copies all three planes at their cropped size, without borders.
        CopyCropped,
        /// Compares the cropped planes, with the two bit depths for high bit depth.
        Psnr(Option<(u32, u32)>, &'a mut PSNR_STATS),
    }

    /// A libaom function that [`EncEnv::cpi_call`] runs on the encoder, with its arguments.
    enum CpiCall<'a> {
        /// Entry of the table of functions that take the encoder only.
        Void(usize),
        /// Entry of the table of functions that also take a speed or quantizer index.
        Arg(usize, i32),
        DropFrame,
        /// Entry of the table of queries.
        Query(usize),
        /// Entry of the table of functions that take the common part of the encoder.
        Common(usize),
        FrameSizeBounds,
        SizeDependentVars,
        Overshoot(i32),
        DropCbr(&'a mut usize),
        SuperresRdmult,
        Pack(&'a mut [MaybeUninit<u8>], &'a mut usize, &'a mut i32),
        AddPacket(&'a aom_codec_cx_pkt),
        NoiseLevel(&'a YV12_BUFFER_CONFIG, i32, &'a mut f64),
        Encode(&'a mut AV1_COMP_DATA),
    }

    /// A reference buffer that the encoder points to.
    #[derive(Clone, Copy)]
    enum RefSlot {
        Current,
        Previous,
        LastShown,
        Map(usize),
    }

    /// What the encoder adapter reads from a reference buffer.
    struct RefInfo {
        addr: usize,
        /// Number of segmentation map entries (0 without a map).
        seg_map_len: i64,
        seg_map: *const u8,
        /// Reference count, display order hint and pyramid level.
        meta: (i32, u32, u32),
        buf: YV12_BUFFER_CONFIG,
    }

    /// Heap buffers of `AV1_COMP` that `EncEnv::free_buf` can release.
    #[derive(Copy, Clone)]
    enum OwnedBuf {
        Vt64x64,
        MvCosts,
        RoiMap,
    }

    #[inline(always)]
    fn void_slot<T>(c: *mut AV1_COMP, f: Field<AV1_COMP, *mut T>) -> *mut *mut ::core::ffi::c_void {
        c.at(f).cast()
    }

    /// The plain `aom_malloc` buffers that `AV1_COMP` still owns at teardown.
    fn owned_heap_slots(c: *mut AV1_COMP) -> [*mut *mut ::core::ffi::c_void; 29] {
        [
            void_slot(c, fld!(AV1_COMP, td.tctx)),
            void_slot(c, fld!(AV1_COMP, tile_data)),
            void_slot(c, fld!(AV1_COMP, enc_seg.map)),
            void_slot(c, fld!(AV1_COMP, active_map.map)),
            void_slot(c, fld!(AV1_COMP, roi.roi_map)),
            void_slot(c, fld!(AV1_COMP, ssim_rdmult_scaling_factors)),
            void_slot(c, fld!(AV1_COMP, tpl_rdmult_scaling_factors)),
            void_slot(c, fld!(AV1_COMP, td.mv_costs_alloc)),
            void_slot(c, fld!(AV1_COMP, td.dv_costs_alloc)),
            void_slot(c, fld!(AV1_COMP, td.mb.sb_stats_cache)),
            void_slot(c, fld!(AV1_COMP, td.mb.sb_fp_stats)),
            c.at(fld!(AV1_COMP, td.mb.intrabc_hash_info.hash_value_buffer))
                .elem(0)
                .cast(),
            c.at(fld!(AV1_COMP, td.mb.intrabc_hash_info.hash_value_buffer))
                .elem(1)
                .cast(),
            void_slot(c, fld!(AV1_COMP, common.tpl_mvs)),
            void_slot(c, fld!(AV1_COMP, td.pixel_gradient_info)),
            void_slot(c, fld!(AV1_COMP, td.src_var_info_of_4x4_sub_blocks)),
            void_slot(c, fld!(AV1_COMP, td.vt64x64)),
            void_slot(c, fld!(AV1_COMP, cdef_search_ctx)),
            void_slot(c, fld!(AV1_COMP, pick_lr_ctxt.dgd_avg)),
            void_slot(c, fld!(AV1_COMP, td.mb.palette_buffer)),
            void_slot(c, fld!(AV1_COMP, td.mb.tmp_conv_dst)),
            void_slot(c, fld!(AV1_COMP, td.mb.upsample_pred)),
            c.at(fld!(AV1_COMP, td.mb.tmp_pred_bufs)).elem(0).cast(),
            c.at(fld!(AV1_COMP, td.mb.tmp_pred_bufs)).elem(1).cast(),
            void_slot(c, fld!(AV1_COMP, svc.layer_context)),
            void_slot(c, fld!(AV1_COMP, consec_zero_mv)),
            void_slot(c, fld!(AV1_COMP, src_sad_blk_64x64)),
            void_slot(c, fld!(AV1_COMP, mb_weber_stats)),
            void_slot(c, fld!(AV1_COMP, mb_delta_q)),
        ]
    }

    /// The frame buffers embedded in `AV1_COMP`.
    fn owned_frame_buffers(c: *mut AV1_COMP) -> [*mut YV12_BUFFER_CONFIG; 6] {
        [
            c.at(fld!(AV1_COMP, last_frame_uf)),
            c.at(fld!(AV1_COMP, trial_frame_rst)),
            c.at(fld!(AV1_COMP, scaled_source)),
            c.at(fld!(AV1_COMP, scaled_last_source)),
            c.at(fld!(AV1_COMP, orig_source)),
            c.at(fld!(AV1_COMP, svc.source_last_TL0)),
        ]
    }

    /// The text of a `printf`-style error that takes no arguments.
    #[inline]
    fn plain_msg(m: &'static ::core::ffi::CStr) -> *const ::core::ffi::c_char {
        assert!(!m.to_bytes().contains(&b'%'), "error text takes arguments");
        m.as_ptr()
    }

    #[derive(Copy, Clone)]
    struct YvMeta {
        cfg: *const YV12_BUFFER_CONFIG,
        cw: i32,
        ch: i32,
        w: i32,
        h: i32,
        stride: i32,
        border: i32,
        y_non_null: bool,
        y_ptr: *mut u8,
        crop_h: [i32; 2],
        alloc_sz: usize,
        /// Number of samples from the first luma sample to the end of the allocation.
        y_room: usize,
        sx: i32,
        sy: i32,
        flags: i32,
    }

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
        pub(super) number_spatial_layers: &'a u32,
        pub(super) number_temporal_layers: &'a u32,
        pub(super) ref_frame_map_copy: &'a [*mut RefCntBuffer; 8],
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
        pub(super) twopass_frame: &'a mut TWO_PASS_FRAME,
        pub(super) consec_zero_mv_alloc_size: &'a mut i32,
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
        InternalError(aom_codec_err_t, &'static ::core::ffi::CStr),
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
        fn ppi_rd<T: Copy>(&self, f: Field<AV1_PRIMARY, T>) -> T {
            // SAFETY: `self.ppi` is valid per `PpiEnv::new` and `f` names a field of `AV1_PRIMARY`.
            unsafe { self.ppi.at(f).read() }
        }

        #[inline]
        fn ppi_wr<T>(&mut self, f: Field<AV1_PRIMARY, T>, v: T) {
            // SAFETY: `self.ppi` is exclusively accessible per `PpiEnv::new` and `f` names one of its fields.
            unsafe { self.ppi.at(f).write(v) }
        }

        #[inline]
        pub(super) fn call(&mut self, op: PpiCall<'_>) {
            let p = self.ppi;
            let err = p.at(fld!(AV1_PRIMARY, error));
            let prc = p.at(fld!(AV1_PRIMARY, p_rc));
            let (f_ie, f_fg, f_sb, f_rcb, f_rci) = (
                aom_internal_error,
                av1_update_film_grain_parameters_seq,
                av1_select_sb_size,
                set_primary_rc_buffer_sizes,
                av1_primary_rc_init,
            );
            match op {
                PpiCall::InitDecModelTiming => self.with_ppi(|p| {
                    av1_set_aom_dec_model_info(&mut p.seq_params.decoder_model_info);
                    av1_set_dec_model_op_parameters(&mut p.seq_params.op_params[0]);
                }),
                PpiCall::InitResourceAvailTiming => self.with_ppi(|p| {
                    av1_set_resource_availability_parameters(&mut p.seq_params.op_params[0])
                }),
                _ => {
                    let bp = if matches!(op, PpiCall::FpmtIncRefCounts(_)) {
                        self.with_fpmt_cpi(None, |e| e.rd(fld!(AV1_COMP, common.buffer_pool)))
                    } else {
                        ::core::ptr::null_mut()
                    };
                    let nsl = self.ppi_rd(fld!(AV1_PRIMARY, number_spatial_layers)) as i32;
                    let (mut tpl_p, mut sb_o) = (::core::ptr::null_mut::<f64>(), 0 as BLOCK_SIZE);
                    let (f_af, ca) = (av1_adjust_ref_counts_fpmt_raw, checked_alloc::<f64>);
                    let (sw, sh) = match op {
                        PpiCall::SelectAndSetSbSize(o) => {
                            (o.frm_dim_cfg.width, o.frm_dim_cfg.height)
                        }
                        _ => (0, 0),
                    };
                    let ak_tpl = AllocKind::Calloc(
                        match op {
                            PpiCall::AllocTplSbRdmult(n) => n,
                            _ => 0,
                        },
                        8,
                    );
                    // SAFETY: `p`, `err`, `prc`, and `bp` (when used) are valid per `PpiEnv::new`.
                    unsafe {
                        match op {
                            PpiCall::FpmtIncRefCounts(m) => f_af(bp, m, 1),
                            PpiCall::SelectAndSetSbSize(o) => sb_o = f_sb(o, sw, sh, nsl),
                            PpiCall::InternalError(c, m) => f_ie(err, c, plain_msg(m)),
                            PpiCall::UpdateFgSeq(o) => f_fg(p, o),
                            PpiCall::SetPrimaryRcBufSizes(o) => f_rcb(o, p),
                            PpiCall::PrimaryRcInit(o) => f_rci(o, prc),
                            PpiCall::AllocTplSbRdmult(_) => tpl_p = ca(err, ak_tpl, 0),
                            _ => unreachable!(),
                        }
                    }
                    if matches!(op, PpiCall::SelectAndSetSbSize(_)) {
                        self.with_ppi(|pp| {
                            crate::av1::common::av1_common_int::set_sb_size_ref(pp.seq_params, sb_o)
                        });
                    }
                    if matches!(op, PpiCall::AllocTplSbRdmult(_)) {
                        self.ppi_wr(fld!(AV1_PRIMARY, tpl_sb_rdmult_scaling_factors), tpl_p);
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
            let cpi = match idx {
                None => self.ppi_rd(fld!(AV1_PRIMARY, cpi)),
                Some(i) => self.ppi_rd(fld!(AV1_PRIMARY, parallel_cpi).nth(i)),
            };
            assert!(
                !cpi.is_null(),
                "with_fpmt_cpi: no encoder for this frame context"
            );
            // SAFETY: `self.ppi` is exclusively owned per `PpiEnv::new`; its non-null `cpi` and
            // `parallel_cpi` entries are initialized encoders.
            let mut env = unsafe { EncEnv::new(cpi) };
            f(&mut env)
        }

        #[inline]
        pub(super) fn find_parallel_cpi(&mut self) -> (usize, i32, usize) {
            let target = self.with_fpmt_cpi(None, |e| e.rd(fld!(AV1_COMP, gf_frame_index)));
            let pfd = self.ppi_rd(fld!(AV1_PRIMARY, parallel_frames_data));
            let n = usize::try_from(self.ppi_rd(fld!(AV1_PRIMARY, num_fp_contexts)))
                .unwrap_or(0)
                .min(pfd.len() + 1);
            for i in 1..n {
                let (gi, sef) = self.with_fpmt_cpi(Some(i), |e| {
                    (
                        e.rd(fld!(AV1_COMP, gf_frame_index)),
                        e.rd(fld!(AV1_COMP, common.show_existing_frame)),
                    )
                });
                if target == gi {
                    return (i, sef, pfd[i - 1].frame_size);
                }
            }
            (0, 0, 0)
        }

        #[inline]
        pub(super) fn copy_parallel_frame(
            &mut self,
            idx: usize,
            Live(first_data): &mut Live<&mut AV1_COMP_DATA>,
        ) {
            let mut pcpi = self.ppi_rd(fld!(AV1_PRIMARY, parallel_cpi));
            let pfd = self.ppi_rd(fld!(AV1_PRIMARY, parallel_frames_data));
            assert!(idx >= 1 && idx <= pfd.len() && idx < pcpi.len());
            self.with_fpmt_cpi(None, |e| e.dec_and_clear_cur_frame());
            let c = pcpi[idx];
            pcpi[idx] = pcpi[0];
            pcpi[0] = c;
            self.ppi_wr(fld!(AV1_PRIMARY, cpi), c);
            self.ppi_wr(fld!(AV1_PRIMARY, parallel_cpi), pcpi);
            let d = pfd[idx - 1];
            let (src, dst, sz) = (
                d.cx_data as *const u8,
                first_data.cx_data as *mut u8,
                d.frame_size,
            );
            if sz > 0 {
                assert!(
                    !src.is_null() && !dst.is_null() && sz <= first_data.cx_data_sz,
                    "copy_parallel_frame buffer bounds"
                );
                // SAFETY: `src` and `dst` are checked non-null, non-overlapping, and cover `sz` bytes.
                unsafe { ::core::ptr::copy_nonoverlapping(src, dst, sz) };
            }
            (
                first_data.lib_flags,
                first_data.ts_frame_start,
                first_data.ts_frame_end,
                first_data.frame_size,
            ) = (d.lib_flags, d.ts_frame_start, d.ts_frame_end, d.frame_size);
            if self.with_fpmt_cpi(None, |e| e.rd(fld!(AV1_COMP, common.show_frame)) != 0) {
                first_data.pop_lookahead = 1;
            }
        }

        #[inline]
        pub(super) fn fpmt_start_info(&mut self) -> (i32, usize, i32) {
            let gi = self.with_fpmt_cpi(None, |e| e.rd(fld!(AV1_COMP, gf_frame_index)) as usize);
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
            assert!(gi < MAX_STATIC_GF_GROUP_LENGTH as usize);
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
            let (mut fp, (cfn, sfc, fsk, ftk, ftf, si)) = self.with_fpmt_cpi(None, |fc_env| {
                fc_env.dec_and_clear_cur_frame();
                let fp = fc_env.init_ref_map_pair_safe();
                let info = fc_env.with_cpi(|p| {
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
                });
                (fp, info)
            });
            let rri = self.with_fpmt_cpi(None, |e| {
                e.fpmt_setup_refs(
                    &mut fp,
                    None,
                    cfn + arf_off,
                    gi as i32,
                    is_intnl,
                    true,
                    used_map,
                )
            });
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
                st.stats_in = st.stats_in.wrapping_add(1);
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
                let ci = (*count - 1) as usize;
                let mut pfd = self.ppi_rd(fld!(AV1_PRIMARY, parallel_frames_data));
                (
                    pfd[ci].lib_flags,
                    pfd[ci].timestamp_ratio,
                    pfd[ci].flush,
                    pfd[ci].frame_size,
                ) = (
                    if is_ia { first_data.lib_flags } else { 0 },
                    first_data.timestamp_ratio,
                    first_data.flush,
                    0,
                );
                self.ppi_wr(fld!(AV1_PRIMARY, parallel_frames_data), pfd);
                let prev_ts = (arf_i == 0).then(|| {
                    let la = self.ppi_rd(fld!(AV1_PRIMARY, lookahead));
                    // SAFETY: `la` is the lookahead of `self.ppi`; the returned entry is null or valid.
                    let pv = *unsafe { av1_lookahead_peek(la, src_i - 1, stage).as_ref() }
                        .expect("no lookahead entry for the previous frame");
                    (pv.ts_start, pv.ts_end)
                });
                let ofn = st.cur_frame_num + arf_i;
                self.with_fpmt_cpi(Some(cur_idx), |e| {
                    if let Some((ts_s, ts_e)) = prev_ts {
                        e.wr(fld!(AV1_COMP, time_stamps.prev_ts_start), ts_s);
                        e.wr(fld!(AV1_COMP, time_stamps.prev_ts_end), ts_e);
                    }
                    e.fpmt_setup_refs(
                        &mut st.first_pairs,
                        Some(&mut st.pairs),
                        ofn,
                        i as i32,
                        is_ia,
                        false,
                        used_map,
                    );
                });
                *count += 1;
            }
            if stop {
                let last_idx = (*count - 1) as usize;
                self.with_fpmt_cpi(Some(last_idx), |e| {
                    e.wr(fld!(AV1_COMP, do_frame_data_update), true)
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
            let n = self.ppi_rd(fld!(AV1_PRIMARY, num_fp_contexts)) as usize;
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
            let seq = self.ppi_rd(fld!(AV1_PRIMARY, seq_params));
            let keep = self.ppi_rd(fld!(AV1_PRIMARY, level_params.keep_level_stats));
            let idc = seq.has_nonzero_operating_point_idc;
            let mut fhc = self.with_fpmt_cpi(None, |e| e.rd(fld!(AV1_COMP, frame_header_count)));
            let ssz = crate::av1::encoder::bitstream::write_seq_hdr_slice(&seq, &mut hb);
            let Some(sz) = core::pack_global_header_obu(&mut hb, ssz, |b: &mut [u8; 512]| {
                crate::av1::encoder::bitstream::write_obu_hdr_bytes(
                    keep,
                    &mut fhc,
                    OBU_SEQUENCE_HEADER,
                    idc,
                    false,
                    0,
                    b,
                )
            }) else {
                return ::core::ptr::null_mut();
            };
            self.with_fpmt_cpi(None, |e| e.wr(fld!(AV1_COMP, frame_header_count), fhc));
            let (fbsz, hbp, nl) = (
                ::core::mem::size_of::<aom_fixed_buf_t>(),
                hb.as_ptr(),
                ::core::ptr::null_mut(),
            );
            use ::core::ptr::copy_nonoverlapping as cpy;
            // SAFETY: allocates a `malloc`-owned `aom_fixed_buf_t` + `sz`-byte buffer for the caller to free.
            unsafe {
                let (gh, buf) = (malloc(fbsz) as *mut aom_fixed_buf_t, malloc(sz));
                if gh.is_null() || buf.is_null() {
                    return ((free(gh.cast()), free(buf)), nl).1;
                }
                (cpy(hbp, buf.cast(), sz), (*gh).buf = buf, (*gh).sz = sz);
                gh
            }
        }

        pub(super) fn remove_primary_safe(mut self) {
            let p = self.ppi;
            let lvl = self.ppi_rd(fld!(AV1_PRIMARY, level_params.level_info));
            let la = self.ppi_rd(fld!(AV1_PRIMARY, lookahead));
            let tpl_sf = self.ppi_rd(fld!(AV1_PRIMARY, tpl_sb_rdmult_scaling_factors));
            let txfm_l = self.ppi_rd(fld!(AV1_PRIMARY, tpl_data.txfm_stats_list));
            self.ppi_wr(
                fld!(AV1_PRIMARY, tpl_sb_rdmult_scaling_factors),
                ::core::ptr::null_mut(),
            );
            let mut sp = self.ppi_rd(fld!(AV1_PRIMARY, tpl_data.tpl_stats_pool));
            let td = p.at::<TplParams>(fld!(AV1_PRIMARY, tpl_data));
            let tfi = p.at(fld!(AV1_PRIMARY, tf_info));
            let tms = p.at(fld!(AV1_PRIMARY, tpl_data.tpl_mt_sync));
            let src_fb = p.at(fld!(AV1_PRIMARY, tpl_data.prev_gop_arf_src));
            let rec_fb = p.at(fld!(AV1_PRIMARY, tpl_data.prev_gop_arf_tpl_recon));
            let pool = p.at(fld!(AV1_PRIMARY, tpl_data.tpl_rec_pool)).elem(0);
            let ttd = self.ppi_rd(fld!(AV1_PRIMARY, p_mt_info.tile_thr_data));
            let wrk = self.ppi_rd(fld!(AV1_PRIMARY, p_mt_info.workers));
            for slot in &mut sp {
                *slot = ::core::ptr::null_mut();
            }
            self.ppi_wr(fld!(AV1_PRIMARY, tpl_data.prev_gop_arf_disp_order), -1);
            let old_sp = self.ppi_rd(fld!(AV1_PRIMARY, tpl_data.tpl_stats_pool));
            self.ppi_wr(fld!(AV1_PRIMARY, tpl_data.tpl_stats_pool), sp);
            let _ = td;
            let (d0, d1, d2, d3, d4, d5, d6) = (
                av1_tf_info_free,
                aom_free,
                av1_lookahead_destroy,
                aom_free_frame_buffer,
                av1_tpl_dealloc,
                av1_terminate_workers,
                free_thread_data,
            );
            let fbs_end = [src_fb, rec_fb];
            let mut free_pre = [::core::ptr::null_mut::<::core::ffi::c_void>();
                2 + MAX_NUM_OPERATING_POINTS as usize + MAX_LAG_BUFFERS as usize];
            (free_pre[0], free_pre[1]) = (tpl_sf.cast(), txfm_l.cast());
            for (i, q) in lvl.into_iter().enumerate() {
                free_pre[2 + i] = q.cast();
            }
            for (i, q) in old_sp.into_iter().enumerate() {
                free_pre[2 + MAX_NUM_OPERATING_POINTS as usize + i] = q.cast();
            }
            let free_tail = [ttd.cast(), wrk.cast(), p.cast()];
            let n_lag = MAX_LAG_BUFFERS as usize;
            // SAFETY: `p` and all owned sub-allocations are exclusively owned on teardown.
            unsafe {
                _ = (d0(tfi), d2(la));
                free_pre.into_iter().for_each(|q| d1(q));
                (0..n_lag).for_each(|f| _ = d3(pool.add(f)));
                _ = (d3(fbs_end[0]), d3(fbs_end[1]), d4(tms), d5(p), d6(p));
                free_tail.into_iter().for_each(|q| d1(q));
            }
        }

        pub(super) fn init_primary_or_cleanup(
            mut self,
            num_lap: i32,
            oxcf: &AV1EncoderConfig,
        ) -> *mut AV1_PRIMARY {
            let err =
                pm::<AV1_PRIMARY, aom_internal_error_info>(self.ppi, fld!(AV1_PRIMARY, error));
            let run = || core::create_primary_compressor_inner(&mut self, num_lap, oxcf);
            // SAFETY: `self.ppi` is exclusively owned with valid `error`.
            let ok = unsafe { err_scope(err, run) };
            if ok.is_some() {
                self.ppi
            } else {
                self.remove_primary_safe();
                ::core::ptr::null_mut()
            }
        }
    }

    // SAFETY: `bp` must be valid with `frame_bufs` covering `num_frame_bufs`.
    #[inline]
    pub(super) unsafe fn av1_adjust_ref_counts_fpmt_raw(bp: *mut BufferPool, map: i32, delta: i32) {
        for i in 0..(*bp).num_frame_bufs as usize {
            if map & (1 << i) != 0 {
                (*(*bp).frame_bufs.add(i)).ref_count += delta;
            }
        }
    }

    // SAFETY: caller guarantees all 8 pointers are valid, aligned, and mutually disjoint for `'a`.
    #[inline(always)]
    #[allow(clippy::type_complexity)]
    unsafe fn m8<'a, A, B, C, D, E, F, G, H>(
        p: (
            *mut A,
            *mut B,
            *mut C,
            *mut D,
            *mut E,
            *mut F,
            *mut G,
            *mut H,
        ),
    ) -> (
        &'a mut A,
        &'a mut B,
        &'a mut C,
        &'a mut D,
        &'a mut E,
        &'a mut F,
        &'a mut G,
        &'a mut H,
    ) {
        (
            &mut *p.0, &mut *p.1, &mut *p.2, &mut *p.3, &mut *p.4, &mut *p.5, &mut *p.6, &mut *p.7,
        )
    }

    #[inline(always)]
    fn pm<S, F>(p: *mut S, f: Field<S, F>) -> *mut F {
        p.at(f)
    }

    #[inline(always)]
    fn pc<S, F>(p: *const S, f: Field<S, F>) -> *const F {
        p.at(f)
    }

    #[inline(always)]
    #[allow(clippy::type_complexity)]
    fn ppi_ptrs(
        p: *mut AV1_PRIMARY,
    ) -> (
        (
            *mut SequenceHeader,
            *mut PRIMARY_RATE_CONTROL,
            *mut GF_GROUP,
            *mut RTC_REF,
            *mut AV1LevelParams,
        ),
        (
            *mut [aom_variance_fn_ptr_t; 22],
            *mut FrameProbInfo,
            *mut i64,
            *mut [i32; 2],
            *mut i32,
        ),
        (*mut i32, *mut MV_STATS, *mut i64, *mut i64, *mut i32),
        (*mut i32, *mut i32, *mut i32, *mut u32, *mut u32),
        (
            *mut bool,
            *mut i32,
            *mut i32,
            *mut [i32; 8],
            *mut [i32; 7],
            *mut [*mut RefCntBuffer; 8],
        ),
    ) {
        (
            (
                pm(p, fld!(AV1_PRIMARY, seq_params)),
                pm(p, fld!(AV1_PRIMARY, p_rc)),
                pm(p, fld!(AV1_PRIMARY, gf_group)),
                pm(p, fld!(AV1_PRIMARY, rtc_ref)),
                pm(p, fld!(AV1_PRIMARY, level_params)),
            ),
            (
                pm(p, fld!(AV1_PRIMARY, fn_ptr)),
                pm(p, fld!(AV1_PRIMARY, frame_probs)),
                pm(p, fld!(AV1_PRIMARY, twopass.bits_left)),
                pm(p, fld!(AV1_PRIMARY, filter_level)),
                pm(p, fld!(AV1_PRIMARY, filter_level_u)),
            ),
            (
                pm(p, fld!(AV1_PRIMARY, filter_level_v)),
                pm(p, fld!(AV1_PRIMARY, mv_stats)),
                pm(p, fld!(AV1_PRIMARY, ts_start_last_show_frame)),
                pm(p, fld!(AV1_PRIMARY, ts_end_last_show_frame)),
                pm(p, fld!(AV1_PRIMARY, use_svc)),
            ),
            (
                pm(p, fld!(AV1_PRIMARY, b_calculate_psnr)),
                pm(p, fld!(AV1_PRIMARY, lap_enabled)),
                pm(p, fld!(AV1_PRIMARY, seq_params_locked)),
                pm(p, fld!(AV1_PRIMARY, number_spatial_layers)),
                pm(p, fld!(AV1_PRIMARY, number_temporal_layers)),
            ),
            (
                pm(p, fld!(AV1_PRIMARY, buffer_removal_time_present)),
                pm(p, fld!(AV1_PRIMARY, frames_left)),
                pm(p, fld!(AV1_PRIMARY, num_fp_contexts)),
                pm(p, fld!(AV1_PRIMARY, fb_of_context_type)),
                pm(p, fld!(AV1_PRIMARY, valid_gm_model_found)),
                pm(p, fld!(AV1_PRIMARY, ref_frame_map_copy)),
            ),
        )
    }

    // SAFETY: `ppi` must be a valid non-null `AV1_PRIMARY` exclusively accessible for `'a`
    // (no concurrent FPMT worker threads are reading/writing `ppi`).
    #[inline]
    unsafe fn project_ppi<'a>(p: *mut AV1_PRIMARY) -> PpiParts<'a> {
        let (a, b, c, d, e) = ppi_ptrs(p);
        let x = m8((a.0, a.1, a.2, a.3, a.4, b.0, b.1, b.2));
        let y = m8((b.3, b.4, c.0, c.1, c.2, c.3, c.4, d.0));
        let z = m8((d.1, d.2, d.3, d.4, e.0, e.1, e.2, e.3));
        build_ppi_parts(x, y, z, &mut *e.4, &mut *e.5)
    }

    #[inline(always)]
    #[allow(clippy::type_complexity)]
    fn build_ppi_parts<'a>(
        x: (
            &'a mut SequenceHeader,
            &'a mut PRIMARY_RATE_CONTROL,
            &'a mut GF_GROUP,
            &'a mut RTC_REF,
            &'a mut AV1LevelParams,
            &'a mut [aom_variance_fn_ptr_t; 22],
            &'a mut FrameProbInfo,
            &'a mut i64,
        ),
        y: (
            &'a mut [i32; 2],
            &'a mut i32,
            &'a mut i32,
            &'a mut MV_STATS,
            &'a mut i64,
            &'a mut i64,
            &'a mut i32,
            &'a mut i32,
        ),
        z: (
            &'a mut i32,
            &'a mut i32,
            &'a mut u32,
            &'a mut u32,
            &'a mut bool,
            &'a mut i32,
            &'a mut i32,
            &'a mut [i32; 8],
        ),
        e4: &'a mut [i32; 7],
        e5: &'a mut [*mut RefCntBuffer; 8],
    ) -> PpiParts<'a> {
        PpiParts {
            seq_params: x.0,
            p_rc: x.1,
            gf_group: x.2,
            rtc_ref: x.3,
            level_params: x.4,
            fn_ptr: x.5,
            frame_probs: x.6,
            twopass_bits_left_ref: x.7,
            filter_level: y.0,
            filter_level_u: y.1,
            filter_level_v: y.2,
            mv_stats: y.3,
            ts_start_last_show_frame: y.4,
            ts_end_last_show_frame: y.5,
            use_svc: y.6,
            b_calculate_psnr: y.7,
            lap_enabled: z.0,
            seq_params_locked: z.1,
            number_spatial_layers: z.2,
            number_temporal_layers: z.3,
            buffer_removal_time_present: z.4,
            frames_left: z.5,
            num_fp_contexts: z.6,
            fb_of_context_type: z.7,
            valid_gm_model_found: e4,
            ref_frame_map_copy: e5,
        }
    }

    pub(super) enum CfgCall<'b> {
        GetTileLimits,
        CalcTileCols,
        CalcTileRows,
        UpdateFrameSizePre,
        ReallocSegMaps(i32, i32),
        GrowSsimFactors(usize),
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
        InternalError(aom_codec_err_t, &'static ::core::ffi::CStr),
        SetError(aom_codec_err_t, &'static ::core::ffi::CStr),
        AllocMbModeInfo,
        InitNoiseEstimate,
        SetFrameSizeBuffersAndRefs,
        SourceLastTl0IfNeeded,
        PerFrameScratch,
        DisableRoiSeg,
    }

    /// The maps with one byte per mode info unit.
    enum MiMap {
        Segments,
        Active,
        Roi,
    }

    /// A structure of the caller whose pointers are known to fit the sizes stored next to them.
    /// Safe code can read it, but not replace its pointers.
    pub(crate) struct Live<R>(R);

    impl<R> Live<R> {
        // SAFETY: caller guarantees that for as long as the value lives, every non-null pointer in
        // the structure behind `r` is valid for the size, stride and border stored with it: for
        // reads in a frame, and for writes in the output buffer of `AV1_COMP_DATA`.
        #[inline(always)]
        pub(crate) unsafe fn new(r: R) -> Self {
            Self(r)
        }
    }

    impl<R: ::core::ops::Deref> ::core::ops::Deref for Live<R> {
        type Target = R::Target;
        #[inline(always)]
        fn deref(&self) -> &R::Target {
            &self.0
        }
    }

    impl Live<&mut AV1_COMP_DATA> {
        #[inline(always)]
        pub(crate) fn clear_frame_size(&mut self) {
            self.0.frame_size = 0;
        }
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
        ApplyDenoise(&'b Live<&'b YV12_BUFFER_CONFIG>, i64, i64),
        LookaheadPush(
            &'b Live<&'b YV12_BUFFER_CONFIG>,
            i64,
            i64,
            i32,
            aom_enc_frame_flags_t,
        ),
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
        // - pointers inside `AV1_COMP` and `AV1_PRIMARY` are null or refer to what the encoder
        //   stores there, and every C frame description or configuration lent to a method of the
        //   returned value describes live buffers of the stated size.
        // - the returned value is only lent to the frame functions of this module. They set the
        //   frame size, buffers, references and quantizer up before they code, filter or pack the
        //   frame, and only store sizes and pointers in the lent fields that fit these buffers.
        //   The requests that run a whole stage of libaom rely on that and cannot check it.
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
            let cpi = self.cpi;
            let ppi_ptr = self.rd(fld!(AV1_COMP, ppi));
            let cm: *mut AV1_COMMON = pm(cpi, fld!(AV1_COMP, common));
            let (q0, q1, q2, q3, q4, q5, q6) = (
                pc(ppi_ptr, fld!(AV1_PRIMARY, seq_params)),
                pc(ppi_ptr, fld!(AV1_PRIMARY, p_rc)),
                pc(ppi_ptr, fld!(AV1_PRIMARY, gf_group)),
                pc(ppi_ptr, fld!(AV1_PRIMARY, rtc_ref)),
                pc(ppi_ptr, fld!(AV1_PRIMARY, level_params)),
                pc(ppi_ptr, fld!(AV1_PRIMARY, use_svc)),
                pc(ppi_ptr, fld!(AV1_PRIMARY, b_calculate_psnr)),
            );
            let (q7, q8, q10, q11, q12) = (
                pc(ppi_ptr, fld!(AV1_PRIMARY, b_freeze_internal_state)),
                pc(ppi_ptr, fld!(AV1_PRIMARY, lap_enabled)),
                pc(ppi_ptr, fld!(AV1_PRIMARY, number_spatial_layers)),
                pc(ppi_ptr, fld!(AV1_PRIMARY, number_temporal_layers)),
                pc(ppi_ptr, fld!(AV1_PRIMARY, ref_frame_map_copy)),
            );
            let (p0, p1, p2, p3, p4, p5, p6, p7) = (
                pm(cpi, fld!(AV1_COMP, oxcf)),
                pm(cpi, fld!(AV1_COMP, rc)),
                pm(cpi, fld!(AV1_COMP, svc)),
                pm(cpi, fld!(AV1_COMP, sf)),
                pm(cpi, fld!(AV1_COMP, roi)),
                pm(cpi, fld!(AV1_COMP, active_map)),
                pm(cpi, fld!(AV1_COMP, ext_flags)),
                pm(cpi, fld!(AV1_COMP, refresh_frame)),
            );
            let (p8, p9, p10, p11, p12, p13, p14, p15) = (
                pm(cpi, fld!(AV1_COMP, gm_info.search_done)),
                pm(cpi, fld!(AV1_COMP, mv_stats)),
                pm(cpi, fld!(AV1_COMP, frame_info)),
                pm(cpi, fld!(AV1_COMP, frame_index_set)),
                pm(cpi, fld!(AV1_COMP, time_stamps)),
                pm(cpi, fld!(AV1_COMP, force_intpel_info)),
                pm(cpi, fld!(AV1_COMP, enc_quant_dequant_params)),
                pm(cpi, fld!(AV1_COMP, resize_pending_params)),
            );
            let (p16, p17, p18, p19, p20, p21, p22, p23) = (
                pm(cpi, fld!(AV1_COMP, mt_info)),
                pm(cpi, fld!(AV1_COMP, ducky_encode_info)),
                pm(cm, fld!(AV1_COMMON, features)),
                pm(cm, fld!(AV1_COMMON, current_frame)),
                pm(cm, fld!(AV1_COMMON, seg)),
                pm(cm, fld!(AV1_COMMON, lf)),
                pm(cm, fld!(AV1_COMMON, tiles)),
                pm(cm, fld!(AV1_COMMON, delta_q_info)),
            );
            let (p24, p25, p26, p27, p28, p29, p30, p31) = (
                pm(cm, fld!(AV1_COMMON, mi_params)),
                pm(cm, fld!(AV1_COMMON, rst_info)),
                pm(cm, fld!(AV1_COMMON, remapped_ref_idx)),
                pm(cm, fld!(AV1_COMMON, ref_frame_id)),
                pm(cm, fld!(AV1_COMMON, ref_frame_map)),
                pm(cm, fld!(AV1_COMMON, global_motion)),
                pm(cm, fld!(AV1_COMMON, quant_params)),
                pm(cm, fld!(AV1_COMMON, film_grain_params)),
            );
            let (p32, p33, p35, p36, p37, p38, p39) = (
                pm(cpi, fld!(AV1_COMP, mv_search_params)),
                pc(cpi, fld!(AV1_COMP, rd.RDMULT)),
                pm(cpi, fld!(AV1_COMP, twopass_frame)),
                pm(cpi, fld!(AV1_COMP, consec_zero_mv_alloc_size)),
                pm(cpi, fld!(AV1_COMP, ref_refresh_index)),
                pm(cpi, fld!(AV1_COMP, refresh_idx_available)),
                pm(cpi, fld!(AV1_COMP, ref_idx_to_skip)),
            );
            let (p40, p41, p42, p43, p44, p45, p46, p47) = (
                pm(cm, fld!(AV1_COMMON, width)),
                pm(cm, fld!(AV1_COMMON, height)),
                pm(cm, fld!(AV1_COMMON, render_width)),
                pm(cm, fld!(AV1_COMMON, render_height)),
                pm(cm, fld!(AV1_COMMON, show_frame)),
                pm(cm, fld!(AV1_COMMON, showable_frame)),
                pm(cm, fld!(AV1_COMMON, show_existing_frame)),
                pm(cm, fld!(AV1_COMMON, superres_scale_denominator)),
            );
            let (p48, p49, p50, p51, p52, p53, p54, p55) = (
                pm(cm, fld!(AV1_COMMON, superres_upscaled_width)),
                pm(cm, fld!(AV1_COMMON, superres_upscaled_height)),
                pm(cm, fld!(AV1_COMMON, current_frame_id)),
                pm(cm, fld!(AV1_COMMON, spatial_layer_id)),
                pm(cm, fld!(AV1_COMMON, temporal_layer_id)),
                pm(cpi, fld!(AV1_COMP, superres_mode)),
                pm(cpi, fld!(AV1_COMP, ambient_err)),
                pm(cpi, fld!(AV1_COMP, num_frame_recode)),
            );
            let (p56, p57, p58, p59, p60, p61, p62, p63) = (
                pm(cpi, fld!(AV1_COMP, speed)),
                pm(cpi, fld!(AV1_COMP, do_border_pad)),
                pm(cpi, fld!(AV1_COMP, do_frame_data_update)),
                pm(cpi, fld!(AV1_COMP, is_dropped_frame)),
                pm(cpi, fld!(AV1_COMP, use_ducky_encode)),
                pm(cpi, fld!(AV1_COMP, alloc_pyramid)),
                pm(cpi, fld!(AV1_COMP, data_alloc_width)),
                pm(cpi, fld!(AV1_COMP, data_alloc_height)),
            );
            let (p64, p65, p66, p67, p68, p69, p70, p71) = (
                pm(cpi, fld!(AV1_COMP, frame_size_related_setup_done)),
                pm(cpi, fld!(AV1_COMP, initial_mbs)),
                pm(cpi, fld!(AV1_COMP, use_screen_content_tools)),
                pm(cpi, fld!(AV1_COMP, is_screen_content_type)),
                pm(cpi, fld!(AV1_COMP, rt_reduce_num_ref_buffers)),
                pm(cpi, fld!(AV1_COMP, ref_frame_flags)),
                pm(cpi, fld!(AV1_COMP, gf_frame_index)),
                pm(cpi, fld!(AV1_COMP, existing_fb_idx_to_show)),
            );
            let (p72, p73, p74, p75, p76, p77, p78, p79) = (
                pm(cpi, fld!(AV1_COMP, frames_since_last_update)),
                pm(cpi, fld!(AV1_COMP, last_frame_type)),
                pm(cpi, fld!(AV1_COMP, scaled_last_source_available)),
                pm(cpi, fld!(AV1_COMP, framerate)),
                pm(cpi, fld!(AV1_COMP, src_sad_blk_alloc_size)),
                pm(cpi, fld!(AV1_COMP, palette_pixel_num)),
                pm(cpi, fld!(AV1_COMP, compressor_stage)),
                pm(cpi, fld!(AV1_COMP, do_update_frame_probs_txtype)),
            );
            let (p80, p81, p82, p83) = (
                pm(cpi, fld!(AV1_COMP, do_update_frame_probs_obmc)),
                pm(cpi, fld!(AV1_COMP, do_update_frame_probs_warp)),
                pm(cpi, fld!(AV1_COMP, do_update_frame_probs_interpfilter)),
                pm(cpi, fld!(AV1_COMP, do_update_vbr_bits_off_target_fast)),
            );
            let (sh_ppi, ex_ppi) = (
                mode == PpiMode::Shared && !ppi_ptr.is_null(),
                mode == PpiMode::Exclusive && !ppi_ptr.is_null(),
            );
            let g0 = (p0, p1, p2, p3, p4, p5, p6, p7);
            let g1 = (p8, p9, p10, p11, p12, p13, p14, p15);
            let g2 = (p16, p17, p18, p19, p20, p21, p22, p23);
            let g3 = (p24, p25, p26, p27, p28, p29, p30, p31);
            let g4 = (p32, p35, p36, p37, p38, p39, p40, p41);
            let g5 = (p42, p43, p44, p45, p46, p47, p48, p49);
            let g6 = (p50, p51, p52, p53, p54, p55, p56, p57);
            let g7 = (p58, p59, p60, p61, p62, p63, p64, p65);
            let g8 = (p66, p67, p68, p69, p70, p71, p72, p73);
            let g9 = (p74, p75, p76, p77, p78, p79, p80, p81);
            // SAFETY: `self.cpi` is an exclusively-owned `AV1_COMP` per `EncEnv::new`;
            // every projected leaf pointer above is strictly disjoint. `(*cpi).ppi` is
            // untouched for `PpiMode::None`, projected as shared `&` to immutable fields
            // for `PpiMode::Shared`, and projected exclusively for `PpiMode::Exclusive`.
            let (pr_raw, mut ppi_mut, ga, gb, gc) = unsafe {
                let r = sh_ppi.then(|| {
                    let a = (&*q0, &*q1, &*q2, &*q3, &*q4, &*q5, &*q6);
                    (a, (&*q7, &*q8, &*q10, &*q11, &*q12))
                });
                let a = (m8(g0), m8(g1), m8(g2), m8(g3));
                let b = (m8(g4), m8(g5), m8(g6), m8(g7));
                let c = (m8(g8), m8(g9), &*p33, &mut *p82, &mut *p83);
                (r, ex_ppi.then(|| project_ppi(ppi_ptr)), a, b, c)
            };
            let (t0, t1, t2, t3) = ga;
            let (t4, t5, t6, t7) = gb;
            let (t8, t9, r33, r82, r83) = gc;
            let ppi_read = pr_raw.map(|(x, y)| PpiRead {
                seq_params: x.0,
                p_rc: x.1,
                gf_group: x.2,
                rtc_ref: x.3,
                level_params: x.4,
                use_svc: x.5,
                b_calculate_psnr: x.6,
                b_freeze_internal_state: y.0,
                lap_enabled: y.1,
                number_spatial_layers: y.2,
                number_temporal_layers: y.3,
                ref_frame_map_copy: y.4,
            });
            let mut parts = EncParts {
                ppi: ppi_read,
                oxcf: t0.0,
                rc: t0.1,
                svc: t0.2,
                sf: t0.3,
                roi: t0.4,
                active_map: t0.5,
                ext_flags: t0.6,
                refresh_frame: t0.7,
                gm_search_done: t1.0,
                mv_stats: t1.1,
                frame_info: t1.2,
                frame_index_set: t1.3,
                time_stamps: t1.4,
                force_intpel_info: t1.5,
                enc_quant_dequant_params: t1.6,
                resize_pending_params: t1.7,
                mt_info: t2.0,
                ducky_encode_info: t2.1,
                features: t2.2,
                current_frame: t2.3,
                seg: t2.4,
                lf: t2.5,
                tiles: t2.6,
                delta_q_info: t2.7,
                mi_params: t3.0,
                rst_info: t3.1,
                remapped_ref_idx: t3.2,
                ref_frame_id: t3.3,
                ref_frame_map: t3.4,
                global_motion: t3.5,
                quant_params: t3.6,
                film_grain_params: t3.7,
                mv_search_params: t4.0,
                rd_mult_base: r33,
                twopass_frame: t4.1,
                consec_zero_mv_alloc_size: t4.2,
                ref_refresh_index: t4.3,
                refresh_idx_available: t4.4,
                ref_idx_to_skip: t4.5,
                width: t4.6,
                height: t4.7,
                render_width: t5.0,
                render_height: t5.1,
                show_frame: t5.2,
                showable_frame: t5.3,
                show_existing_frame: t5.4,
                superres_scale_denominator: t5.5,
                superres_upscaled_width: t5.6,
                superres_upscaled_height: t5.7,
                current_frame_id: t6.0,
                spatial_layer_id: t6.1,
                temporal_layer_id: t6.2,
                superres_mode: t6.3,
                ambient_err: t6.4,
                num_frame_recode: t6.5,
                speed: t6.6,
                do_border_pad: t6.7,
                do_frame_data_update: t7.0,
                is_dropped_frame: t7.1,
                use_ducky_encode: t7.2,
                alloc_pyramid: t7.3,
                data_alloc_width: t7.4,
                data_alloc_height: t7.5,
                frame_size_related_setup_done: t7.6,
                initial_mbs: t7.7,
                use_screen_content_tools: t8.0,
                is_screen_content_type: t8.1,
                rt_reduce_num_ref_buffers: t8.2,
                ref_frame_flags: t8.3,
                gf_frame_index: t8.4,
                existing_fb_idx_to_show: t8.5,
                frames_since_last_update: t8.6,
                last_frame_type: t8.7,
                scaled_last_source_available: t9.0,
                framerate: t9.1,
                src_sad_blk_alloc_size: t9.2,
                palette_pixel_num: t9.3,
                compressor_stage: t9.4,
                do_update_frame_probs_txtype: t9.5,
                do_update_frame_probs_obmc: t9.6,
                do_update_frame_probs_warp: t9.7,
                do_update_frame_probs_interpfilter: r82,
                do_update_vbr_bits_off_target_fast: r83,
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

        #[inline(always)]
        fn rd<S: EncRdRoot, T: Copy>(&self, f: Field<S, T>) -> T {
            let p = S::rd_ptr(self);
            assert!(!p.is_null(), "EncEnv::rd null root");
            // SAFETY: `p` is a valid root per `EncEnv::new` and `f` names a field of `S`.
            unsafe { p.at(f).read() }
        }

        #[inline(always)]
        fn wr<S: EncWrRoot, T>(&mut self, f: Field<S, T>, v: T) {
            let p = S::wr_ptr(self);
            assert!(!p.is_null(), "EncEnv::wr null root");
            // SAFETY: `p` is a valid exclusively-accessible root per `EncEnv::new` and `f` names one of its fields.
            unsafe { p.at(f).write(v) }
        }

        #[inline]
        fn yv_meta(&self, slot: YvSlot) -> Option<YvMeta> {
            let c = self.cpi;
            let cm = c.at::<AV1_COMMON>(fld!(AV1_COMP, common));
            let fixed = match slot {
                YvSlot::Source => Some(self.rd(fld!(AV1_COMP, source))),
                YvSlot::UnscaledSource => Some(self.rd(fld!(AV1_COMP, unscaled_source))),
                YvSlot::UnfilteredSource => Some(self.rd(fld!(AV1_COMP, unfiltered_source))),
                YvSlot::UnscaledLastSource => Some(self.rd(fld!(AV1_COMP, unscaled_last_source))),
                YvSlot::OrigSource => Some(c.at(fld!(AV1_COMP, orig_source))),
                YvSlot::ScaledSource => Some(c.at(fld!(AV1_COMP, scaled_source))),
                YvSlot::ScaledLastSource => Some(c.at(fld!(AV1_COMP, scaled_last_source))),
                YvSlot::SourceLastTl0 => Some(c.at(fld!(AV1_COMP, svc.source_last_TL0))),
                YvSlot::CurFrameBuf => {
                    let cf = self.rd(fld!(AV1_COMP, common.cur_frame));
                    Some(if cf.is_null() {
                        ::core::ptr::null_mut()
                    } else {
                        cf.at(fld!(RefCntBuffer, buf))
                    })
                }
                YvSlot::PrevGopArfSrc => Some(
                    self.rd(fld!(AV1_COMP, ppi))
                        .at(fld!(AV1_PRIMARY, tpl_data.prev_gop_arf_src)),
                ),
                YvSlot::PrevGopArfRecon => Some(
                    self.rd(fld!(AV1_COMP, ppi))
                        .at(fld!(AV1_PRIMARY, tpl_data.prev_gop_arf_tpl_recon)),
                ),
                YvSlot::LookaheadBuf | YvSlot::TplRecPic(_) | YvSlot::RefFrame(_) => None,
            };
            let (tf_p, la_p, f_rf) = (
                self.rd(fld!(AV1_PRIMARY, tpl_data.tpl_frame)),
                self.rd(fld!(AV1_PRIMARY, lookahead)),
                get_ref_frame_yv12_buf,
            );
            let (yk, yi, yrf) = match (fixed, slot) {
                (Some(_), _) => (0u8, 0usize, 0i8),
                (None, YvSlot::LookaheadBuf) => (1, 0, 0),
                (None, YvSlot::TplRecPic(i)) => (2, i, 0),
                (None, YvSlot::RefFrame(rf)) => (3, 0, rf),
                _ => unreachable!(),
            };
            let (q_fix, t) = (fixed.unwrap_or(::core::ptr::null_mut()), tf_p);
            assert!(yk != 1 || !la_p.is_null(), "yv_meta: no lookahead");
            assert!(yi < MAX_TPL_FRAME_IDX as usize, "yv_meta: TPL frame index");
            // SAFETY: `cm`, `la_p`, and `t` (when non-null) are valid per `EncEnv`. `t` points
            // `REF_FRAMES + 1` entries into `tpl_stats_buffer`, so `yi < MAX_TPL_FRAME_IDX` stays
            // inside it. `f_rf` returns null for a `yrf` without a reference frame.
            let b_opt = unsafe {
                match yk {
                    0 => q_fix.as_ref(),
                    1 => Some(&(*(*la_p).buf).img),
                    2 if !t.is_null() => (*t.add(yi)).rec_picture.as_ref(),
                    2 => None,
                    _ => f_rf(cm, yrf).as_ref(),
                }
            };
            let b = b_opt?;
            let (cw, ch, w, h, stride, yb, crop_h) = yv12_info(b);
            // A high bit depth buffer stores half the address of its samples.
            let shift = u32::from(b.flags & YV12_FLAG_HIGHBITDEPTH != 0);
            let end = (b.buffer_alloc as usize).saturating_add(b.buffer_alloc_sz);
            let y_room = end.saturating_sub((yb as usize) << shift) >> shift;
            Some(YvMeta {
                cfg: b,
                cw,
                ch,
                w,
                h,
                stride,
                border: b.border,
                y_non_null: !yb.is_null(),
                y_ptr: yb,
                crop_h,
                alloc_sz: b.buffer_alloc_sz,
                y_room,
                sx: b.subsampling_x,
                sy: b.subsampling_y,
                flags: b.flags,
            })
        }

        #[inline]
        fn yv_slot_ptr(&self, slot: YvSlot) -> *mut YV12_BUFFER_CONFIG {
            let c = self.cpi;
            match slot {
                YvSlot::Source => self.rd(fld!(AV1_COMP, source)),
                YvSlot::UnscaledSource => self.rd(fld!(AV1_COMP, unscaled_source)),
                YvSlot::UnfilteredSource => self.rd(fld!(AV1_COMP, unfiltered_source)),
                YvSlot::UnscaledLastSource => self.rd(fld!(AV1_COMP, unscaled_last_source)),
                YvSlot::OrigSource => c.at(fld!(AV1_COMP, orig_source)),
                YvSlot::ScaledSource => c.at(fld!(AV1_COMP, scaled_source)),
                YvSlot::ScaledLastSource => c.at(fld!(AV1_COMP, scaled_last_source)),
                YvSlot::SourceLastTl0 => c.at(fld!(AV1_COMP, svc.source_last_TL0)),
                YvSlot::CurFrameBuf => {
                    let cf = self.rd(fld!(AV1_COMP, common.cur_frame));
                    if cf.is_null() {
                        ::core::ptr::null_mut()
                    } else {
                        cf.at(fld!(RefCntBuffer, buf))
                    }
                }
                YvSlot::PrevGopArfSrc => self
                    .rd(fld!(AV1_COMP, ppi))
                    .at(fld!(AV1_PRIMARY, tpl_data.prev_gop_arf_src)),
                YvSlot::PrevGopArfRecon => self
                    .rd(fld!(AV1_COMP, ppi))
                    .at(fld!(AV1_PRIMARY, tpl_data.prev_gop_arf_tpl_recon)),
                YvSlot::LookaheadBuf | YvSlot::TplRecPic(_) | YvSlot::RefFrame(_) => {
                    ::core::ptr::null_mut()
                }
            }
        }

        #[inline]
        fn cpi_void(&mut self, idx: usize) {
            self.cpi_call(CpiCall::Void(idx));
        }

        #[inline]
        fn cpi_arg(&mut self, idx: usize, v: i32) {
            self.cpi_call(CpiCall::Arg(idx, v));
        }

        /// Runs one libaom function on the encoder and returns its integer results.
        #[inline]
        fn cpi_call(&mut self, op: CpiCall<'_>) -> [i32; 3] {
            const VOID: [unsafe extern "C-unwind" fn(*mut AV1_COMP); 40] = [
                av1_cdef_search,
                av1_superres_post_encode,
                av1_init_level_info,
                av1_save_all_coding_context,
                restore_all_coding_context,
                av1_setup_frame_size,
                av1_set_mv_search_params,
                av1_setup_frame,
                av1_apply_active_map,
                av1_apply_roi_map,
                av1_cyclic_refresh_setup,
                av1_vaq_frame_setup,
                av1_setup_in_frame_q_adj,
                av1_encode_frame,
                av1_adjust_gf_refresh_qp_one_pass_rt,
                av1_finalize_encoded_frame,
                av1_rc_postencode_update_drop_frame,
                release_scaled_references,
                av1_set_mb_ssim_rdmult_scaling,
                av1_init_mb_wiener_var_buffer,
                av1_set_mb_wiener_variance,
                av1_init_mb_ur_var_buffer,
                av1_set_mb_ur_variance,
                av1_twopass_postencode_update,
                av1_svc_update_buffer_slot_refreshed,
                av1_svc_set_reference_was_previous,
                av1_save_layer_context,
                check_reset_rc_flag,
                alloc_mb_mode_info_buffers,
                av1_alloc_txb_buf,
                av1_init_second_pass,
                av1_init_single_pass_lap,
                av1_init_cdef_worker,
                av1_init_lr_mt_buffers,
                av1_set_rd_speed_thresholds,
                av1_update_noise_estimate,
                av1_one_pass_cbr_svc_start_layer,
                av1_row_mt_mem_dealloc,
                av1_free_txb_buf,
                av1_free_svc_cyclic_refresh,
            ];
            const ARG: [unsafe extern "C-unwind" fn(*mut AV1_COMP, i32); 6] = [
                av1_set_speed_features_framesize_independent,
                av1_set_speed_features_framesize_dependent,
                av1_set_speed_features_qindex_dependent,
                av1_pick_and_set_high_precision_mv,
                av1_determine_sc_tools_with_encoding,
                av1_collect_mv_stats,
            ];
            const QUERY: [unsafe extern "C-unwind" fn(*const AV1_COMP) -> i32; 3] = [
                av1_superres_in_recode_allowed,
                av1_frame_allows_smart_mv,
                is_stat_generation_stage,
            ];
            const COMMON: [unsafe extern "C-unwind" fn(*mut AV1_COMMON); 7] = [
                av1_reset_segment_features,
                av1_free_context_buffers,
                av1_loop_filter_init,
                av1_setup_frame_contexts,
                set_postproc_filter_default_params,
                av1_free_restoration_buffers,
                av1_remove_common,
            ];
            let (cpi, mut a, mut b, mut c) = (self.cpi, 0, 0, 0);
            let cm: *mut AV1_COMMON = cpi.at(fld!(AV1_COMP, common));
            let err = self.rd(fld!(AV1_COMP, common.error));
            let rd_args = matches!(op, CpiCall::SuperresRdmult).then(|| {
                let types = self.rd(fld!(AV1_PRIMARY, gf_group.update_type));
                (
                    self.rd(fld!(AV1_PRIMARY, seq_params.bit_depth)),
                    types[self.rd(fld!(AV1_COMP, gf_frame_index)) as usize],
                    self.rd(fld!(AV1_COMP, common.quant_params.base_qindex)),
                    self.rd(fld!(AV1_COMP, oxcf.tune_cfg.tuning)),
                    self.rd(fld!(AV1_COMP, oxcf.mode)),
                )
            });
            let packets = matches!(op, CpiCall::AddPacket(_))
                .then(|| self.rd(fld!(AV1_PRIMARY, output_pkt_list)));
            // SAFETY: `cpi` is a valid, exclusively accessible encoder per `EncEnv::new`, and so
            // are its `common`, `error` and packet list. The functions in the tables accept any speed
            // or quantizer index; the frame they work on is set up, also per `new`. All other pointers
            // come from live locals or references, and the frames and output buffer described by them
            // are live.
            unsafe {
                match op {
                    CpiCall::Void(i) => VOID[i](cpi),
                    CpiCall::Arg(i, v) => ARG[i](cpi, v),
                    CpiCall::DropFrame => a = av1_rc_drop_frame(cpi),
                    CpiCall::Query(i) => a = QUERY[i](cpi),
                    CpiCall::Common(i) => COMMON[i](cm),
                    CpiCall::FrameSizeBounds => {
                        let target = self.rd(fld!(AV1_COMP, rc.this_frame_target));
                        av1_rc_compute_frame_size_bounds(cpi, target, &raw mut a, &raw mut b);
                    }
                    CpiCall::SizeDependentVars => {
                        av1_set_size_dependent_vars(cpi, &raw mut a, &raw mut b, &raw mut c);
                    }
                    CpiCall::Overshoot(q) => {
                        b = q;
                        a = av1_encodedframe_overshoot_cbr(cpi, &raw mut b);
                    }
                    CpiCall::DropCbr(size) => a = av1_postencode_drop_cbr(cpi, size),
                    CpiCall::SuperresRdmult => {
                        let (bd, ty, q, tuning, mode) = rd_args.expect("read above");
                        a = av1_compute_rd_mult_based_on_qindex(bd, ty, q, tuning, mode);
                    }
                    CpiCall::Pack(d, size, id) => {
                        a = av1_pack_bitstream(cpi, d.as_mut_ptr().cast(), d.len(), size, id);
                    }
                    CpiCall::AddPacket(p) => {
                        aom_codec_pkt_list_add(packets.expect("read above"), p);
                    }
                    CpiCall::NoiseLevel(sd, bd, level) => {
                        av1_estimate_noise_level(sd, level, AOM_PLANE_Y, AOM_PLANE_Y, bd, 16);
                    }
                    CpiCall::Encode(cd) => {
                        if assign_cur_frame_new_fb(cm).is_null() {
                            aom_internal_error(err, AOM_CODEC_ERROR, ERR_CUR_FB.as_ptr().cast());
                        }
                        a = av1_encode_strategy(
                            cpi,
                            &raw mut cd.frame_size,
                            cd.cx_data.cast(),
                            cd.cx_data_sz,
                            &raw mut cd.lib_flags,
                            &raw mut cd.ts_frame_start,
                            &raw mut cd.ts_frame_end,
                            cd.timestamp_ratio,
                            &raw mut cd.pop_lookahead,
                            cd.flush,
                        );
                    }
                }
            }
            [a, b, c]
        }

        /// Reads a reference buffer that the encoder points to.
        #[inline]
        fn ref_info(&self, slot: RefSlot) -> Option<RefInfo> {
            let b: *mut RefCntBuffer = match slot {
                RefSlot::Current => self.rd(fld!(AV1_COMP, common.cur_frame)),
                RefSlot::Previous => self.rd(fld!(AV1_COMP, common.prev_frame)),
                RefSlot::LastShown => self.rd(fld!(AV1_COMP, last_show_frame_buf)),
                RefSlot::Map(i) => self.rd(fld!(AV1_COMP, common.ref_frame_map).nth(i)),
            };
            if b.is_null() {
                return None;
            }
            // SAFETY: a non-null pointer in one of these slots refers to a live buffer of the pool.
            Some(unsafe {
                let has_map = !(*b).seg_map.is_null();
                RefInfo {
                    addr: b as usize,
                    seg_map_len: i64::from(has_map)
                        * i64::from((*b).mi_rows)
                        * i64::from((*b).mi_cols),
                    seg_map: (*b).seg_map,
                    meta: ((*b).ref_count, (*b).display_order_hint, (*b).pyramid_level),
                    buf: (*b).buf,
                }
            })
        }

        /// The smallest size that the users of an allocation slot rely on.
        #[inline]
        fn min_alloc_bytes(&self, slot: u8, idx: usize) -> usize {
            use ::core::mem::size_of;
            let dim = |v: i32| usize::try_from(v).expect("negative mode-info dimension");
            let (rows, cols) = (
                dim(self.rd(fld!(AV1_COMP, common.mi_params.mi_rows))),
                dim(self.rd(fld!(AV1_COMP, common.mi_params.mi_cols))),
            );
            let (sb, hbd, mono) = (
                self.rd(fld!(SequenceHeader, sb_size)) as usize,
                usize::from(self.rd(fld!(SequenceHeader, use_highbitdepth)) != 0),
                usize::from(self.rd(fld!(SequenceHeader, monochrome)) != 0),
            );
            match slot {
                0 | 1 => rows * cols,
                2 => size_of::<AV1LevelInfo>(),
                3 => size_of::<PALETTE_BUFFER>(),
                4 => 128 * 128 * size_of::<CONV_BUF_TYPE>(),
                5 => 2 * MAX_MB_PLANE as usize * 128 * 128,
                6 => (1 + hbd) * 160 * 128,
                7 => size_of::<MvCosts>(),
                8 => {
                    assert!(!self.rd(fld!(AV1_COMP, cyclic_refresh)).is_null());
                    rows * cols
                }
                9 => {
                    assert!(self.is_layer(idx as i64), "raw_alloc: layer index");
                    rows * cols
                }
                10 => size_of::<FRAME_CONTEXT>(),
                11 => 4096 * size_of::<u32>(),
                12 => (rows * cols) >> 2,
                13 | 14 => rows.div_ceil(4) * cols.div_ceil(4) * size_of::<f64>(),
                15 => {
                    size_of::<PixelLevelGradientInfo>() * (PLANE_TYPES as usize >> mono) * 128 * 128
                }
                16 => {
                    size_of::<Block4x4VarInfo>()
                        * mi_size_wide[sb] as usize
                        * mi_size_high[sb] as usize
                }
                _ => {
                    assert!(idx >= if sb == BLOCK_64X64 as usize { 1 } else { 4 });
                    size_of::<VP64x64>() * idx
                }
            }
        }

        /// Whether `i` selects an allocated entry of `svc.layer_context`.
        #[inline]
        fn is_layer(&self, i: i64) -> bool {
            let n = i64::from(self.rd(fld!(AV1_COMP, svc.num_allocated_layers)));
            !self.rd(fld!(AV1_COMP, svc.layer_context)).is_null() && (0..n).contains(&i)
        }

        #[inline]
        fn raw_alloc(&mut self, slot: u8, idx: usize, kind: AllocKind, id: usize) {
            let nl: *mut *mut ::core::ffi::c_void = ::core::ptr::null_mut();
            let c = self.cpi;
            assert!(
                kind.bytes() >= self.min_alloc_bytes(slot, idx),
                "raw_alloc: size"
            );
            let (static_dst, mir, mode) = match slot {
                0 => (void_slot(c, fld!(AV1_COMP, enc_seg.map)), nl, 1),
                1 => (void_slot(c, fld!(AV1_COMP, active_map.map)), nl, 1),
                2 => {
                    assert!(idx < MAX_NUM_OPERATING_POINTS as usize);
                    (nl, nl, 2)
                }
                3 => (void_slot(c, fld!(AV1_COMP, td.mb.palette_buffer)), nl, 2),
                4 => (
                    void_slot(c, fld!(AV1_COMP, td.mb.tmp_conv_dst)),
                    void_slot(c, fld!(AV1_COMP, td.mb.e_mbd.tmp_conv_dst)),
                    2,
                ),
                5 => {
                    assert!(idx < 2);
                    (
                        c.at(fld!(AV1_COMP, td.mb.tmp_pred_bufs)).elem(idx).cast(),
                        c.at(fld!(AV1_COMP, td.mb.e_mbd.tmp_obmc_bufs))
                            .elem(idx)
                            .cast(),
                        2,
                    )
                }
                6 => (
                    void_slot(c, fld!(AV1_COMP, td.mb.upsample_pred)),
                    void_slot(c, fld!(AV1_COMP, td.mb.e_mbd.tmp_upsample_pred)),
                    2,
                ),
                7 => (
                    void_slot(c, fld!(AV1_COMP, td.mv_costs_alloc)),
                    void_slot(c, fld!(AV1_COMP, td.mb.mv_costs)),
                    0,
                ),
                8 | 9 => (nl, nl, 1),
                10 if idx == 0 => (void_slot(c, fld!(AV1_COMP, common.fc)), nl, 3),
                10 => (
                    void_slot(c, fld!(AV1_COMP, common.default_frame_context)),
                    nl,
                    3,
                ),
                11 => {
                    assert!(idx < 2);
                    (
                        c.at(fld!(AV1_COMP, td.mb.intrabc_hash_info.hash_value_buffer))
                            .elem(idx)
                            .cast(),
                        nl,
                        0,
                    )
                }
                12 => (
                    void_slot(c, fld!(AV1_COMP, consec_zero_mv)),
                    nl,
                    if idx == 2 { 4 } else { u8::from(idx != 0) },
                ),
                13 => (
                    void_slot(c, fld!(AV1_COMP, ssim_rdmult_scaling_factors)),
                    nl,
                    1,
                ),
                14 => (
                    void_slot(c, fld!(AV1_COMP, tpl_rdmult_scaling_factors)),
                    nl,
                    0,
                ),
                15 => (
                    void_slot(c, fld!(AV1_COMP, td.pixel_gradient_info)),
                    void_slot(c, fld!(AV1_COMP, td.mb.pixel_gradient_info)),
                    2,
                ),
                16 => (
                    void_slot(c, fld!(AV1_COMP, td.src_var_info_of_4x4_sub_blocks)),
                    void_slot(c, fld!(AV1_COMP, td.mb.src_var_info_of_4x4_sub_blocks)),
                    2,
                ),
                _ => (void_slot(c, fld!(AV1_COMP, td.vt64x64)), nl, 2),
            };
            let zero_n = match (mode, kind) {
                (3, _) => ::core::mem::size_of::<FRAME_CONTEXT>(),
                (4, AllocKind::Malloc(n)) => n,
                _ => 0,
            };
            let err = self.rd(fld!(AV1_COMP, common.error));
            let need_free_vt = slot >= 17
                && !self.rd(fld!(AV1_COMP, td.vt64x64)).is_null()
                && idx as i32 != self.rd(fld!(AV1_COMP, td.num_64x64_blocks));
            if need_free_vt {
                self.free_buf(OwnedBuf::Vt64x64);
            }
            let dst = match slot {
                2 => self
                    .rd(fld!(AV1_COMP, ppi))
                    .at(fld!(AV1_PRIMARY, level_params.level_info))
                    .elem(idx)
                    .cast(),
                8 => self
                    .rd(fld!(AV1_COMP, cyclic_refresh))
                    .at(fld!(CYCLIC_REFRESH, map))
                    .cast(),
                9 => {
                    let lc = self.rd(fld!(AV1_COMP, svc.layer_context)).wrapping_add(idx);
                    self.raw_cfg(33, idx as i64, 0, None, c"");
                    lc.at(fld!(LAYER_CONTEXT, map)).cast()
                }
                _ => static_dst,
            };
            let (free_old, nl, has_m) = (
                mode == 1 || mode == 4,
                ::core::ptr::null_mut(),
                !mir.is_null(),
            );
            assert!(!dst.is_null(), "raw_alloc: no owner for the slot");
            // SAFETY: `err` is valid per `EncEnv::new`; `dst` and `mir` (when non-null) are pointer
            // fields of live structs owned by `self.cpi` that hold null or an `aom_malloc` allocation.
            unsafe {
                let mut p = *dst;
                _ = free_old.then(|| (aom_free(p), p = nl, *dst = nl, has_m.then(|| *mir = nl)));
                _ = (mode != 2 || p.is_null()).then(|| {
                    p = checked_alloc(err, kind, id);
                    _ = (zero_n > 0).then(|| memset(p, 0, zero_n));
                    *dst = p;
                });
                _ = has_m.then(|| *mir = p);
            }
            if slot >= 17 {
                self.wr(fld!(AV1_COMP, td.num_64x64_blocks), idx as i32);
            }
        }

        #[inline]
        fn raw_cfg(
            &mut self,
            k: u8,
            a: i64,
            b: usize,
            o: Option<&AV1EncoderConfig>,
            msg: &'static ::core::ffi::CStr,
        ) -> i32 {
            self.raw_enc(100 + k, a, b as i64, 0, None, o, msg, 0) as i32
        }

        #[inline]
        fn num_planes(&self) -> i32 {
            if self.rd(fld!(SequenceHeader, monochrome)) != 0 {
                1
            } else {
                MAX_MB_PLANE as i32
            }
        }

        /// Copies one frame buffer of this encoder into another one of the same geometry, or
        /// compares the two.
        #[inline]
        fn yv_pair(&mut self, src: YvSlot, dst: YvSlot, how: YvPair<'_>) {
            let s = self.yv_meta(src).expect("yv_pair: no source");
            let d = self.yv_meta(dst).expect("yv_pair: no destination");
            let dp = self.yv_slot_ptr(dst);
            assert!(!dp.is_null() && !::core::ptr::eq(s.cfg, dp) && s.y_ptr != d.y_ptr);
            assert_eq!((s.sx, s.sy), (d.sx, d.sy), "yv_pair: subsampling");
            assert_eq!(
                (s.flags ^ d.flags) & YV12_FLAG_HIGHBITDEPTH,
                0,
                "yv_pair: depth"
            );
            let same_size = match &how {
                YvPair::Copy(np) => (1..=3).contains(np) && (s.w, s.h) == (d.w, d.h),
                _ => (s.cw, s.ch) == (d.cw, d.ch),
            };
            assert!(same_size, "yv_pair: plane geometry");
            // SAFETY: `s.cfg` and `dp` are two distinct live frame buffers of this encoder whose
            // geometry and sample depth were just compared.
            unsafe {
                match how {
                    YvPair::Copy(np) => aom_yv12_copy_frame_c(s.cfg, dp, np),
                    YvPair::CopyCropped => {
                        aom_yv12_copy_y_c(s.cfg, dp, 1);
                        aom_yv12_copy_u_c(s.cfg, dp, 1);
                        aom_yv12_copy_v_c(s.cfg, dp, 1);
                    }
                    YvPair::Psnr(Some((bd, in_bd)), ps) => {
                        aom_calc_highbd_psnr(s.cfg, dp, ps, bd, in_bd);
                    }
                    YvPair::Psnr(None, ps) => aom_calc_psnr(s.cfg, dp, ps),
                }
            }
        }

        /// PSNR of the current frame against its source; `Some((bd, in_bd))` for high bit depth.
        #[inline]
        fn calc_psnr(&mut self, depth: Option<(u32, u32)>) -> PSNR_STATS {
            let mut ps = PSNR_STATS {
                psnr: [0.0; 4],
                sse: [0; 4],
                samples: [0; 4],
                psnr_hbd: [0.0; 4],
                sse_hbd: [0; 4],
                samples_hbd: [0; 4],
            };
            let how = YvPair::Psnr(depth, &mut ps);
            self.yv_pair(YvSlot::Source, YvSlot::CurFrameBuf, how);
            ps
        }

        #[inline]
        fn add_pkt(&mut self, pkt: &aom_codec_cx_pkt) {
            self.cpi_call(CpiCall::AddPacket(pkt));
        }

        #[inline]
        fn y_noise_level(&mut self, sd: &YV12_BUFFER_CONFIG, bd: i32) -> f64 {
            let mut level = 0.0_f64;
            self.cpi_call(CpiCall::NoiseLevel(sd, bd, &mut level));
            level
        }

        /// Attaches the two-pass statistics of the encoder configuration.
        #[inline]
        fn init_two_pass_stats(&mut self) {
            let input = self.rd(fld!(AV1_COMP, oxcf.twopass_stats_in));
            let pkts = input.sz / ::core::mem::size_of::<FIRSTPASS_STATS>();
            let first = input.buf.cast::<FIRSTPASS_STATS>();
            let ctx = self.rd(fld!(AV1_PRIMARY, twopass.stats_buf_ctx));
            let info = self
                .rd(fld!(AV1_COMP, ppi))
                .at(fld!(AV1_PRIMARY, twopass.firstpass_info));
            assert!(
                pkts > 0 && !first.is_null() && !ctx.is_null(),
                "no first-pass stats"
            );
            self.wr(fld!(AV1_COMP, twopass_frame.stats_in), first);
            // SAFETY: `first` holds `pkts > 0` packets per the configuration that `EncEnv::new`
            // covers, so the last one is `pkts - 1`; `ctx` and `info` belong to the primary encoder.
            unsafe {
                (*ctx).stats_in_start = first;
                (*ctx).stats_in_end = first.add(pkts - 1);
                av1_firstpass_info_init(info, first, (pkts - 1) as i32);
            }
        }

        #[inline]
        #[allow(clippy::too_many_arguments)]
        fn yv_realloc(
            &mut self,
            slot: YvSlot,
            w: i32,
            h: i32,
            hbd: i32,
            border: i32,
            alloc_only: bool,
            flags: i32,
        ) -> i32 {
            let (sx, sy, al, pyr) = (
                self.rd(fld!(SequenceHeader, subsampling_x)),
                self.rd(fld!(SequenceHeader, subsampling_y)),
                self.rd(fld!(AV1_COMP, common.features.byte_alignment)),
                self.rd(fld!(AV1_COMP, alloc_pyramid)),
            );
            let (z0, z1, f0, f1) = (
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
                aom_alloc_frame_buffer,
                aom_realloc_frame_buffer,
            );
            let dst = self.yv_slot_ptr(slot);
            assert!(!dst.is_null(), "yv_realloc: slot has no owned buffer");
            // SAFETY: `dst` is the non-null `YV12_BUFFER_CONFIG` that `self.cpi` / `self.ppi` owns for `slot`.
            unsafe {
                match alloc_only {
                    true => f0(dst, w, h, sx, sy, hbd, border, al, false, 0),
                    false => f1(dst, w, h, sx, sy, hbd, border, al, z0, None, z1, pyr, flags),
                }
            }
        }

        #[inline]
        fn dec_and_clear_cur_frame(&mut self) {
            self.release_ref(None);
        }

        /// Drops the reference held in `common.cur_frame` (`None`) or in `common.ref_frame_map[i]`,
        /// and clears the slot so that it cannot be dropped twice.
        #[inline]
        fn release_ref(&mut self, map_idx: Option<usize>) {
            let slot = match map_idx {
                None => self.cpi.at(fld!(AV1_COMP, common.cur_frame)),
                Some(i) => self.cpi.at(fld!(AV1_COMP, common.ref_frame_map)).elem(i),
            };
            // SAFETY: `slot` is a pointer field of `self.cpi`; a non-null value refers to a live
            // `RefCntBuffer` of the buffer pool on which this encoder holds one reference.
            unsafe {
                let buf = slot.replace(::core::ptr::null_mut());
                if !buf.is_null() {
                    (*buf).ref_count -= 1;
                }
            }
        }

        /// Frees one heap buffer owned by `self.cpi` and clears its slot.
        #[inline]
        fn free_buf(&mut self, b: OwnedBuf) {
            let c = self.cpi;
            let slot = match b {
                OwnedBuf::Vt64x64 => void_slot(c, fld!(AV1_COMP, td.vt64x64)),
                OwnedBuf::MvCosts => void_slot(c, fld!(AV1_COMP, td.mv_costs_alloc)),
                OwnedBuf::RoiMap => void_slot(c, fld!(AV1_COMP, roi.roi_map)),
            };
            // SAFETY: `slot` is a pointer field of `self.cpi` that is null or owns an `aom_malloc`
            // allocation; it is cleared here, so the allocation is freed once.
            unsafe { aom_free(slot.replace(::core::ptr::null_mut())) };
        }

        #[inline]
        pub(super) fn call_cfg(&mut self, op: CfgCall<'_>) -> i32 {
            match op {
                CfgCall::GetTileLimits => {
                    self.with_cpi_ppi(|p| {
                        let s = p.ppi.as_ref().unwrap().seq_params;
                        crate::av1::common::tile_common::get_tile_limits(
                            s,
                            p.mi_params.mi_rows,
                            p.mi_params.mi_cols,
                            p.tiles,
                        );
                    });
                    0
                }
                CfgCall::CalcTileCols => {
                    self.with_cpi_ppi(|p| {
                        let s = p.ppi.as_ref().unwrap().seq_params;
                        crate::av1::common::tile_common::calculate_tile_cols(
                            s,
                            p.mi_params.mi_rows,
                            p.mi_params.mi_cols,
                            p.tiles,
                        );
                    });
                    0
                }
                CfgCall::CalcTileRows => {
                    self.with_cpi_ppi(|p| {
                        let s = p.ppi.as_ref().unwrap().seq_params;
                        crate::av1::common::tile_common::calculate_tile_rows(
                            s,
                            p.mi_params.mi_rows,
                            p.tiles,
                        );
                    });
                    0
                }
                CfgCall::UpdateFrameSizePre => {
                    self.raw_cfg(3, 0, 0, None, c"");
                    let np = if self.rd(fld!(SequenceHeader, monochrome)) != 0 {
                        1
                    } else {
                        MAX_MB_PLANE as usize
                    };
                    for i in 0..np {
                        self.raw_cfg(4, 0, i, None, c"");
                    }
                    let ms = self.rd(fld!(AV1_COMP, common.mi_params.mi_stride));
                    let err = self.rd(fld!(AV1_COMP, common.error));
                    self.wr(fld!(AV1_COMP, td.mb.e_mbd.mi_stride), ms);
                    self.wr(fld!(AV1_COMP, td.mb.e_mbd.error_info), err);
                    self.raw_cfg(15, 0, 0, None, c"");
                    if self.rd(fld!(AV1_PRIMARY, seq_params_locked)) == 0 {
                        let nsl = self.rd(fld!(AV1_PRIMARY, number_spatial_layers)) as usize;
                        let sb = self.raw_cfg(19, 0, nsl, None, c"") as BLOCK_SIZE;
                        self.with_cpi_ppi_mut(|_, ppi| {
                            crate::av1::common::av1_common_int::set_sb_size_ref(
                                ppi.unwrap().seq_params,
                                sb,
                            );
                        });
                    }
                    0
                }
                CfgCall::ReallocSegMaps(mr, mc) => {
                    let sz = (mr * mc) as usize;
                    self.raw_alloc(0, 0, AllocKind::Calloc(sz, 1), 1);
                    let cr = self.rd(fld!(AV1_COMP, cyclic_refresh));
                    if !cr.is_null() {
                        self.raw_cfg(5, 0, 0, None, c"");
                    }
                    assert_enc_cond(
                        self.rd(fld!(aom_internal_error_info, setjmp)) != 0,
                        c"((cm)->error)->setjmp",
                        c"upstream/aom/av1/encoder/encoder_alloc.h",
                        126,
                        c"realloc_segmentation_maps",
                    );
                    self.raw_cfg(24, i64::from(mr), mc as usize, None, c"");
                    if self.rd(fld!(AV1_COMP, cyclic_refresh)).is_null() {
                        self.raw_cfg(34, 0, 0, None, c"");
                    }
                    self.raw_alloc(1, 0, AllocKind::Calloc(sz, 1), 3);
                    0
                }
                CfgCall::GrowSsimFactors(n) => {
                    let len = fld!(AV1_COMP, ssim_rdmult_alloc_len);
                    if n > self.rd(len) {
                        // An allocation failure raises; no length may be left behind then.
                        self.wr(len, 0);
                        self.raw_alloc(13, 0, AllocKind::Calloc(n, 8), 16);
                        self.wr(len, n);
                    }
                    0
                }
                CfgCall::UpdateFg(o) => self.raw_cfg(6, 0, 0, Some(o), c""),
                CfgCall::ChangeConfigInitBufs => {
                    let (kls, kfm, hbd, bd) = (
                        self.rd(fld!(AV1_PRIMARY, level_params.keep_level_stats)),
                        self.rd(fld!(AV1_COMP, oxcf.kf_cfg.key_freq_max)),
                        self.rd(fld!(SequenceHeader, use_highbitdepth)) as i32,
                        self.rd(fld!(SequenceHeader, bit_depth)) as i32,
                    );
                    self.wr(fld!(AV1_COMP, td.mb.e_mbd.bd), bd);
                    let gm = self
                        .cpi
                        .at(fld!(AV1_COMP, common.global_motion))
                        .elem(0)
                        .cast_const();
                    self.wr(fld!(AV1_COMP, td.mb.e_mbd.global_motion), gm);
                    if kfm != 0
                        && self
                            .rd(fld!(AV1_COMP, td.mb.comp_rd_buffer.pred0))
                            .is_null()
                    {
                        self.raw_cfg(7, 0, 0, None, c"");
                    }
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
                CfgCall::ResetSegHpAndFramerate => {
                    self.cpi_call(CpiCall::Common(0));
                    self.enc_op(0, 1, 0, 1);
                    let fr = self.rd(fld!(AV1_COMP, framerate));
                    self.new_framerate(fr);
                    0
                }
                CfgCall::FreeBeforeResizeRealloc => {
                    self.cpi_call(CpiCall::Common(1));
                    self.raw_cfg(9, 0, 0, None, c"");
                    self.wr(fld!(AV1_COMP, td.firstpass_ctx), ::core::ptr::null_mut());
                    0
                }
                CfgCall::AllocCompressorData => {
                    self.raw_cfg(3, 0, 0, None, c"");
                    let ns = !self.is_stat_gen();
                    let kfm = self.rd(fld!(AV1_COMP, oxcf.kf_cfg.key_freq_max));
                    if ns {
                        self.cpi_void(29);
                    }
                    self.free_buf(OwnedBuf::MvCosts);
                    self.raw_cfg(10, 0, 0, None, c"");
                    if self.raw_cfg(12, 0, 0, None, c"") != 0 {
                        self.raw_cfg(22, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_SMS);
                    }
                    self.raw_cfg(13, 0, 0, None, c"");
                    if self.rd(fld!(AV1_COMP, td.firstpass_ctx)).is_null() {
                        self.raw_cfg(22, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_PMC);
                    }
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
                    let (nsl, ntl) = (
                        self.rd(fld!(AV1_COMP, svc.number_spatial_layers)),
                        self.rd(fld!(AV1_COMP, svc.number_temporal_layers)),
                    );
                    if nsl > 1 {
                        for sl in 0..nsl {
                            self.raw_alloc(9, (sl * ntl) as usize, AllocKind::Calloc(n, 1), 11);
                        }
                    }
                    0
                }
                CfgCall::UpdateLayerCtxChangeConfig(bw) => self.raw_cfg(11, bw, 0, None, c""),
                CfgCall::CheckResetRcFlag => {
                    self.cpi_void(27);
                    0
                }
                CfgCall::LinkTdCounts => {
                    let p = self.cpi.at(fld!(AV1_COMP, counts));
                    self.wr(fld!(AV1_COMP, td.counts), p);
                    0
                }
                CfgCall::InitSfIdentityAndNoise => {
                    self.raw_cfg(14, 1, 1, None, c"");
                    self.raw_cfg(25, 0, 0, None, c"")
                }
                CfgCall::CreateCompAllocFc(s) => {
                    self.with_cpi(|p| {
                        p.mi_params.free_mi = Some(enc_free_mi);
                        p.mi_params.setup_mi = Some(enc_setup_mi);
                        p.mi_params.set_mb_mi = Some(if s {
                            stat_stage_set_mb_mi
                        } else {
                            enc_set_mb_mi
                        });
                    });
                    let sz = ::core::mem::size_of::<FRAME_CONTEXT>();
                    self.raw_alloc(10, 0, AllocKind::Memalign(32, sz), 12);
                    self.raw_alloc(10, 1, AllocKind::Memalign(32, sz), 13);
                    0
                }
                CfgCall::RcInit => {
                    self.raw_cfg(16, 0, 0, None, c"");
                    self.wr(fld!(AV1_COMP, tile_data), ::core::ptr::null_mut());
                    self.wr(fld!(AV1_COMP, last_show_frame_buf), ::core::ptr::null_mut());
                    0
                }
                CfgCall::CreateCompFinish(oxcf, cz, sn) => {
                    let cons = self.is_stat_cons();
                    let lap = self.rd(fld!(AV1_PRIMARY, lap_enabled)) != 0;
                    let kfm = self.rd(fld!(AV1_COMP, oxcf.kf_cfg.key_freq_max));
                    if cons {
                        if !lap {
                            self.init_two_pass_stats();
                            self.cpi_void(30);
                        } else {
                            self.raw_cfg(17, 0, 0, None, c"");
                            self.cpi_void(31);
                        }
                    }
                    if kfm != 0 {
                        self.raw_cfg(18, 0, 0, None, c"");
                    }
                    self.wr(fld!(AV1_COMP, td.mb.intrabc_hash_info.crc_initialized), 0);
                    self.wr(fld!(AV1_COMP, mb_weber_stats), ::core::ptr::null_mut());
                    self.wr(fld!(AV1_COMP, mb_delta_q), ::core::ptr::null_mut());
                    self.wr(
                        fld!(AV1_COMP, second_pass_log_stream),
                        ::core::ptr::null_mut(),
                    );
                    for i in 0..2 {
                        self.raw_alloc(11, i, AllocKind::Malloc(4096 * 4), 14);
                    }
                    self.cpi_arg(0, oxcf.speed);
                    self.cpi_arg(1, oxcf.speed);
                    self.raw_alloc(12, 0, AllocKind::Calloc(cz as usize, 1), 15);
                    self.wr(fld!(AV1_COMP, consec_zero_mv_alloc_size), cz);
                    self.call_cfg(CfgCall::GrowSsimFactors(sn));
                    self.raw_alloc(14, 0, AllocKind::Calloc(sn, 8), 17);
                    0
                }
                CfgCall::CreateCompInitQuantLpfLr => {
                    self.raw_cfg(20, 0, 0, None, c"");
                    av1_loop_restoration_precal();
                    let np = if self.rd(fld!(SequenceHeader, monochrome)) != 0 {
                        1
                    } else {
                        MAX_MB_PLANE as i32
                    };
                    self.with_cpi(|p| {
                        crate::av1::common::quant_common::qm_init(p.quant_params, np)
                    });
                    self.cpi_call(CpiCall::Common(2));
                    0
                }
                CfgCall::SetupInitialWidth => {
                    let sp = self.rd(fld!(AV1_COMP, oxcf.speed));
                    let ns = !self.is_stat_gen();
                    self.cpi_arg(0, sp);
                    self.cpi_arg(1, sp);
                    if ns && self.raw_cfg(21, 0, 0, None, c"") != 0 {
                        return 1;
                    }
                    self.dec_and_clear_cur_frame();
                    for i in 0..REF_FRAMES as usize {
                        self.release_ref(Some(i));
                    }
                    self.raw_cfg(38, 0, 0, None, c"");
                    self.init_motion_estimation();
                    0
                }
                CfgCall::InternalError(c, m) => self.raw_cfg(22, c as i64, 0, None, m),
                CfgCall::SetError(c, m) => self.raw_cfg(23, c as i64, 0, None, m),
                CfgCall::AllocMbModeInfo => {
                    self.cpi_void(28);
                    0
                }
                CfgCall::InitNoiseEstimate => self.raw_cfg(25, 0, 0, None, c""),
                CfgCall::SetFrameSizeBuffersAndRefs => {
                    let ns = !self.is_stat_gen();
                    let np = if self.rd(fld!(SequenceHeader, monochrome)) != 0 {
                        1
                    } else {
                        3
                    };
                    let lr = core::is_restoration_used(
                        self.rd(fld!(SequenceHeader, enable_restoration)),
                        self.rd(fld!(AV1_COMP, common.features.all_lossless)),
                        self.rd(fld!(AV1_COMP, common.tiles.large_scale)),
                    );
                    if lr {
                        self.with_cpi(|p| {
                            for i in 0..np as usize {
                                p.rst_info[i].frame_restoration_type = RESTORE_NONE;
                            }
                        });
                    }
                    let ft = self.rd(fld!(AV1_COMP, common.current_frame.frame_type)) as u32;
                    let io = ft == KEY_FRAME || ft == INTRA_ONLY_FRAME;
                    let dr = self.has_no_stats()
                        && self.rd(fld!(AV1_COMP, oxcf.rc_cfg.mode)) as u32 == AOM_CBR as u32
                        && self.rd(fld!(AV1_COMP, svc.spatial_layer_id)) > 0
                        && self.rd(fld!(AV1_COMP, oxcf.rc_cfg.target_bandwidth)) == 0;
                    self.raw_cfg(26, 0, 0, None, c"");
                    if self.rd(fld!(AV1_COMP, common.above_contexts.num_planes)) < np
                        || self.rd(fld!(AV1_COMP, common.above_contexts.num_mi_cols))
                            < self.rd(fld!(AV1_COMP, common.mi_params.mi_cols))
                        || self.rd(fld!(AV1_COMP, common.above_contexts.num_tile_rows))
                            < self.rd(fld!(AV1_COMP, common.tiles.rows))
                    {
                        if self.raw_cfg(27, 0, 0, None, c"") != 0 {
                            self.raw_cfg(22, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_CTX);
                        }
                    }
                    let rsz = self.with_cpi(|p| {
                        p.oxcf.resize_cfg.resize_mode as i32 != 0
                            || p.oxcf.superres_cfg.superres_mode as u32 != 0
                    });
                    let bp = av1_get_enc_border_size(
                        rsz,
                        self.rd(fld!(AV1_COMP, oxcf.kf_cfg.key_freq_max)) == 0,
                        self.rd(fld!(SequenceHeader, sb_size)),
                    );
                    self.wr(fld!(AV1_COMP, oxcf.border_in_pixels), bp);
                    let (w, h, hbd) = (
                        self.rd(fld!(AV1_COMP, common.width)),
                        self.rd(fld!(AV1_COMP, common.height)),
                        self.rd(fld!(SequenceHeader, use_highbitdepth)) as i32,
                    );
                    if self.yv_realloc(YvSlot::CurFrameBuf, w, h, hbd, bp, false, 0) != 0 {
                        self.raw_cfg(22, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_FB);
                    }
                    if ns {
                        self.cpi_void(32);
                    }
                    if lr {
                        let sgr =
                            usize::from(!self.rd(fld!(AV1_COMP, sf.lpf_sf.disable_sgr_filter)));
                        self.raw_cfg(28, 0, sgr, None, c"");
                        if self.rd(fld!(AV1_PRIMARY, p_mt_info.num_workers)) > 1 {
                            self.cpi_void(33);
                        }
                    }
                    self.init_motion_estimation();
                    let mut vr = 0_i32;
                    for rf in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
                        if let Some(m) = self.yv_meta(YvSlot::RefFrame(rf as MV_REFERENCE_FRAME)) {
                            let packed = ((m.cw as u64) << 32) | (m.ch as u32 as u64);
                            vr |= self.raw_cfg(36, i64::from(rf), packed as usize, None, c"");
                        }
                    }
                    self.raw_cfg(14, i64::from(w), h as usize, None, c"");
                    self.raw_cfg(31, 0, 0, None, c"");
                    if !io && vr == 0 && !dr {
                        self.raw_cfg(22, AOM_CODEC_CORRUPT_FRAME as i64, 0, None, ERR_REF);
                    }
                    0
                }
                CfgCall::SourceLastTl0IfNeeded => {
                    let en = self.rd(fld!(AV1_PRIMARY, use_svc)) != 0
                        || self.rd(fld!(AV1_COMP, oxcf.rc_cfg.drop_frames_water_mark)) > 0;
                    if en {
                        let tl0 = self.yv_meta(YvSlot::SourceLastTl0).unwrap();
                        let src = self.yv_meta(YvSlot::Source).unwrap();
                        let (dw, dh, sx, sy, hbd, bp) = (
                            self.rd(fld!(AV1_COMP, oxcf.frm_dim_cfg.width)),
                            self.rd(fld!(AV1_COMP, oxcf.frm_dim_cfg.height)),
                            self.rd(fld!(SequenceHeader, subsampling_x)),
                            self.rd(fld!(SequenceHeader, subsampling_y)),
                            self.rd(fld!(SequenceHeader, use_highbitdepth)) as i32,
                            self.rd(fld!(AV1_COMP, oxcf.border_in_pixels)),
                        );
                        if yv12_needs_realloc(
                            tl0.alloc_sz,
                            tl0.cw,
                            tl0.ch,
                            tl0.sx,
                            tl0.sy,
                            tl0.flags,
                            dw,
                            dh,
                            sx,
                            sy,
                            src.flags,
                        ) && self.yv_realloc(YvSlot::SourceLastTl0, dw, dh, hbd, bp, true, 0)
                            != 0
                        {
                            self.raw_cfg(22, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_TL0);
                        }
                    }
                    0
                }
                CfgCall::PerFrameScratch => {
                    let (hog, svar, mono, sb, pst) = self.with_cpi_ppi(|p| {
                        let io = matches!(
                            p.current_frame.frame_type as u32,
                            KEY_FRAME | INTRA_ONLY_FRAME
                        );
                        (
                            crate::av1::encoder::intra_mode_search_utils::core_impl::is_gradient_caching_for_hog_enabled(
                                io,
                                p.sf.rt_sf.use_nonrd_pick_mode,
                                p.sf.part_sf.partition_search_type,
                                p.sf.intra_sf.intra_pruning_with_hog,
                                p.sf.intra_sf.chroma_intra_pruning_with_hog,
                            ),
                            crate::av1::encoder::intra_mode_search_utils::core_impl::is_src_var_for_4x4_sub_blocks_caching_enabled(
                                p.oxcf.mode,
                                p.oxcf.speed,
                                p.sf.part_sf.partition_search_type,
                                p.sf.rt_sf.use_nonrd_pick_mode,
                                p.sf.rt_sf.hybrid_intra_pickmode,
                            ),
                            p.ppi.as_ref().unwrap().seq_params.monochrome as usize,
                            p.ppi.as_ref().unwrap().seq_params.sb_size,
                            p.sf.part_sf.partition_search_type as i32,
                        )
                    });
                    if hog {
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
                    if svar {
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
                    self.with_cpi(|p| {
                        (
                            p.seg.enabled,
                            p.seg.update_map,
                            p.seg.update_data,
                            p.seg.temporal_update,
                            p.roi.enabled,
                        ) = (0, 0, 0, 0, 0);
                    });
                    0
                }
            }
        }

        /// Whether frame buffer `a` has the sample depth of `b`, and the samples of `b` in whole
        /// mode info units lie inside `a` including its border. The frame sizes may differ: after
        /// a rejected frame, libaom still has the source of the previous size.
        #[inline]
        fn covers(&self, a: YvSlot, b: YvSlot) -> bool {
            self.yv_meta(a).zip(self.yv_meta(b)).is_some_and(|(a, b)| {
                i64::from(a.w) + i64::from(a.border) >= i64::from(b.w)
                    && i64::from(a.h) + i64::from(a.border) >= i64::from(b.h)
                    && a.y_non_null
                    && b.y_non_null
                    && (a.flags ^ b.flags) & YV12_FLAG_HIGHBITDEPTH == 0
            })
        }

        /// Whether `av1_is_integer_mv` stays inside the last source. It walks over the size of the
        /// current source. After a frame has grown, it reads on into the planes behind the luma of
        /// the last one, and libaom's output depends on these samples.
        #[inline]
        fn can_compare_last_source(&self) -> bool {
            let (last, cur) = (YvSlot::UnscaledLastSource, YvSlot::Source);
            self.yv_meta(last)
                .zip(self.yv_meta(cur))
                .is_some_and(|(l, c)| {
                    let [w, h, stride] = [c.w, c.h, l.stride].map(|v| i64::from(v.max(0)));
                    l.y_non_null
                        && c.y_non_null
                        && (l.flags ^ c.flags) & YV12_FLAG_HIGHBITDEPTH == 0
                        && (w < 8 || h < 8 || (h - 1) * stride + w <= l.y_room as i64)
                })
        }

        /// Number of segment ids that the current frame can take over from the previous one.
        /// After a change of the frame size the previous map may be smaller.
        #[inline]
        fn common_seg_len(&self) -> i64 {
            let last = self.rd(fld!(AV1_COMP, common.last_frame_seg_map));
            match (
                self.ref_info(RefSlot::Current),
                self.ref_info(RefSlot::Previous),
            ) {
                (Some(c), Some(p)) if p.seg_map == last.cast_const() && c.seg_map != p.seg_map => {
                    c.seg_map_len.min(p.seg_map_len)
                }
                _ => 0,
            }
        }

        /// Checks the integer arguments of a `raw_enc` op, and that the pointers of `self.cpi` it
        /// dereferences are set.
        #[inline]
        fn check_enc_args(&self, k: u8, a: i64, b: i64, c: i64, has_frame: bool) {
            let below = |v: i64, n: i64| (0..n).contains(&v);
            let cur = self.rd(fld!(AV1_COMP, common.cur_frame));
            let prev = self.rd(fld!(AV1_COMP, common.prev_frame));
            let (cf, src, fc) = (
                !cur.is_null(),
                !self.rd(fld!(AV1_COMP, source)).is_null(),
                !self.rd(fld!(AV1_COMP, common.fc)).is_null(),
            );
            let workers = i64::from(self.rd(fld!(AV1_COMP, mt_info.num_workers)).max(1));
            let depth = |s| {
                self.yv_meta(s)
                    .map(|m| m.flags & YV12_FLAG_HIGHBITDEPTH != 0)
            };
            let ok = match k {
                0 => below(c, 4) && (c != 3 || below(a, MAXQ as i64 + 1)),
                2 | 8 => cf && src && self.covers(YvSlot::Source, YvSlot::CurFrameBuf),
                3 => cf && below(b, workers + 1),
                4 | 33 | 126 => cf,
                5 => {
                    let hbd = Some(a != 0);
                    depth(YvSlot::Source) == hbd
                        && depth(YvSlot::CurFrameBuf) == hbd
                        && self.covers(YvSlot::CurFrameBuf, YvSlot::Source)
                }
                6 | 9 => cf && below(a, workers + 1),
                10 => {
                    let rows = self
                        .yv_meta(YvSlot::CurFrameBuf)
                        .map_or([0; 2], |m| m.crop_h);
                    below(a, i64::from(self.num_planes()))
                        && below(b, i64::from(rows[usize::from(a > 0)]) + 1)
                }
                12 => below(a, MAXQ as i64 + 1) && below(b, MAXQ as i64 + 1),
                14 => {
                    let info = self.rd(fld!(AV1_PRIMARY, level_params.level_info).nth(0));
                    below(a, SEQ_LEVELS as i64) && !info.is_null()
                }
                20 => fc,
                21 => below(a, MAXQ as i64 + 1),
                22 if a == 5 => !prev.is_null(),
                22 => cf,
                25 | 60 | 133 => self.is_layer(a),
                26 => src && a > 0 && b > 0,
                32 => below(a, BILINEAR as i64 + 1) && below(b, 16),
                37 => !self.rd(fld!(AV1_PRIMARY, twopass.stats_buf_ctx)).is_null(),
                38 => self.yv_meta(YvSlot::UnfilteredSource).is_some_and(|m| {
                    below(a, i64::from(m.h) / 8 + 1) && below(b, i64::from(m.w) / 8 + 1)
                }),
                39 => self.can_compare_last_source(),
                40 => self
                    .yv_meta(YvSlot::Source)
                    .is_some_and(|m| m.y_non_null && m.w > 1),
                41 => src,
                42 => below(a, self.common_seg_len() + 1),
                43 => {
                    fc && !self.rd(fld!(AV1_COMP, tile_data)).is_null()
                        && below(a, i64::from(self.rd(fld!(AV1_COMP, allocated_tiles))))
                }
                45 => cf && fc,
                46 => has_frame,
                47 => cf && below(a, REF_FRAMES as i64),
                53 => a >= 0,
                59 => has_frame && !self.rd(fld!(AV1_COMP, denoise_and_model)).is_null(),
                61 => !self.rd(fld!(AV1_COMP, film_grain_table)).is_null(),
                124 => a >= 0 && b >= 0,
                136 => below(a - 1, INTER_REFS_PER_FRAME as i64),
                138 => !self.rd(fld!(AV1_COMP, common.buffer_pool)).is_null(),
                _ => true,
            };
            assert!(ok, "raw_enc: arguments of op {k} are out of range");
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
            ox: Option<&AV1EncoderConfig>,
            msg: &'static ::core::ffi::CStr,
            fl: aom_enc_frame_flags_t,
        ) -> i64 {
            self.check_enc_args(k, a, b, c, sd.is_some());
            let (f_mt, f_st): (cdef_init_fb_row_t, cdef_init_fb_row_t) =
                (Some(av1_cdef_init_fb_row_mt), Some(av1_cdef_init_fb_row));
            let (cpi, ai, bi, ci, mp) = (self.cpi, a as i32, b as i32, c as i32, plain_msg(msg));
            let cm = cpi.at::<AV1_COMMON>(fld!(AV1_COMP, common));
            let mip = cpi.at::<CommonModeInfoParams>(fld!(AV1_COMP, common.mi_params));
            let xd = cpi.at::<MACROBLOCKD>(fld!(AV1_COMP, td.mb.e_mbd));
            let td = cpi.at::<ThreadData>(fld!(AV1_COMP, td));
            let mb = cpi.at::<MACROBLOCK>(fld!(AV1_COMP, td.mb));
            let ppi = self.rd(fld!(AV1_COMP, ppi));
            let seq = self.rd(fld!(AV1_COMP, common.seq_params));
            let err = self.rd(fld!(AV1_COMP, common.error));
            let (w, h) = (
                self.rd(fld!(AV1_COMP, common.width)),
                self.rd(fld!(AV1_COMP, common.height)),
            );
            let np = if self.rd(fld!(SequenceHeader, monochrome)) != 0 {
                1
            } else {
                MAX_MB_PLANE as i32
            };
            let fb = self.yv_slot_ptr(YvSlot::CurFrameBuf);
            let src = self.rd(fld!(AV1_COMP, source));
            let sd_p: *const YV12_BUFFER_CONFIG = sd.map_or(::core::ptr::null(), |s| s as *const _);
            let wk = self.rd(fld!(AV1_COMP, mt_info.workers));
            let lfs = cpi.at(fld!(AV1_COMP, mt_info.lf_row_sync));
            let cw = self.rd(fld!(AV1_COMP, mt_info.cdef_worker));
            let cs = cpi.at(fld!(AV1_COMP, mt_info.cdef_sync));
            let lrs = cpi.at(fld!(AV1_COMP, mt_info.lr_row_sync));
            let tfs = cpi.at(fld!(AV1_COMP, mt_info.tf_sync));
            let lrc = cpi
                .at(fld!(AV1_COMP, lr_ctxt))
                .cast::<::core::ffi::c_void>();
            let ac = cpi.at(fld!(AV1_COMP, common.above_contexts));
            let eq = cpi.at(fld!(AV1_COMP, enc_quant_dequant_params));
            let qp = cpi.at(fld!(AV1_COMP, common.quant_params));
            let fg = cpi.at(fld!(AV1_COMP, common.film_grain_params));
            let scb = cpi.at(fld!(AV1_COMP, td.shared_coeff_buf));
            let crb = cpi.at(fld!(AV1_COMP, td.mb.comp_rd_buffer));
            let obm = cpi.at(fld!(AV1_COMP, td.mb.obmc_buffer));
            let oxc = cpi.at::<AV1EncoderConfig>(fld!(AV1_COMP, oxcf));
            let rcp = cpi.at(fld!(AV1_COMP, rc));
            let seg = cpi.at(fld!(AV1_COMP, common.seg));
            let cfl = cpi.at(fld!(AV1_COMP, td.mb.e_mbd.cfl));
            let ne = cpi.at(fld!(AV1_COMP, noise_estimate));
            let fi = cpi.at(fld!(AV1_COMP, force_intpel_info));
            let rmp = cpi
                .at(fld!(AV1_COMP, common.ref_frame_map))
                .elem(if k == 47 { a as usize } else { 0 });
            let fpi = ppi.at(fld!(AV1_PRIMARY, twopass.firstpass_info));
            let tpl = ppi.at(fld!(AV1_PRIMARY, tpl_data));
            let tfi = ppi.at(fld!(AV1_PRIMARY, tf_info));
            let irms = ppi.at(fld!(AV1_PRIMARY, intra_row_mt_sync));
            let pcw = ppi.at(fld!(AV1_PRIMARY, p_mt_info.cdef_worker));
            let mbe = cpi.at(fld!(AV1_COMP, mbmi_ext_info));
            let ih = cpi.at(fld!(AV1_COMP, td.mb.intrabc_hash_info.intrabc_hash_table));
            let tfd = cpi.at(fld!(AV1_COMP, td.tf_data));
            let ttb = cpi.at(fld!(AV1_COMP, td.tpl_tmp_buffers));
            let gmd = cpi.at(fld!(AV1_COMP, td.gm_data));
            let fpd = cpi.at(fld!(AV1_COMP, firstpass_data));
            let tki = cpi.at(fld!(AV1_COMP, token_info));
            let (tgt, bd, sh) = (
                self.rd(fld!(AV1_COMP, rc.this_frame_target)),
                self.rd(fld!(SequenceHeader, bit_depth)),
                self.rd(fld!(AV1_COMP, oxcf.algo_cfg.sharpness)),
            );
            let (nl, dnl, fgt, dnm) = (
                self.rd(fld!(AV1_COMP, oxcf.noise_level)),
                self.rd(fld!(AV1_COMP, oxcf.enable_dnl_denoising)),
                self.rd(fld!(AV1_COMP, film_grain_table)),
                self.rd(fld!(AV1_COMP, denoise_and_model)),
            );
            let (la, opl, pyr, stg) = (
                self.rd(fld!(AV1_PRIMARY, lookahead)),
                self.rd(fld!(AV1_PRIMARY, output_pkt_list)),
                self.rd(fld!(AV1_COMP, alloc_pyramid)),
                self.rd(fld!(AV1_COMP, compressor_stage)),
            );
            let (cf, pf, rw, rh, tr, mc) = (
                self.rd(fld!(AV1_COMP, common.cur_frame)),
                self.rd(fld!(AV1_COMP, common.prev_frame)),
                self.rd(fld!(AV1_COMP, common.render_width)),
                self.rd(fld!(AV1_COMP, common.render_height)),
                self.rd(fld!(AV1_COMP, common.tiles.rows)),
                self.rd(fld!(AV1_COMP, common.mi_params.mi_cols)),
            );
            let (q0, q1, dc, dh, all_i, tun) = (
                self.rd(fld!(AV1_COMP, oxcf.q_cfg.qm_minlevel)),
                self.rd(fld!(AV1_COMP, oxcf.q_cfg.qm_maxlevel)),
                i32::from(self.rd(fld!(AV1_COMP, oxcf.q_cfg.enable_chroma_deltaq))),
                i32::from(self.rd(fld!(AV1_COMP, oxcf.q_cfg.enable_hdr_deltaq))),
                self.rd(fld!(AV1_COMP, oxcf.mode)) as i32 == ALLINTRA as i32,
                self.rd(fld!(AV1_COMP, oxcf.tune_cfg.tuning)),
            );
            let (lpf_p, dmp, hbd_tf, pst, cr_p, csc) = (
                self.rd(fld!(AV1_COMP, sf.lpf_sf.lpf_pick)),
                self.rd(fld!(AV1_COMP, sf.part_sf.default_min_partition_size)),
                self.rd(fld!(AV1_COMP, tf_ctx.is_highbitdepth)),
                self.rd(fld!(AV1_COMP, sf.part_sf.partition_search_type)),
                self.rd(fld!(AV1_COMP, cyclic_refresh)),
                self.rd(fld!(AV1_COMP, cdef_search_ctx)),
            );
            let (uf, uls, fr_v, lc_base) = (
                self.rd(fld!(AV1_COMP, unfiltered_source)),
                self.rd(fld!(AV1_COMP, unscaled_last_source)),
                self.rd(fld!(AV1_COMP, framerate)),
                self.rd(fld!(AV1_COMP, svc.layer_context)),
            );

            let lc_a = lc_base.wrapping_offset(a as isize);

            const CPI_2I: [unsafe extern "C-unwind" fn(*mut AV1_COMP, i32, i32); 4] = [
                av1_set_target_rate,
                av1_set_high_precision_mv,
                av1_rc_update_framerate,
                av1_set_variance_partition_thresholds,
            ];
            const F_CPI_I64: [unsafe extern "C-unwind" fn(*mut AV1_COMP, i64); 3] = [
                av1_first_pass,
                av1_noop_first_pass_frame,
                av1_update_layer_context_change_config,
            ];
            const F_YSSE: [unsafe extern "C-unwind" fn(
                *const YV12_BUFFER_CONFIG,
                *const YV12_BUFFER_CONFIG,
            ) -> i64; 2] = [aom_get_y_sse, aom_highbd_get_y_sse];
            const F_FPI: [unsafe extern "C-unwind" fn(*mut FIRSTPASS_INFO) -> u32; 2] = [
                av1_firstpass_info_move_cur_index,
                av1_firstpass_info_move_cur_index_and_pop,
            ];
            let c2i = CPI_2I[ci.clamp(0, 3) as usize];
            let (c2_a, c2_b) = if ci == 0 || ci == 2 { (w, h) } else { (ai, bi) };
            let f_ys = F_YSSE[usize::from(a != 0)];
            let f_fi = F_FPI[usize::from(a != 0)];
            let f_ci64 = F_CPI_I64[if k == 111 { 2 } else { usize::from(b != 0) }];
            let (f1, f2, f3, f4, f6m, f6s, f8, f9m, f9s, f10, f11, f12, f13, f14, f15, f16, f17) = (
                aom_yv12_copy_frame_c,
                av1_pick_filter_level,
                av1_loop_filter_frame_mt,
                av1_loop_restoration_save_boundary_lines,
                av1_cdef_frame_mt,
                av1_cdef_frame,
                av1_pick_filter_restoration,
                av1_loop_restoration_filter_frame_mt,
                av1_loop_restoration_filter_frame,
                aom_extend_frame_borders_plane_row_c,
                av1_rc_update_rate_correction_factors,
                av1_rc_regulate_q,
                av1_encodedframe_overshoot_cbr,
                av1_decoder_model_try_smooth_buf,
                av1_rc_compute_frame_size_bounds,
                av1_set_size_dependent_vars,
                av1_postencode_drop_cbr,
            );
            let (f20a, f21a, f21b, f26, f28, f32, f34, f36, f37, f38, f39, f41a, f41b) = (
                av1_default_coef_probs,
                av1_set_quantizer,
                av1_init_quantizer,
                realloc_and_scale_source,
                av1_setup_interp_filter_search_mask,
                av1_scale_references,
                av1_estimate_noise_level,
                aom_calc_psnr,
                is_fp_wavelet_energy_invalid,
                av1_haar_ac_sad_mxn_uint8_input,
                av1_is_integer_mv,
                aom_invalidate_pyramid,
                av1_invalidate_corner_list,
            );
            let (f43, f46, f47, f48, f49, f51, f52, f53, f55, f56, f59, f61) = (
                av1_reset_cdf_symbol_counters,
                av1_lookahead_push,
                assign_frame_buffer_p,
                aom_calc_highbd_psnr,
                av1_lookahead_pop,
                av1_rc_postencode_update,
                av1_update_level_info,
                av1_tpl_stats_ready,
                aom_codec_pkt_list_add,
                aom_denoise_and_model_alloc,
                aom_denoise_and_model_run,
                aom_film_grain_table_append,
            );
            let (d0, d1, d2, d3, d4, d5, d6, d7, d8, d9, d10, d11, d12, d13, d14, d15, d16) = (
                av1_row_mt_sync_mem_dealloc,
                av1_loop_filter_dealloc,
                av1_cdef_mt_dealloc,
                av1_loop_restoration_dealloc,
                av1_tf_mt_dealloc,
                dealloc_context_buffers_ext,
                av1_cyclic_refresh_free,
                release_obmc_buffers,
                av1_free_pc_tree_recursive,
                av1_hash_table_destroy,
                av1_free_pmc,
                tf_dealloc_data,
                tpl_dealloc_temp_buffers,
                gm_dealloc_data,
                av1_cdef_dealloc_data,
                av1_dealloc_mb_data,
                av1_dealloc_mb_wiener_var_pred_buf,
            );
            let (g0, g1, g2, g3, g4, g5, g6, g7, g8, g9, g10, g13, g14, g15) = (
                av1_free_firstpass_data,
                av1_free_cdef_buffers,
                aom_free_frame_buffer,
                free_token_info,
                av1_free_shared_coeff_buffer,
                av1_free_sms_tree,
                release_compound_type_rd_buffers,
                aom_denoise_and_model_free,
                aom_film_grain_table_free,
                av1_update_film_grain_parameters,
                alloc_compound_type_rd_buffers,
                av1_setup_shared_coeff_buffer,
                av1_setup_sms_tree,
                av1_alloc_pmc,
            );
            let (h0, h1, h2, h3, h4, h6, h7, h8, h9, h10, h11, h12, h13, h14) = (
                cfl_init,
                av1_rc_init,
                av1_firstpass_info_init,
                alloc_obmc_buffers,
                av1_select_sb_size,
                av1_tf_info_alloc,
                aom_internal_error,
                aom_set_error,
                av1_cyclic_refresh_alloc,
                av1_noise_estimate_init,
                alloc_frame_mvs,
                av1_free_above_context_buffers,
                av1_alloc_above_context_buffers,
                av1_alloc_restoration_buffers,
            );
            let (f_srp, f_grb, f_gsf, f_ext, f_gr) = (
                set_ref_ptrs,
                get_ref_frame_buf,
                get_ref_scale_factors,
                aom_extend_frame_borders_c,
                get_ref_frame,
            );
            if k == 58 {
                let sz = ::core::mem::size_of::<aom_film_grain_table_t>();
                self.wr(fld!(AV1_COMP, film_grain_table), aom_calloc(1, sz).cast());
                return 0;
            }
            let (lf_rf, dm_ok, hbd_f) = (
                LAST_FRAME as MV_REFERENCE_FRAME,
                DECODER_MODEL_OK as i32,
                YV12_FLAG_HIGHBITDEPTH,
            );

            let sbc_p = self.rd(fld!(AV1_PRIMARY, twopass.stats_buf_ctx));
            let tpf_p = self.rd(fld!(AV1_COMP, twopass_frame.this_frame));
            let (pcr_td, fpc_td, bp_p) = (
                self.rd(fld!(AV1_COMP, td.pc_root)),
                self.rd(fld!(AV1_COMP, td.firstpass_ctx)),
                self.rd(fld!(AV1_COMP, common.buffer_pool)),
            );
            let (fc_p, td_a, lfs_m) = (
                self.rd(fld!(AV1_COMP, common.fc)),
                self.rd(fld!(AV1_COMP, tile_data))
                    .wrapping_offset(a as isize),
                self.rd(fld!(AV1_COMP, common.last_frame_seg_map)),
            );
            let dm_p: *const DECODER_MODEL = if k == 14 {
                self.rd(fld!(AV1_PRIMARY, level_params.level_info).nth(0))
                    .at(fld!(AV1LevelInfo, decoder_models))
                    .elem(a as usize)
            } else {
                ::core::ptr::null()
            };
            let (seg_s, seg_d): (*const segmentation, *mut segmentation) = if a == 5 {
                (
                    pm::<RefCntBuffer, segmentation>(pf, fld!(RefCntBuffer, seg)),
                    seg,
                )
            } else {
                (
                    seg,
                    pm::<RefCntBuffer, segmentation>(cf, fld!(RefCntBuffer, seg)),
                )
            };
            let rf_i = ai as MV_REFERENCE_FRAME;

            use crate::av1::common::scale::setup_scale_factors_for_frame as f_ssf;

            use ::core::ptr::copy_nonoverlapping as cpy;
            use ::core::slice::from_raw_parts as sl;
            use CONVERT_TO_SHORTPTR as s16;
            let (bu, p8, f_haar, f_sub, f_srs) = (
                b as usize,
                pack_u8_pair,
                core::compute_haar_energy_per_mb,
                core::subtract_stats,
                setup_ref_scale_safe,
            );
            if k == 50 && tpf_p.is_null() {
                return 0;
            }
            if k == 104 {
                let q = self.rd(fld!(AV1_COMP, common.quant_params));
                let mut pls = self.rd(fld!(AV1_COMP, td.mb.e_mbd.plane));
                copy_plane_quant_safe(&mut pls[bu], bu, &q);
                self.wr(fld!(AV1_COMP, td.mb.e_mbd.plane), pls);
                return 0;
            }
            if k == 114 {
                let mut sf = self.rd(fld!(AV1_COMP, common.sf_identity));
                f_ssf(&mut sf, ai, bi, ai, bi);
                self.wr(fld!(AV1_COMP, common.sf_identity), sf);
                return 0;
            }
            let (yp_u, st_u, fl_u) = if k == 38 {
                let m = self.yv_meta(YvSlot::UnfilteredSource).unwrap();
                (m.y_ptr, m.stride, m.flags & hbd_f)
            } else {
                (::core::ptr::null_mut(), 0, 0)
            };
            let (yp_s, y16_s, is_h40) = if k == 40 {
                let m = self.yv_meta(YvSlot::Source).unwrap();
                (m.y_ptr, s16(m.y_ptr), m.flags & hbd_f != 0)
            } else {
                (::core::ptr::null_mut(), ::core::ptr::null_mut(), false)
            };
            let k = if k == 40 && is_h40 { 142 } else { k };

            let (sb, tf) = (sbc_p, tpf_p);
            let f_cz = check_pool_zero_safe;
            let mut out: i64 = if k == 14 { -1 } else { 0 };
            // SAFETY: `cpi`, `ppi`, and the pointers read or projected from them are valid per
            // `EncEnv::new`. `check_enc_args` has checked the integer arguments of op `k` and the
            // pointers it dereferences that may be null; `sd` and `ox` are live borrows.
            unsafe {
                match k {
                    0 => c2i(cpi, c2_a, c2_b),

                    2 => f2(src, cpi, lpf_p),
                    3 => f3(fb, cm, xd, 0, np, 0, wk, bi, lfs, ai),
                    4 => f4(fb, cm, ai),
                    5 => out = f_ys(src, fb),
                    6 if a > 1 => f6m(cm, xd, cw, wk, cs, ai, f_mt, bi),
                    6 => f6s(fb, cm, xd, f_st),

                    8 => f8(src, cpi),
                    9 if a > 1 => f9m(fb, cm, 0, wk, ai, lrs, lrc, 1),
                    9 => f9s(fb, cm, 0, lrc),
                    10 => f10(fb, ai, 0, bi),
                    11 => f11(cpi, ai, w, h),
                    12 => out = i64::from(f12(cpi, tgt, ai, bi, w, h)),

                    14 if (*dm_p).status as i32 == dm_ok => out = f14(cpi, bu, dm_p) as i64,

                    20 => f20a(&mut *fc_p, ai),
                    21 => f21a(cm, q0, q1, ai, dc, dh, all_i, tun),
                    22 => copy_seg_safe(&mut *seg_d, &*seg_s),
                    24 => _ = f_fi(fpi),
                    25 => out = i64::from((*lc_a).is_key_frame),
                    26 => (*cpi).source = f26(cpi, ai, bi),
                    28 => out = i64::from(f28(cpi)),
                    32 => f32(cpi, ai as InterpFilter, bi, ci),
                    33 => copy_seq_color_to_yv12(&mut *fb, &*seq, rw, rh),

                    35 => out = i64::from(rand() & 0xffff),

                    37 => out = i64::from(f37((*sb).total_stats) != 0),
                    38 => out = log1p(f_haar(f38(yp_u, st_u, fl_u, ai, bi), ci)).to_bits() as i64,
                    39 => out = i64::from(f39(src, uls, fi)),
                    40 => out = p8(*yp_s, *yp_s.add(1)),
                    142 => out = p8(*y16_s as u8, *y16_s.add(1) as u8),
                    41 => _ = (f41a((*src).y_pyramid), f41b((*src).corners)),
                    42 => cpy(lfs_m, (*cf).seg_map, a as usize),
                    43 => _ = (*fc_p = (*td_a).tctx, f43(&mut *fc_p)),
                    44 | 111 => f_ci64(cpi, a),
                    45 => (*cf).frame_context = *fc_p,
                    46 => out = i64::from(f46(la, sd_p, a, b, ci, pyr, fl)),
                    47 => f47(rmp, cf),

                    49 => _ = f49(la, ai, stg),
                    50 => _ = (*sb).total_left_stats.as_mut().map(|t| f_sub(t, &*tf)),
                    51 => f51(cpi, a as u64),
                    52 => f52(cpi, a as usize, b, c),
                    53 => out = i64::from(f53(tpl, ai)),

                    56 => (*cpi).denoise_and_model = f56(ai, bi, nl),
                    59 => out = i64::from(f59(dnm, sd_p, fg, dnl)),
                    60 => (*lc_a).rc.avg_frame_low_motion = bi,
                    61 => f61(fgt, a, b, fg),

                    103 => ((*mip).set_mb_mi).expect("non-null")(mip, w, h, dmp),
                    105 => (d6(cr_p), (*cpi).cyclic_refresh = ::core::ptr::null_mut()).1,
                    106 => g9(cpi, ox.unwrap()),
                    107 => g10(err, crb),
                    109 => {
                        _ = (g4(scb), g5(td), d10(fpc_td, np));
                        (*td).firstpass_ctx = ::core::ptr::null_mut();
                    }
                    110 => g13(seq, scb, err),
                    112 => out = i64::from(g14(cpi, td)),
                    113 => (*td).firstpass_ctx = g15(cpi, BLOCK_16X16, scb),
                    115 => h0(cfl, seq),
                    116 => h1(oxc, rcp),
                    117 => _ = h2(fpi, ::core::ptr::null_mut(), 0),
                    118 => h3(obm, err),
                    119 => out = i64::from(h4(oxc, w, h, bi) as i32),
                    120 => f21b(eq, qp, bd, sh),
                    121 => out = i64::from(!h6(tfi, cpi)),
                    122 => h7(err, ai as aom_codec_err_t, mp),
                    123 => h8(err, ai as aom_codec_err_t, mp),
                    124 => (*cpi).cyclic_refresh = h9(ai, bi),
                    125 => h10(ne, w, h),
                    126 => h11(cm, cf),
                    127 => _ = (h12(ac), out = i64::from(h13(ac, tr, mc, np))),
                    128 => h14(cm, b != 0),
                    131 => f_srp(cm, xd, lf_rf, lf_rf),

                    133 => reset_layer_ctx_safe(&mut *lc_a),
                    134 => _ = checked_alloc::<u8>(err, AllocKind::Malloc(usize::MAX), 2),
                    136 => {
                        _ = f_grb(cm, rf_i).as_mut().map(|u| {
                            let (s, v) = f_srs(&mut *f_gsf(cm, rf_i), b, w, h);
                            (out = i64::from(v), _ = s.then(|| f_ext(&raw mut u.buf, np)));
                        })
                    }

                    138 => f_cz(sl((*bp_p).frame_bufs, (*bp_p).num_frame_bufs as usize)),

                    _ => {}
                }
            }
            out
        }

        #[inline]
        fn enc_op(&mut self, k: u8, a: i64, b: i64, c: i64) -> i32 {
            self.raw_enc(k, a, b, c, None, None, c"", 0) as i32
        }

        #[inline]
        pub(super) fn call_enc(&mut self, op: EncCall<'_>) -> i32 {
            match op {
                EncCall::SetTargetRate => self.enc_op(0, 0, 0, 0),
                EncCall::SyncRdmult => {
                    let rdm = self.rd(fld!(AV1_COMP, rd.RDMULT));
                    self.wr(fld!(AV1_COMP, td.mb.rdmult), rdm);
                    0
                }
                EncCall::PickFilterLevel => self.enc_op(2, 0, 0, 0),
                EncCall::ApplyLpfMt => {
                    let (ol, nw) = self.with_cpi(|p| {
                        (
                            core::get_lpf_opt_level(p.sf),
                            p.mt_info.num_mod_workers[MOD_LPF as usize],
                        )
                    });
                    self.enc_op(3, i64::from(ol), i64::from(nw), 0)
                }
                EncCall::SaveLrBoundary(st) => self.enc_op(4, i64::from(st), 0, 0),
                EncCall::CdefSearch => {
                    self.cpi_void(0);
                    0
                }
                EncCall::CdefApply(nw, ext) => self.enc_op(6, i64::from(nw), i64::from(ext), 0),
                EncCall::SuperresPostEncode => {
                    self.cpi_void(1);
                    0
                }
                EncCall::PickLr => self.enc_op(8, 0, 0, 0),
                EncCall::ApplyLr(nw) => self.enc_op(9, i64::from(nw), 0, 0),
                EncCall::ExtendPlaneRow(pl) => {
                    let ch = self.yv_meta(YvSlot::CurFrameBuf).unwrap().crop_h[usize::from(pl > 0)];
                    self.enc_op(10, i64::from(pl), i64::from(ch), 0)
                }
                EncCall::UpdateRateCorr(st) => self.enc_op(11, i64::from(st), 0, 0),
                EncCall::RegulateQ(lo, hi) => self.enc_op(12, i64::from(lo), i64::from(hi), 0),
                EncCall::InitLevelInfo => {
                    self.cpi_void(2);
                    0
                }
                EncCall::TrySmoothBufUnderOver => {
                    let tl =
                        self.rd(fld!(AV1_PRIMARY, level_params.target_seq_level_idx).nth(0)) as i32;
                    let pfs = self.rd(fld!(AV1_COMP, rc.projected_frame_size));
                    if tl >= SEQ_LEVELS as i32 {
                        return 0;
                    }
                    let st = self.enc_op(14, i64::from(tl), i64::from(pfs), 0);
                    i32::from(
                        st == SMOOTHING_BUFFER_UNDERFLOW as i32
                            || st == SMOOTHING_BUFFER_OVERFLOW as i32,
                    )
                }
                EncCall::ScaleHighQ(qh) => self.with_cpi_ppi(|p| {
                    let bd = p.ppi.as_ref().unwrap().seq_params.bit_depth;
                    let qv = av1_convert_qindex_to_q(qh, bd)
                        * (p.rc.projected_frame_size as f64 / p.rc.max_frame_bandwidth as f64);
                    av1_find_qindex(qv, bd, p.rc.best_quality, p.rc.worst_quality)
                }),
                EncCall::SetSizeIndependentVarsRest => {
                    let sp = self.with_cpi(|p| {
                        for i in (LAST_FRAME as usize)..=(ALTREF_FRAME as usize) {
                            p.global_motion[i] = default_warp_params;
                        }
                        *p.speed
                    });
                    self.cpi_arg(0, sp);
                    self.cpi_void(34);
                    0
                }
                EncCall::SaveAllCtx => {
                    self.cpi_void(3);
                    0
                }
                EncCall::RestoreAllCtx => {
                    self.cpi_void(4);
                    0
                }
                EncCall::SetupFrameSizeAndPrev => {
                    self.cpi_void(5);
                    let pf = self.primary_ref_buf_safe();
                    self.wr(fld!(AV1_COMP, common.prev_frame), pf);
                    0
                }
                EncCall::SetupFrameSizeOnly => {
                    self.cpi_void(5);
                    0
                }
                EncCall::SetMvSearchParams => {
                    self.cpi_void(6);
                    0
                }
                EncCall::SetupQuantAndFrame(q, ds, ir) => {
                    let sp = self.rd(fld!(AV1_COMP, oxcf.speed));
                    self.enc_op(21, i64::from(q), 0, 0);
                    self.raw_cfg(20, 0, 0, None, c"");
                    self.cpi_arg(2, sp);
                    self.enc_op(0, i64::from(q), 0, 3);
                    if ds {
                        self.cpi_void(7);
                    } else if ir && self.primary_ref_buf_safe().is_null() {
                        let bq = self.rd(fld!(AV1_COMP, common.quant_params.base_qindex));
                        self.enc_op(20, i64::from(bq), 0, 0);
                        self.cpi_call(CpiCall::Common(3));
                    }
                    0
                }
                EncCall::ApplyMapsAndSeg(nr) => {
                    let aq = self.rd(fld!(AV1_COMP, oxcf.q_cfg.aq_mode)) as i32;
                    let roi_en = self.rd(fld!(AV1_COMP, roi.enabled)) != 0;
                    let psnr_tf = nr
                        && self.is_psnr_enabled()
                        && self.rd(fld!(AV1_COMP, sf.rt_sf.use_rtc_tf)) != 0;
                    if nr {
                        self.cpi_void(8);
                        if roi_en {
                            self.cpi_void(9);
                        } else if aq == CYCLIC_REFRESH_AQ as i32 {
                            self.cpi_void(10);
                        }
                    } else if aq == VARIANCE_AQ as i32 {
                        self.cpi_void(11);
                    } else if aq == COMPLEXITY_AQ as i32 {
                        self.cpi_void(12);
                    }
                    let (seg_en, seg_ud) = (
                        self.rd(fld!(AV1_COMP, common.seg.enabled)) != 0,
                        self.rd(fld!(AV1_COMP, common.seg.update_data)),
                    );
                    if seg_en {
                        if seg_ud != 0 {
                            self.with_cpi(|p| {
                                crate::av1::common::seg_common::calculate_segdata(p.seg)
                            });
                        } else if !self.rd(fld!(AV1_COMP, common.prev_frame)).is_null() {
                            self.enc_op(22, 5, 0, 0);
                        }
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
                    self.enc_op(22, 6, 0, 0);
                    if psnr_tf {
                        let cr = self.yv_meta(YvSlot::Source).unwrap();
                        let og = self.yv_meta(YvSlot::OrigSource).unwrap();

                        let hbd = i32::from(cr.flags & YV12_FLAG_HIGHBITDEPTH != 0);
                        let bp = self.rd(fld!(AV1_COMP, oxcf.border_in_pixels));
                        if yv12_needs_realloc(
                            og.alloc_sz,
                            og.cw,
                            og.ch,
                            og.sx,
                            og.sy,
                            og.flags,
                            cr.cw,
                            cr.ch,
                            cr.sx,
                            cr.sy,
                            cr.flags,
                        ) && self.yv_realloc(YvSlot::OrigSource, cr.cw, cr.ch, hbd, bp, true, 0)
                            != 0
                        {
                            self.raw_cfg(22, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_ORIG);
                        } else {
                            self.yv_pair(YvSlot::Source, YvSlot::OrigSource, YvPair::CopyCropped);
                        }
                    }
                    0
                }
                EncCall::PickHighPrecMv(q) => {
                    self.cpi_arg(3, q);
                    0
                }
                EncCall::EncodeFrame => {
                    self.cpi_void(13);
                    0
                }
                EncCall::UpdateMotionStat => {
                    let (us, tid, sl, nsl, ntl, avg, cz, mr, mc) = (
                        self.rd(fld!(AV1_PRIMARY, use_svc)) != 0,
                        self.rd(fld!(AV1_COMP, svc.temporal_layer_id)),
                        self.rd(fld!(AV1_COMP, svc.spatial_layer_id)),
                        self.rd(fld!(AV1_COMP, svc.number_spatial_layers)),
                        self.rd(fld!(AV1_COMP, svc.number_temporal_layers)),
                        self.rd(fld!(AV1_COMP, rc.avg_frame_low_motion)),
                        self.rd(fld!(AV1_COMP, rc.cnt_zeromv)),
                        self.rd(fld!(AV1_COMP, common.mi_params.mi_rows)),
                        self.rd(fld!(AV1_COMP, common.mi_params.mi_cols)),
                    );
                    if !us || (self.enc_op(25, i64::from(tid), 0, 0) == 0 && sl == nsl - 1) {
                        let na = core::update_motion_stat_avg(avg, cz, mr, mc);
                        self.wr(fld!(AV1_COMP, rc.avg_frame_low_motion), na);
                        if us && sl == nsl - 1 {
                            for i in 0..(nsl - 1) {
                                self.enc_op(60, i64::from(i * ntl + tid), i64::from(na), 0);
                            }
                        }
                    }
                    0
                }
                EncCall::AdjustGfRefreshQpRt => {
                    self.cpi_void(14);
                    0
                }
                EncCall::CacheScaledLastSource => {
                    if self.rd(fld!(AV1_COMP, common.current_frame.frame_number)) > 1
                        && self.rd(fld!(AV1_PRIMARY, use_svc)) == 0
                    {
                        let (ss, sl, u) = (
                            self.yv_meta(YvSlot::ScaledSource).unwrap(),
                            self.yv_meta(YvSlot::ScaledLastSource).unwrap(),
                            self.yv_meta(YvSlot::UnscaledSource).unwrap(),
                        );
                        let (w, h) = (
                            self.rd(fld!(AV1_COMP, common.width)),
                            self.rd(fld!(AV1_COMP, common.height)),
                        );
                        if ss.y_non_null
                            && sl.y_non_null
                            && ss.cw == sl.cw
                            && ss.ch == sl.ch
                            && (w != u.cw || h != u.ch)
                        {
                            self.yv_pair(
                                YvSlot::ScaledSource,
                                YvSlot::ScaledLastSource,
                                YvPair::CopyCropped,
                            );
                            self.wr(fld!(AV1_COMP, scaled_last_source_available), 1);
                        }
                    }
                    0
                }
                EncCall::SetupInterpMask => {
                    let m = self.enc_op(28, 0, 0, 0) as u16;
                    self.wr(
                        fld!(AV1_COMP, interp_search_flags.interp_filter_search_mask),
                        m,
                    );
                    0
                }
                EncCall::SuperresInRecodeAllowed => self.cpi_call(CpiCall::Query(0))[0],
                EncCall::DetermineScTools(q) => {
                    self.cpi_arg(4, q);
                    0
                }
                EncCall::EncodeFrameAndMvStats(dm, q) => {
                    self.cpi_void(13);
                    if dm && self.rd(fld!(AV1_COMP, mv_stats.valid)) != 0 {
                        self.with_cpi(|p| *p.mv_stats = zero_mv_stats());
                    }
                    if dm
                        && self.rd(fld!(AV1_COMP, sf.hl_sf.high_precision_mv_usage)) as i32
                            == LAST_MV_DATA as i32
                        && self.cpi_call(CpiCall::Query(1))[0] != 0
                    {
                        self.cpi_arg(5, q);
                    }
                    0
                }
                EncCall::FinalizeFrame => {
                    self.cpi_void(15);
                    self.wr(fld!(AV1_COMP, rc.coefficient_size), 0);
                    0
                }
                EncCall::CopySeqToCurBuf => self.enc_op(33, 0, 0, 0),
                EncCall::SetPostprocDefaults => {
                    self.cpi_call(CpiCall::Common(4));
                    0
                }
                EncCall::SetFilmGrainRand => {
                    let r = self.enc_op(35, 0, 0, 0) as u16;
                    let mono = self.rd(fld!(SequenceHeader, monochrome));
                    self.with_cpi(|p| core::set_grain_syn_params(p.film_grain_params, mono, r));
                    0
                }
                EncCall::RecordDuckyPsnr(sz) => {
                    let ps = self.calc_psnr(None);
                    let doh = self.rd(fld!(RefCntBuffer, display_order_hint)) as i32;
                    self.with_cpi(|p| {
                        let fr = &mut p.ducky_encode_info.frame_result;
                        (
                            fr.global_order_idx,
                            fr.rate,
                            fr.dist,
                            fr.psnr,
                            fr.q_index,
                            fr.rdmult,
                        ) = (
                            doh,
                            sz as i32 * 8,
                            ps.sse[0] as i64,
                            ps.psnr[0],
                            p.quant_params.base_qindex,
                            *p.rd_mult_base,
                        );
                    });
                    0
                }
                EncCall::HasSource => i32::from(!self.rd(fld!(AV1_COMP, source)).is_null()),
                EncCall::SetSframeGfUpdate => {
                    self.with_cpi_ppi_mut(|_, ppi| {
                        let g = &mut ppi.unwrap().gf_group;
                        let sz = g.size as usize;
                        assert!(sz < g.update_type.len(), "gf_group.size out of bounds");
                        g.update_type[sz] = GF_UPDATE as i32 as FRAME_UPDATE_TYPE;
                    });
                    0
                }
                EncCall::PrepareFrameToDataRate => {
                    let src = self.rd(fld!(AV1_COMP, source));
                    let ft = self.rd(fld!(AV1_COMP, common.current_frame.frame_type));
                    self.wr(fld!(AV1_COMP, td.mb.e_mbd.cur_buf), src);
                    self.wr(fld!(RefCntBuffer, frame_type), ft);
                    let want_haar = !self.is_one_pass_rt()
                        && self.rd(fld!(AV1_COMP, oxcf.q_cfg.deltaq_mode)) as i32
                            == DELTA_Q_PERCEPTUAL as i32;
                    if want_haar && self.enc_op(37, 0, 0, 0) != 0 {
                        let nmbs = if self.rd(fld!(AV1_COMP, oxcf.resize_cfg.resize_mode)) as i32
                            != RESIZE_NONE as i32
                        {
                            self.rd(fld!(AV1_COMP, initial_mbs))
                        } else {
                            self.rd(fld!(AV1_COMP, common.mi_params.MBs))
                        };
                        let uf = self.yv_meta(YvSlot::UnfilteredSource).unwrap();
                        let (nr, nc) = core::compute_haar_energy_grid(
                            uf.cw,
                            uf.ch,
                            self.rd(fld!(AV1_COMP, is_screen_content_type)),
                        );
                        let bits = self.raw_enc(
                            38,
                            i64::from(nr),
                            i64::from(nc),
                            i64::from(nmbs),
                            None,
                            None,
                            c"",
                            0,
                        );
                        self.wr(
                            fld!(AV1_COMP, twopass_frame.frame_avg_haar_energy),
                            f64::from_bits(bits as u64),
                        );
                    }
                    self.with_cpi_ppi(|p| {
                        let s = p.ppi.as_ref().unwrap().seq_params;
                        let ft = p.current_frame.frame_type as u32;
                        let io = ft == KEY_FRAME || ft == INTRA_ONLY_FRAME;
                        let er = p.features.error_resilient_mode;
                        let rm = !er
                            && s.order_hint_info.enable_ref_frame_mvs != 0
                            && s.order_hint_info.enable_order_hint != 0
                            && !io;
                        let wm = !er && !io && s.enable_warped_motion != 0;
                        p.features.allow_ref_frame_mvs =
                            p.features.allow_ref_frame_mvs && rm && p.tiles.large_scale == 0;
                        p.features.allow_warped_motion =
                            p.oxcf.motion_mode_cfg.allow_warped_motion && wm;
                    });
                    0
                }
                EncCall::FinishShowExisting(sz) => {
                    let sf = self.rd(fld!(AV1_COMP, common.show_frame)) != 0;
                    let ps = self.is_psnr_enabled();
                    let dk = self.rd(fld!(AV1_COMP, use_ducky_encode)) != 0;
                    self.enc_op(0, 0, 0, 0);
                    if sf {
                        let cf = self.rd(fld!(AV1_COMP, common.cur_frame));
                        self.wr(fld!(AV1_COMP, last_show_frame_buf), cf);
                    }
                    if ps {
                        let m = self.yv_meta(YvSlot::CurFrameBuf).unwrap();
                        self.enc_op(26, i64::from(m.cw), i64::from(m.ch), 0);
                    }
                    if dk {
                        self.call_enc(EncCall::RecordDuckyPsnr(sz));
                    }
                    0
                }
                EncCall::PreEncodeSetupAndDrop => {
                    let ft = self.rd(fld!(AV1_COMP, common.current_frame.frame_type)) as i32;
                    let (io, is_sf) = (
                        ft == KEY_FRAME as i32 || ft == INTRA_ONLY_FRAME as i32,
                        ft == S_FRAME as i32,
                    );
                    let ns = !self.is_stat_gen();
                    let no_st = self.has_no_stats();
                    self.wr(fld!(AV1_COMP, common.lf.mode_ref_delta_update), 0);
                    let mtu = self.rd(fld!(AV1_COMP, oxcf.tile_cfg.mtu));
                    let ntg = if mtu == 0 {
                        self.rd(fld!(AV1_COMP, oxcf.tile_cfg.num_tile_groups)) as i32
                    } else {
                        DEFAULT_MAX_NUM_TG
                    };
                    self.wr(fld!(AV1_COMP, num_tg), ntg);
                    let sc = self.rd(fld!(AV1_COMP, common.features.allow_screen_content_tools));
                    let nonrd = self.rd(fld!(AV1_COMP, sf.rt_sf.use_nonrd_pick_mode)) == 0;
                    let fimv = self.rd(fld!(SequenceHeader, force_integer_mv));
                    let force_int = if ns && sc && !io && nonrd {
                        if fimv == 2 {
                            self.can_compare_last_source() && self.enc_op(39, 0, 0, 0) != 0
                        } else {
                            fimv != 0
                        }
                    } else {
                        false
                    };
                    self.wr(
                        fld!(AV1_COMP, common.features.cur_frame_force_integer_mv),
                        force_int,
                    );
                    self.wr(
                        fld!(AV1_COMP, td.mb.e_mbd.cur_frame_force_integer_mv),
                        i32::from(force_int),
                    );
                    if io || is_sf {
                        self.cpi_call(CpiCall::Common(0));
                        if self.rd(fld!(AV1_COMP, common.seg.enabled)) != 0 {
                            self.wr(fld!(AV1_COMP, common.seg.update_map), 1);
                            self.wr(fld!(AV1_COMP, common.seg.update_data), 1);
                        }
                    }
                    let cbr =
                        no_st && self.rd(fld!(AV1_COMP, oxcf.rc_cfg.mode)) as u32 == AOM_CBR as u32;
                    if cbr {
                        let sl_zero = self.rd(fld!(AV1_COMP, svc.spatial_layer_id)) > 0
                            && self.rd(fld!(AV1_COMP, oxcf.rc_cfg.target_bandwidth)) == 0;
                        if sl_zero || self.cpi_call(CpiCall::DropFrame)[0] != 0 {
                            self.wr(fld!(AV1_COMP, is_dropped_frame), true);
                        }
                        if self.rd(fld!(AV1_COMP, is_dropped_frame)) {
                            self.cpi_void(5);
                            self.cpi_void(6);
                            self.cpi_void(16);
                            self.cpi_void(17);
                            self.with_cpi_ppi_mut(|p, ppi| {
                                let gi = *p.gf_frame_index as usize;
                                ppi.unwrap().gf_group.is_frame_dropped[gi] = true;
                            });
                            return 1;
                        }
                    }
                    let tun = self.rd(fld!(AV1_COMP, oxcf.tune_cfg.tuning)) as u32;
                    if tun == AOM_TUNE_SSIM as u32
                        || tun == AOM_TUNE_IQ as u32
                        || tun == AOM_TUNE_SSIMULACRA2 as u32
                    {
                        self.cpi_void(18);
                    }
                    let dq = self.rd(fld!(AV1_COMP, oxcf.q_cfg.deltaq_mode)) as i32;
                    if dq == DELTA_Q_PERCEPTUAL_AI as i32 && nonrd {
                        self.cpi_void(19);
                        self.cpi_void(20);
                    }
                    if dq == DELTA_Q_USER_RATING_BASED as i32 {
                        self.cpi_void(21);
                        self.cpi_void(22);
                    }
                    if self.rd(fld!(SequenceHeader, frame_id_numbers_present_flag)) != 0 {
                        let cur_fid = self.rd(fld!(AV1_COMP, common.current_frame_id));
                        let b2 = (cur_fid == -1).then(|| {
                            let v = self.enc_op(40, 0, 0, 0);
                            ((v & 0xff) as u8, ((v >> 8) & 0xff) as u8)
                        });
                        let nfid = core::compute_next_frame_id(
                            cur_fid,
                            self.rd(fld!(SequenceHeader, frame_id_length)),
                            self.rd(fld!(AV1_COMP, oxcf.kf_cfg.sframe_dist)),
                            b2,
                        );
                        self.wr(fld!(AV1_COMP, common.current_frame_id), nfid);
                    }
                    let cr = self.rd(fld!(AV1_COMP, oxcf.q_cfg.aq_mode)) as i32
                        == CYCLIC_REFRESH_AQ as i32;
                    let cr_cnt = if cr {
                        self.rd(fld!(CYCLIC_REFRESH, counter_encode_maxq_scene_change))
                    } else {
                        0
                    };
                    let rp = self.is_resize_pending();
                    self.update_cdf_disable_safe(io, rp, cr, cr_cnt);
                    if self.rd(fld!(AV1_COMP, oxcf.tool_cfg.enable_global_motion)) && !io {
                        self.enc_op(41, 0, 0, 0);
                    }
                    0
                }
                EncCall::FinishFrameToDataRate(tid) => {
                    let ft = self.rd(fld!(AV1_COMP, common.current_frame.frame_type)) as u32;
                    let io = ft == KEY_FRAME || ft == INTRA_ONLY_FRAME;
                    if self.rd(fld!(AV1_COMP, common.seg.enabled)) != 0
                        && self.rd(fld!(AV1_COMP, common.seg.update_map)) == 0
                        && !self.rd(fld!(AV1_COMP, common.last_frame_seg_map)).is_null()
                    {
                        self.enc_op(42, self.common_seg_len(), 0, 0);
                    }
                    let gi = self.rd(fld!(AV1_COMP, gf_frame_index)) as usize;
                    if self.rd(fld!(AV1_PRIMARY, gf_group.frame_parallel_level).nth(gi)) == 0 && !io
                    {
                        self.cpi_void(17);
                    }
                    if self.rd(fld!(AV1_COMP, common.show_frame)) != 0 {
                        let cf = self.rd(fld!(AV1_COMP, common.cur_frame));
                        self.wr(fld!(AV1_COMP, last_show_frame_buf), cf);
                    }
                    if self.rd(fld!(AV1_COMP, common.features.refresh_frame_context)) as i32
                        == REFRESH_FRAME_CONTEXT_BACKWARD as i32
                    {
                        self.enc_op(43, i64::from(tid), 0, 0);
                    }
                    if self.rd(fld!(AV1_COMP, common.tiles.large_scale)) == 0 {
                        self.enc_op(45, 0, 0, 0);
                    }
                    0
                }
                EncCall::SetFrameInputPtrs(fi) => {
                    self.wr(fld!(AV1_COMP, unscaled_source), fi.source);
                    self.wr(fld!(AV1_COMP, source), fi.source);
                    self.wr(fld!(AV1_COMP, unscaled_last_source), fi.last_source);
                    0
                }
                EncCall::SavePrevGopArfIfReady => {
                    let gi = self.rd(fld!(AV1_COMP, gf_frame_index));
                    if self.enc_op(53, i64::from(gi), 0, 0) == 0 {
                        return 0;
                    }
                    self.wr(fld!(AV1_PRIMARY, tpl_data.prev_gop_arf_disp_order), -1);
                    let ay = self.rd(fld!(AV1_COMP, sf.tpl_sf.use_y_only_rate_distortion));
                    let np = if self.rd(fld!(SequenceHeader, monochrome)) != 0 {
                        1
                    } else {
                        MAX_MB_PLANE as i32
                    };
                    let cnp = if ay != 0 { 1 } else { np };
                    let (dw, dh, hbd, bp) = (
                        self.rd(fld!(AV1_COMP, oxcf.frm_dim_cfg.width)),
                        self.rd(fld!(AV1_COMP, oxcf.frm_dim_cfg.height)),
                        self.rd(fld!(SequenceHeader, use_highbitdepth)) as i32,
                        self.rd(fld!(AV1_COMP, oxcf.border_in_pixels)),
                    );
                    let mut ok = true;
                    for (dst_slot, src_slot, err_msg) in [
                        (YvSlot::PrevGopArfSrc, YvSlot::Source, ERR_TPL_SRC),
                        (
                            YvSlot::PrevGopArfRecon,
                            YvSlot::TplRecPic(gi as usize),
                            ERR_TPL_REC,
                        ),
                    ] {
                        if self.yv_realloc(dst_slot, dw, dh, hbd, bp, false, ay) != 0 {
                            self.raw_cfg(22, AOM_CODEC_MEM_ERROR as i64, 0, None, err_msg);
                            return 0;
                        }
                        let dm = self.yv_meta(dst_slot).unwrap();
                        if let Some(sm) = self.yv_meta(src_slot) {
                            if sm.w == dm.w && sm.h == dm.h {
                                self.yv_pair(src_slot, dst_slot, YvPair::Copy(cnp));
                                continue;
                            }
                        }
                        ok = false;
                    }
                    if ok {
                        let doh =
                            self.rd(fld!(AV1_COMP, common.current_frame.display_order_hint)) as i64;
                        self.wr(fld!(AV1_PRIMARY, tpl_data.prev_gop_arf_disp_order), doh);
                    }
                    0
                }
                EncCall::RunFirstPass(d) => {
                    let fqp = self.rd(fld!(AV1_COMP, oxcf.q_cfg.use_fixed_qp_offsets)) != 0;
                    self.enc_op(44, d, i64::from(fqp), 0)
                }
                EncCall::ApplyDenoise(Live(sd), ts, te) => {
                    let bd = self.rd(fld!(SequenceHeader, bit_depth)) as i32;
                    if self.rd(fld!(AV1_COMP, oxcf.mode)) as i32 == ALLINTRA as i32 {
                        let ynl = self.y_noise_level(sd, bd);
                        self.wr(
                            fld!(AV1_COMP, oxcf.noise_level),
                            core::adjust_allintra_noise_level(ynl),
                        );
                    }
                    if self.rd(fld!(AV1_COMP, denoise_and_model)).is_null() {
                        let nbs = self.rd(fld!(AV1_COMP, oxcf.noise_block_size));
                        self.enc_op(56, i64::from(bd), i64::from(nbs), 0);
                        if self.rd(fld!(AV1_COMP, denoise_and_model)).is_null() {
                            self.raw_cfg(23, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_DNM);
                            return -1;
                        }
                    }
                    if self.rd(fld!(AV1_COMP, film_grain_table)).is_null() {
                        self.enc_op(58, 0, 0, 0);
                        if self.rd(fld!(AV1_COMP, film_grain_table)).is_null() {
                            self.raw_cfg(23, AOM_CODEC_MEM_ERROR as i64, 0, None, ERR_FGT);
                            return -1;
                        }
                    }
                    if self.raw_enc(59, 0, 0, 0, Some(sd), None, c"", 0) != 0
                        && self.rd(fld!(AV1_COMP, common.film_grain_params.apply_grain)) != 0
                    {
                        self.enc_op(61, ts, te, 0);
                    }
                    0
                }
                EncCall::LookaheadPush(Live(sd), ts, te, hbd, fl) => {
                    self.raw_enc(46, ts, te, i64::from(hbd), Some(sd), None, c"", fl) as i32
                }
                EncCall::AssignRefreshRefs(n) => {
                    let rff = self.rd(fld!(AV1_COMP, common.current_frame.refresh_frame_flags));
                    for rf in 0..n {
                        if (rff >> rf) & 1 == 1 {
                            self.enc_op(47, i64::from(rf), 0, 0);
                        }
                    }
                    0
                }
                EncCall::GeneratePsnrPacket => {
                    let ibd = self.rd(fld!(AV1_COMP, oxcf.input_cfg.input_bit_depth));
                    let bd = self.rd(fld!(AV1_COMP, td.mb.e_mbd.bd)) as u32;
                    let ps = self.calc_psnr(Some((bd, ibd)));
                    let sh = (self.yv_meta(YvSlot::Source).unwrap().flags & YV12_FLAG_HIGHBITDEPTH
                        != 0)
                        && ibd < bd;
                    let pkt = aom_codec_cx_pkt {
                        kind: AOM_CODEC_PSNR_PKT,
                        data: aom_codec_cx_pkt_data {
                            psnr: core::build_psnr_pkt(&ps, sh),
                        },
                    };
                    self.add_pkt(&pkt);
                    0
                }
                EncCall::LookaheadPop(fl) => self.enc_op(49, i64::from(fl), 0, 0),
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
                    self.enc_op(50, 0, 0, 0)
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
                    self.enc_op(51, fsz as i64, 0, 0)
                }
                EncCall::UpdateLevelInfo(fsz, ts, te) => self.enc_op(52, fsz as i64, ts, te),
                EncCall::TwopassPostencodeUpdate => {
                    self.cpi_void(23);
                    0
                }
                EncCall::UpdateFbAndRcCounts => {
                    let (ra, sf, sef, is_kf, rff, ftk, slot) = self.with_cpi(|p| {
                        let ft = p.current_frame.frame_type;
                        let io =
                            ft as i32 == KEY_FRAME as i32 || ft as i32 == INTRA_ONLY_FRAME as i32;
                        let sef = core::encode_show_existing_frame(
                            *p.show_existing_frame,
                            p.features.error_resilient_mode,
                            ft,
                        );
                        let ra = io
                            || p.features.error_resilient_mode
                            || p.ext_flags.use_primary_ref_none;
                        let sf = *p.show_frame != 0;
                        let slot = if ra {
                            let rf = if sf { GOLDEN_FRAME } else { ALTREF_FRAME } as usize;
                            p.remapped_ref_idx[rf - LAST_FRAME as usize]
                        } else {
                            -1
                        };
                        (
                            ra,
                            sf,
                            sef,
                            ft as i32 == KEY_FRAME as i32,
                            p.current_frame.refresh_frame_flags,
                            p.rc.frames_to_key,
                            slot,
                        )
                    });
                    let (rt, drop) = self.with_cpi_ppi(|p| {
                        let pp = p.ppi.as_ref().unwrap();
                        let ld = pp.gf_group.layer_depth[*p.gf_frame_index as usize];
                        let rt = match ld {
                            0 => 0usize,
                            1 => 1,
                            MAX_ARF_LAYERS | 7 => 4,
                            _ => 7,
                        };
                        let rf = &p.ext_flags.refresh_frame;
                        let dr = if pp.rtc_ref.set_ref_frame_config != 0 {
                            pp.rtc_ref.non_reference_frame != 0
                        } else if rf.update_pending {
                            !(rf.alt_ref_frame
                                || rf.alt2_ref_frame
                                || rf.bwd_ref_frame
                                || rf.golden_frame
                                || rf.last_frame)
                        } else {
                            false
                        };
                        (rt, !sf && dr)
                    });
                    if sf && ftk != 0 {
                        let pop = i64::from(
                            self.rd(fld!(AV1_PRIMARY, twopass.firstpass_info.past_stats_count))
                                > FIRSTPASS_INFO_STATS_PAST_MIN,
                        );
                        self.enc_op(24, pop, 0, 0);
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
                EncCall::SvcUpdateRefreshed => {
                    self.cpi_void(24);
                    self.cpi_void(25);
                    0
                }
                EncCall::SaveLayerContext => {
                    self.cpi_void(26);
                    0
                }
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
            let (prof, sp) = (
                self.rd(fld!(SequenceHeader, profile)),
                self.rd(fld!(SequenceHeader, still_picture)) as i32,
            );
            let sbc = self.rd(fld!(AV1_PRIMARY, twopass.stats_buf_ctx));
            let (f0, f1, f2, mtp, mtcp) = (
                av1_get_max_tiles_for_level,
                av1_get_max_bitrate_for_level,
                av1_get_min_cr_for_level,
                &raw mut mt,
                &raw mut mtc,
            );
            // SAFETY: `sbc` is checked non-null via `as_ref`; level query helpers are pure table lookups.
            let (br, mcr, ts) = unsafe {
                f0(lvl, mtp, mtcp);
                let d = sbc.as_ref().and_then(|s| s.total_stats.as_ref()).copied();
                (f1(lvl, tier, prof) as f64, f2(lvl, tier, sp) as f64, d)
            };
            (br, mt, mtc, mcr, ts.map(|s| s.duration))
        }

        #[inline]
        pub(super) fn sc_src_dims_and_fast(&self) -> (i32, i32, bool) {
            let m = self
                .yv_meta(YvSlot::UnfilteredSource)
                .expect("unfiltered_source is null");
            c_assert!(
                m.y_non_null,
                c"src != NULL",
                c"upstream/aom/av1/encoder/encoder.c",
                2061,
                c"estimate_screen_content"
            );
            (
                m.w,
                m.h,
                self.rd(fld!(
                    AV1_COMP,
                    sf.hl_sf.screen_detection_mode2_fast_detection
                )) != 0,
            )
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
            let (cpi, uf, bd) = (
                self.cpi,
                self.rd(fld!(AV1_COMP, unfiltered_source)),
                self.rd(fld!(SequenceHeader, bit_depth)) as i32,
            );
            let m = self.yv_meta(YvSlot::UnfilteredSource).unwrap();
            let (st, hbd) = (m.stride, m.flags & YV12_FLAG_HIGHBITDEPTH);
            assert!(
                r >= 0 && c >= 0 && st >= bw && r <= m.h - bh && c <= m.w - bw && m.y_non_null,
                "sc_eval_block: block outside the source"
            );
            let off = (r as isize) * (st as isize) + c as isize;
            let slen = (bh as usize - 1) * (st as usize) + bw as usize;
            let xd = cpi.at(fld!(AV1_COMP, td.mb.e_mbd)).cast_const().cast();
            let (f_cch, f_cc, f_pv, f_ct) = (
                av1_count_colors_highbd,
                av1_count_colors,
                av1_get_perpixel_variance,
                av1_count_colors_with_threshold,
            );
            let (z0, z1, cp, b16, py) = (
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
                cnt.as_mut_ptr(),
                BLOCK_16X16,
                AOM_PLANE_Y,
            );
            let op_sc = |mode: u8,
                         bs: *mut u8,
                         b: *mut buf_2d,
                         p: *const u8,
                         s: i32,
                         th: i32,
                         n: *mut i32|
             -> i32 {
                let mut r = 0;
                // SAFETY: `bs`, `p`, `b`, and `cnt` cover a valid 16x16 luma block per `EncEnv`.
                unsafe {
                    match mode {
                        0 if hbd != 0 => f_cch(bs, st, 16, 16, bd, z0, cp, n, z1),
                        0 => f_cc(bs, st, 16, 16, cp, n),
                        1 => r = f_pv(cpi, xd, b, b16, py, hbd) as i32,
                        _ => r = i32::from(f_ct(p, s, bh, bw, th, n)),
                    }
                }
                r
            };
            let bs = m.y_ptr.wrapping_offset(off);
            let mut buf = buf_2d {
                buf: bs,
                buf0: nl,
                width: 0,
                height: 0,
                stride: st,
            };
            if !aa {
                op_sc(0, bs, &raw mut buf, ::core::ptr::null(), 0, 0, &raw mut nc);
                let v = if nc > 1 && nc <= thresh {
                    op_sc(1, bs, &raw mut buf, ::core::ptr::null(), 0, 0, &raw mut nc)
                } else {
                    0
                };
                return (nc, true, v);
            }
            use ::core::slice::from_raw_parts as sl;
            use CONVERT_TO_SHORTPTR as s16;
            let (l8, l16) = (hbd == 0, hbd != 0);
            // SAFETY: `uf` luma plane covers `[r..r+16, c..c+16]` (`slen` samples) with stride `st`.
            let (src8, src16) =
                unsafe { (l8.then(|| sl(bs, slen)), l16.then(|| sl(s16(bs), slen))) };
            let (blk, bstr, bslice): (*const u8, i32, &[u8]) = if let Some(s8) = src8 {
                (s8.as_ptr(), st, s8)
            } else {
                core::downconvert_hbd_block_16x16(src16.unwrap(), st as usize, bd, &mut down);
                (down.as_ptr(), bw, &down[..])
            };
            let mut ut = op_sc(2, bs, &raw mut buf, blk, bstr, thresh, &raw mut nc) != 0;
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
                    ut = op_sc(
                        2,
                        bs,
                        &raw mut buf,
                        dil.as_ptr().cast(),
                        bw,
                        6,
                        &raw mut nc2,
                    ) != 0;
                }
                if ut {
                    op_sc(1, bs, &raw mut buf, ::core::ptr::null(), 0, 0, &raw mut nc)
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
            let [under, over, _] = self.cpi_call(CpiCall::FrameSizeBounds);
            (under, over)
        }

        #[inline]
        pub(super) fn get_cur_y_sse(&mut self) -> i64 {
            let hbd = self.rd(fld!(SequenceHeader, use_highbitdepth)) != 0;
            self.raw_enc(5, i64::from(hbd), 0, 0, None, None, c"", 0)
        }

        #[inline]
        pub(super) fn set_size_dependent_vars(&mut self) -> (i32, i32, i32) {
            let [q, bottom, top] = self.cpi_call(CpiCall::SizeDependentVars);
            (q, bottom, top)
        }

        #[inline]
        pub(super) fn cm_and_unscaled_dims(&self) -> (i32, i32, i32, i32) {
            let m = self
                .yv_meta(YvSlot::UnscaledSource)
                .expect("unscaled_source is null");
            (
                self.rd(fld!(AV1_COMP, common.width)),
                self.rd(fld!(AV1_COMP, common.height)),
                m.cw,
                m.ch,
            )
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
            let (w, h, bp, pyr, io, csz, cz_sz, slsa, tne, nsl, en_sr, fpl0, gm_done) = self
                .with_cpi_ppi(|p| {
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
                        *p.gm_search_done,
                    )
                });
            if !no_rec && loop_cnt > 0 && gm_done {
                if let Some(sm) = self.yv_meta(YvSlot::Source) {
                    if sm.cw != w || sm.ch != h {
                        self.wr(fld!(AV1_COMP, gm_info.search_done), false);
                    }
                }
            }
            let (cpi, do_cz) = (self.cpi, no_rec && (io || resize_p));
            let u_src = self.rd(fld!(AV1_COMP, unscaled_source));
            let u_last = self.rd(fld!(AV1_COMP, unscaled_last_source));
            let has_cz = !self.rd(fld!(AV1_COMP, consec_zero_mv)).is_null();
            if do_cz && has_cz && cz_sz < csz {
                self.wr(fld!(AV1_COMP, consec_zero_mv_alloc_size), 0);
                self.raw_alloc(12, 2, AllocKind::Malloc(csz as usize), 21);
                self.wr(fld!(AV1_COMP, consec_zero_mv_alloc_size), csz);
            }
            let need_zero_cz = do_cz && !(has_cz && cz_sz < csz);
            let cz_ptr = self.rd(fld!(AV1_COMP, consec_zero_mv));
            if do_cz {
                c_assert!(
                    !cz_ptr.is_null(),
                    c"cpi->consec_zero_mv != NULL",
                    c"upstream/aom/av1/encoder/encoder.c",
                    3084,
                    c"encode_without_recode"
                );
            }
            let mut flags = self.rd(fld!(AV1_COMP, ref_frame_flags));
            if no_rec && nsl == 1 {
                for (rf, fl, cnd) in [
                    (GOLDEN_FRAME, AOM_GOLD_FLAG as i32, !en_sr),
                    (ALTREF_FRAME, AOM_ALT_FLAG as i32, true),
                ] {
                    if cnd && flags & av1_ref_frame_flag_list[rf as usize] as i32 != 0 {
                        let ok = self
                            .yv_meta(YvSlot::RefFrame(rf as MV_REFERENCE_FRAME))
                            .is_some_and(|m| m.cw == w && m.ch == h);
                        if !ok {
                            flags ^= fl;
                        }
                    }
                }
                self.wr(fld!(AV1_COMP, ref_frame_flags), flags);
            }
            let cm = cpi.at::<AV1_COMMON>(fld!(AV1_COMP, common));
            let sc_src = cpi.at::<YV12_BUFFER_CONFIG>(fld!(AV1_COMP, scaled_source));
            let sc_last = cpi.at::<YV12_BUFFER_CONFIG>(fld!(AV1_COMP, scaled_last_source));
            let f_rs = av1_realloc_and_scale_if_required;
            assert!(!u_src.is_null() && (0..=BILINEAR as i32).contains(&(filt as i32)));
            assert!((0..16).contains(&phase), "scale_sources_and_refs: phase");
            let (ul, sl, nr) = (u_last, sc_last, no_rec);
            let do_last = !(nr && slsa != 0) && !ul.is_null();
            let cz_n = csz as usize;
            // SAFETY: `cpi`, `cm`, source/last buffers, and `cz_ptr` (when `need_zero_cz`) are valid.
            let (src_out, last_out) = unsafe {
                let s = f_rs(cm, u_src, sc_src, filt, phase, nr, false, bp, pyr);
                _ = need_zero_cz.then(|| memset(cz_ptr.cast(), 0, cz_n));
                let l = do_last.then(|| f_rs(cm, ul, sl, filt, phase, nr, false, bp, pyr));
                (s, l)
            };
            self.wr(fld!(AV1_COMP, source), src_out);
            if let Some(l) = last_out {
                self.wr(fld!(AV1_COMP, last_source), l);
            }
            if no_rec && slsa != 0 {
                self.wr(fld!(AV1_COMP, last_source), sc_last);
                self.wr(fld!(AV1_COMP, scaled_last_source_available), 0);
            }
            if no_rec && tne {
                self.cpi_void(35);
            }
            if fpl0 && !io {
                if !no_rec && loop_cnt > 0 {
                    self.cpi_void(17);
                }
                self.enc_op(
                    32,
                    i64::from(filt as i32),
                    i64::from(phase),
                    i64::from(no_rec),
                );
            }
        }

        #[inline]
        fn init_motion_estimation(&mut self) {
            let (w, h, fw, fh, bp) = (
                self.rd(fld!(AV1_COMP, common.width)),
                self.rd(fld!(AV1_COMP, common.height)),
                self.rd(fld!(AV1_COMP, oxcf.frm_dim_cfg.width)),
                self.rd(fld!(AV1_COMP, oxcf.frm_dim_cfg.height)),
                self.rd(fld!(AV1_COMP, oxcf.border_in_pixels)),
            );
            let y_s = aom_calc_y_stride((w + 7) & !7, bp);
            let fpf_s = self.yv_meta(YvSlot::CurFrameBuf).map_or(y_s, |m| m.stride);
            let scaled = self.rd(fld!(AV1_COMP, common.width))
                != self.rd(fld!(AV1_COMP, common.superres_upscaled_width));
            let la_s = self
                .yv_meta(YvSlot::UnscaledSource)
                .unwrap_or_else(|| self.yv_meta(YvSlot::LookaheadBuf).unwrap())
                .stride;
            let src_s = if fw != w || fh != h || scaled {
                y_s
            } else {
                la_s
            };
            if !self.with_cpi(|p| {
                core::should_update_motion_estimation(
                    &p.mv_search_params.search_site_cfg,
                    y_s,
                    src_s,
                    fpf_s,
                )
            }) {
                return;
            }
            self.with_cpi(|p| {
                let cfg = &mut p.mv_search_params.search_site_cfg;
                let (d0, d1, f_fpf) = (
                    DIAMOND as usize,
                    NUM_DISTINCT_SEARCH_METHODS as usize,
                    av1_init_motion_fpf,
                );
                let (ss0, ss1, ss2) = (
                    SS_CFG_SRC as usize,
                    SS_CFG_LOOKAHEAD as usize,
                    SS_CFG_FPF as usize,
                );
                let (n8, cd, fns) = (
                    NSTEP_8PT as usize,
                    CLAMPED_DIAMOND as usize,
                    av1_init_motion_compensation,
                );
                let lv: [i32; 8] = ::core::array::from_fn(|i| i32::from(i == n8 || i == cd));
                let (s0, s1, s2) = (ss0, ss1, ss2);
                assert_eq!((s0, s1, s2), (0, 1, 2));
                let [c0, c1, c2] = cfg;
                for i in d0..d1 {
                    let (f, v) = (fns[i].unwrap(), lv[i]);
                    let (p0, p1, p2) = (
                        &raw mut c0[i],
                        &raw mut c1[i],
                        (i == d0).then(|| &raw mut c2[d0]),
                    );
                    // SAFETY: `fns[i]` initializes `c0[i]` and `c1[i]`; on `d0`, `f_fpf` initializes `c2[d0]`.
                    unsafe { _ = (f(p0, y_s, v), f(p1, src_s, v), p2.map(|q| f_fpf(q, fpf_s))) };
                }
                let d = cfg[SS_CFG_FPF as usize][DIAMOND as usize];
                for i in (NSTEP as usize)..(NUM_DISTINCT_SEARCH_METHODS as usize) {
                    cfg[SS_CFG_FPF as usize][i] = d;
                }
            });
        }

        #[inline]
        pub(super) fn check_overshoot_cbr(&mut self, q: i32) -> Option<i32> {
            let [hit, q, _] = self.cpi_call(CpiCall::Overshoot(q));
            (hit != 0).then_some(q)
        }

        #[inline]
        pub(super) fn pack_bitstream(
            &mut self,
            dest: &mut [MaybeUninit<u8>],
            size: &mut usize,
            tid: &mut i32,
        ) -> i32 {
            self.cpi_call(CpiCall::Pack(dest, size, tid))[0]
        }

        #[inline]
        pub(super) fn postencode_drop_cbr(&mut self, size: &mut usize) -> bool {
            self.cpi_call(CpiCall::DropCbr(size))[0] != 0
        }

        #[inline]
        pub(super) fn superres_rdmult(&mut self) -> i64 {
            i64::from(self.cpi_call(CpiCall::SuperresRdmult)[0])
        }

        #[inline]
        pub(super) fn run_encode_strategy(
            &mut self,
            Live(cd): &mut Live<&mut AV1_COMP_DATA>,
        ) -> i32 {
            let use_svc = self.with_cpi_ppi(|p| *p.ppi.as_ref().unwrap().use_svc != 0);
            if use_svc {
                self.cpi_void(36);
            }
            self.enc_op(0, 1, 0, 1);
            self.cpi_call(CpiCall::Encode(cd))[0]
        }

        #[inline]
        pub(super) fn install_roi_map(&mut self, src: &[u8]) -> i32 {
            self.free_buf(OwnedBuf::RoiMap);
            assert_eq!(src.len(), self.mi_map_len(), "region of interest map size");
            let nm = aom_calloc(src.len(), 1) as *mut u8;
            self.wr(fld!(AV1_COMP, roi.roi_map), nm);
            if nm.is_null() {
                return AOM_CODEC_MEM_ERROR as i32;
            }
            self.mi_map(MiMap::Roi).copy_from_slice(src);
            AOM_CODEC_OK as i32
        }

        /// Number of mode info units of the frame.
        #[inline]
        fn mi_map_len(&self) -> usize {
            let rows = self.rd(fld!(AV1_COMP, common.mi_params.mi_rows));
            let cols = self.rd(fld!(AV1_COMP, common.mi_params.mi_cols));
            usize::try_from(rows)
                .expect("negative mi_rows")
                .checked_mul(usize::try_from(cols).expect("negative mi_cols"))
                .expect("MI dimension overflow")
        }

        /// A map with one byte per mode info unit.
        #[inline]
        fn mi_map(&mut self, which: MiMap) -> &mut [u8] {
            let len = self.mi_map_len();
            let map = match which {
                MiMap::Segments => self.rd(fld!(AV1_COMP, enc_seg.map)),
                MiMap::Active => self.rd(fld!(AV1_COMP, active_map.map)),
                MiMap::Roi => self.rd(fld!(AV1_COMP, roi.roi_map)),
            };
            assert!(!map.is_null(), "map is null");
            // SAFETY: the maps are allocated zeroed for the frame size in `mi_params` and belong
            // to `self.cpi`, which stays borrowed with the result.
            unsafe { ::core::slice::from_raw_parts_mut(map, len) }
        }

        #[inline]
        pub(super) fn with_active_map_buf<R>(&mut self, f: impl FnOnce(&mut [u8]) -> R) -> R {
            f(self.mi_map(MiMap::Active))
        }

        #[inline]
        pub(super) fn with_seg_map_buf<R>(&mut self, f: impl FnOnce(Option<&[u8]>) -> R) -> R {
            let enabled = self.rd(fld!(AV1_COMP, active_map.enabled)) != 0;
            f(enabled.then(|| &*self.mi_map(MiMap::Segments)))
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

        pub(super) fn init_ref_map_pair_safe(&mut self) -> [RefFrameMapPair; 8] {
            let is_kf = self.with_cpi_ppi(|p| {
                p.ppi.as_ref().unwrap().gf_group.update_type[*p.gf_frame_index as usize] as i32
                    == KF_UPDATE as i32
            });
            let entries = ::core::array::from_fn(|i| {
                let r = if is_kf {
                    None
                } else {
                    self.ref_info(RefSlot::Map(i))
                };
                r.map(|r| (r.addr, r.meta.0, r.meta.1, r.meta.2))
            });
            core::init_ref_map_pair(is_kf, entries)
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
            if !ok || self.rd(fld!(AV1_COMP, common.cur_frame)).is_null() {
                return -1;
            }
            *dest = self.rd(fld!(RefCntBuffer, buf));
            fill_preview_dims(dest, w, h, sx, sy);
            0
        }

        pub(super) fn is_stat_gen(&self) -> bool {
            core::is_stat_generation_stage(
                self.rd(fld!(AV1_COMP, oxcf.pass)),
                self.rd(fld!(AV1_COMP, compressor_stage)),
                self.rd(fld!(AV1_PRIMARY, lap_enabled)),
            )
        }

        pub(super) fn has_no_stats(&self) -> bool {
            core::has_no_stats_stage(
                self.rd(fld!(AV1_COMP, oxcf.pass)),
                self.rd(fld!(AV1_COMP, compressor_stage)),
                self.rd(fld!(AV1_PRIMARY, lap_enabled)),
                self.rd(fld!(AV1_COMP, oxcf.mode)),
            )
        }

        pub(super) fn is_one_pass_rt(&self) -> bool {
            core::is_one_pass_rt_params(
                self.has_no_stats(),
                self.rd(fld!(AV1_COMP, oxcf.gf_cfg.lag_in_frames)),
                self.rd(fld!(AV1_COMP, oxcf.mode)),
                self.rd(fld!(AV1_COMP, svc.number_spatial_layers)),
            )
        }

        pub(super) fn use_rtc_ref_one_layer(&self) -> bool {
            core::use_rtc_reference_structure_one_layer(
                self.is_one_pass_rt(),
                self.rd(fld!(AV1_PRIMARY, number_spatial_layers)),
                self.rd(fld!(AV1_PRIMARY, number_temporal_layers)),
                self.rd(fld!(AV1_PRIMARY, rtc_ref.set_ref_frame_config)),
            )
        }

        pub(super) fn is_psnr_enabled(&self) -> bool {
            core::is_psnr_calc_enabled(
                self.rd(fld!(AV1_PRIMARY, b_calculate_psnr)),
                self.is_stat_gen(),
                self.rd(fld!(AV1_COMP, common.show_frame)),
                self.rd(fld!(AV1_COMP, is_dropped_frame)),
            )
        }

        pub(super) fn is_stat_cons(&self) -> bool {
            core::is_stat_consumption_stage(
                self.rd(fld!(AV1_COMP, oxcf.pass)),
                self.rd(fld!(AV1_COMP, compressor_stage)),
                self.rd(fld!(AV1_PRIMARY, lap_enabled)),
                self.rd(fld!(AV1_COMP, oxcf.mode)),
            )
        }

        pub(super) fn is_kf_gf_arf(&self) -> bool {
            let ft = self.rd(fld!(AV1_COMP, common.current_frame.frame_type)) as u32;
            let gi = self.rd(fld!(AV1_COMP, gf_frame_index)) as usize;
            let ut = self.rd(fld!(AV1_PRIMARY, gf_group.update_type).nth(gi));
            core::frame_is_kf_gf_arf(ft == KEY_FRAME || ft == INTRA_ONLY_FRAME, ut)
        }

        pub(super) fn need_dv_costs(&self) -> bool {
            let ft = self.rd(fld!(AV1_COMP, common.current_frame.frame_type)) as u32;
            let ibc = (ft == KEY_FRAME || ft == INTRA_ONLY_FRAME)
                && self.rd(fld!(AV1_COMP, common.features.allow_screen_content_tools))
                && self.rd(fld!(AV1_COMP, common.features.allow_intrabc));
            core::need_dv_costs(
                self.rd(fld!(AV1_COMP, sf.rt_sf.use_nonrd_pick_mode)),
                self.rd(fld!(AV1_COMP, sf.rt_sf.rt_use_intrabc)),
                ibc,
                self.is_stat_gen(),
            )
        }

        pub(super) fn use_hash_me(&self) -> bool {
            let ft = self.rd(fld!(AV1_COMP, common.current_frame.frame_type)) as u32;
            core::use_hash_me(
                self.rd(fld!(AV1_COMP, common.features.allow_screen_content_tools)),
                self.rd(fld!(AV1_COMP, common.features.allow_intrabc)),
                ft == KEY_FRAME || ft == INTRA_ONLY_FRAME,
            )
        }

        pub(super) fn is_resize_pending(&self) -> bool {
            core::is_frame_resize_pending(
                self.rd(fld!(AV1_COMP, common.width)),
                self.rd(fld!(AV1_COMP, common.height)),
                &self.rd(fld!(AV1_COMP, resize_pending_params)),
            )
        }

        pub(super) fn is_one_pass_rt_lag(&self) -> bool {
            core::is_one_pass_rt_lag_params(
                self.rd(fld!(AV1_COMP, oxcf.pass)),
                self.rd(fld!(AV1_COMP, oxcf.gf_cfg.lag_in_frames)),
                self.rd(fld!(AV1_COMP, oxcf.mode)),
            )
        }

        pub(super) fn get_last_show(&mut self, frame: &mut YV12_BUFFER_CONFIG) -> i32 {
            let skip = self.rd(fld!(AV1_COMP, oxcf.algo_cfg.skip_postproc_filtering));
            match self.ref_info(RefSlot::LastShown) {
                Some(r) if !skip => *frame = r.buf,
                _ => return -1,
            }
            0
        }

        pub(super) fn apply_flags(&mut self, flags: aom_enc_frame_flags_t) {
            self.with_cpi_ppi_mut(|p, ppi| {
                core::apply_encoding_flags(
                    flags,
                    &p.oxcf.tool_cfg,
                    &p.oxcf.kf_cfg,
                    ppi.unwrap().rtc_ref,
                    p.ext_flags,
                );
            });
        }

        pub(super) fn roi_len(&self, r: u32, c: u32, non_null: bool) -> Option<usize> {
            let (mr, mc) = (
                self.rd(fld!(AV1_COMP, common.mi_params.mi_rows)),
                self.rd(fld!(AV1_COMP, common.mi_params.mi_cols)),
            );
            roi_slice_len(r, c, mr, mc).filter(|_| non_null)
        }

        pub(super) fn map_len(&self, r: i32, c: i32, non_null: bool) -> Option<usize> {
            let (mr, mc) = (
                self.rd(fld!(AV1_COMP, common.mi_params.mb_rows)),
                self.rd(fld!(AV1_COMP, common.mi_params.mb_cols)),
            );
            map_slice_len(r, c, mr, mc).filter(|_| non_null)
        }

        // SAFETY: caller guarantees that `sd` describes live planes with the geometry of the
        // reference buffer, writable unless `is_set`, that do not overlap that buffer.
        pub(super) unsafe fn copy_ref_enc(
            &mut self,
            idx: i32,
            sd: &mut YV12_BUFFER_CONFIG,
            is_set: bool,
        ) -> i32 {
            let np = self.num_planes();
            let cm = self.cpi.at(fld!(AV1_COMP, common));
            match get_ref_frame(cm, idx).as_mut() {
                Some(rb) if is_set => aom_yv12_copy_frame_c(sd, rb, np),
                Some(rb) => aom_yv12_copy_frame_c(rb, sd, np),
                None => return -1,
            }
            0
        }

        #[allow(clippy::too_many_arguments)]
        pub(super) fn fpmt_setup_refs(
            &mut self,
            first_pairs: &mut [RefFrameMapPair; 8],
            calc_pairs: Option<&mut [RefFrameMapPair; 8]>,
            ofn: i32,
            gi: i32,
            is_intnl: bool,
            set_avail: bool,
            used_map: &mut i32,
        ) -> i32 {
            let cpi = self.cpi;
            let cm = cpi.at::<AV1_COMMON>(fld!(AV1_COMP, common));
            let rmi = cpi.at(fld!(AV1_COMP, common.remapped_ref_idx)).elem(0);
            assert!(
                (0..MAX_STATIC_GF_GROUP_LENGTH as i32).contains(&gi),
                "GF group index"
            );
            let fp_p = first_pairs.as_mut_ptr();
            let cp = calc_pairs.map_or(fp_p, |p| p.as_mut_ptr());
            let (w, h, ns, rff, pool) = (
                self.rd(fld!(AV1_COMP, common.width)),
                self.rd(fld!(AV1_COMP, common.height)),
                !self.has_no_stats(),
                self.rd(fld!(AV1_COMP, ref_frame_flags)),
                self.rd(fld!(AV1_COMP, common.buffer_pool)),
            );
            let mut srb = self.rd(fld!(AV1_COMP, scaled_ref_buf));
            let (f_idx, f_grf, f_grb) = (
                av1_calc_refresh_idx_for_intnl_arf,
                av1_get_ref_frames,
                get_ref_frame_buf,
            );
            let (mut bufs, mut dims) = (
                [::core::ptr::null_mut::<RefCntBuffer>(); 7],
                [(0i32, 0i32); 7],
            );
            let rfs = [1i8, 2, 3, 4, 5, 6, 7];
            // SAFETY: `cpi`, `cm`, `cp`, `first_pairs`, and `pool` are valid per `EncEnv`.
            let (idx_o, nfb, fbs) = unsafe {
                let ix = is_intnl.then(|| f_idx(cpi, cp, gi));
                f_grf(fp_p, ofn, cpi, gi, 1, rmi);
                bufs = rfs.map(|rf| f_grb(cm, rf));
                dims = bufs.map(|b| b.as_ref().map_or((0, 0), |v| yv12_crop_wh(&v.buf)));
                (ix, (*pool).num_frame_bufs as i32, (*pool).frame_bufs)
            };
            if let Some(idx) = idx_o {
                self.wr(fld!(AV1_COMP, ref_refresh_index), idx);
                if set_avail {
                    self.wr(fld!(AV1_COMP, refresh_idx_available), true);
                }
            }
            for rf in (LAST_FRAME as i32)..=(ALTREF_FRAME as i32) {
                let slot = (rf - 1) as usize;
                if rff & av1_ref_frame_flag_list[rf as usize] as i32 != 0 {
                    let buf = bufs[slot];
                    if buf.is_null() {
                        srb[slot] = ::core::ptr::null_mut();
                        continue;
                    }
                    let (rw, rh) = dims[slot];
                    assert_enc_cond(
                        rw == w && rh == h,
                        c"ref->y_crop_width == cm->width && ref->y_crop_height == cm->height",
                        c"upstream/aom/av1/encoder/encoder.c",
                        5549,
                        c"scale_references_fpmt",
                    );
                    srb[slot] = buf;
                    for i in 0..nfb {
                        if fbs.wrapping_offset(i as isize) == buf {
                            *used_map |= 1 << i;
                        }
                    }
                } else if ns {
                    srb[slot] = ::core::ptr::null_mut();
                }
            }
            self.wr(fld!(AV1_COMP, scaled_ref_buf), srb);
            self.rd(fld!(AV1_COMP, ref_refresh_index))
        }

        pub(super) fn remove_compressor_safe(self) {
            let (c, np, not_stat) = (self.cpi, self.num_planes(), !self.is_stat_gen());
            let ppi = self.rd(fld!(AV1_COMP, ppi));
            let cm = c.at(fld!(AV1_COMP, common));
            let err = self.rd(fld!(AV1_COMP, common.error));
            let cond = self.rd(fld!(AV1_COMP, mt_info.enc_row_mt.cond_));
            let nw = self.rd(fld!(AV1_COMP, mt_info.num_workers));
            let dnm = self.rd(fld!(AV1_COMP, denoise_and_model));
            let fgt = self.rd(fld!(AV1_COMP, film_grain_table));
            let use_svc = self.rd(fld!(AV1_PRIMARY, use_svc)) != 0;
            let rg_dq = self.rd(fld!(AV1_COMP, oxcf.enable_rate_guide_deltaq)) != 0;
            let prep_re = self.rd(fld!(AV1_COMP, prep_rate_estimates));
            let ext_rd = self.rd(fld!(AV1_COMP, ext_rate_distribution));
            let rusi = self.rd(fld!(AV1_COMP, pick_lr_ctxt.rusi));
            let csc = self.rd(fld!(AV1_COMP, cdef_search_ctx));
            let cr = self.rd(fld!(AV1_COMP, cyclic_refresh));
            let fp_ctx = self.rd(fld!(AV1_COMP, td.firstpass_ctx));
            let pc_root = self.rd(fld!(AV1_COMP, td.pc_root));
            let tf_hbd = self.rd(fld!(AV1_COMP, tf_ctx.is_highbitdepth));
            let part = self.rd(fld!(AV1_COMP, sf.part_sf.partition_search_type));
            let pcw = ppi.at(fld!(AV1_PRIMARY, p_mt_info.cdef_worker));
            let irms = ppi.at(fld!(AV1_PRIMARY, intra_row_mt_sync));
            let mutexes = [
                self.rd(fld!(AV1_COMP, mt_info.enc_row_mt.mutex_)),
                self.rd(fld!(AV1_COMP, mt_info.gm_sync.mutex_)),
                self.rd(fld!(AV1_COMP, mt_info.tpl_row_mt.mutex_)),
                self.rd(fld!(AV1_COMP, mt_info.pack_bs_sync.mutex_)),
            ];
            let td = c.at(fld!(AV1_COMP, td));
            // SAFETY: `self` is consumed and `cpi` is exclusively owned per `EncEnv::new`, so no one
            // uses it or its buffers afterwards. Every pointer below is a field of `cpi` or `ppi`
            // that is null or owns its allocation, and each is released once.
            unsafe {
                if !err.is_null() {
                    fill_err_detail(&mut (*err).detail);
                    aom_free(err.cast());
                }
                for m in mutexes {
                    if !m.is_null() {
                        sync_op(SyncOp::MutexDestroy(m));
                        aom_free(m.cast());
                    }
                }
                if !cond.is_null() {
                    sync_op(SyncOp::CondDestroy(cond));
                    aom_free(cond.cast());
                }
                av1_row_mt_mem_dealloc(c);
                if nw > 1 {
                    av1_row_mt_sync_mem_dealloc(irms);
                    av1_loop_filter_dealloc(c.at(fld!(AV1_COMP, mt_info.lf_row_sync)));
                    av1_cdef_mt_dealloc(c.at(fld!(AV1_COMP, mt_info.cdef_sync)));
                    av1_loop_restoration_dealloc(c.at(fld!(AV1_COMP, mt_info.lr_row_sync)));
                    av1_tf_mt_dealloc(c.at(fld!(AV1_COMP, mt_info.tf_sync)));
                }
                dealloc_context_buffers_ext(c.at(fld!(AV1_COMP, mbmi_ext_info)));
                av1_cyclic_refresh_free(cr);
                release_obmc_buffers(c.at(fld!(AV1_COMP, td.mb.obmc_buffer)));
                av1_hash_table_destroy(
                    c.at(fld!(AV1_COMP, td.mb.intrabc_hash_info.intrabc_hash_table)),
                );
                tpl_dealloc_temp_buffers(c.at(fld!(AV1_COMP, td.tpl_tmp_buffers)));
                gm_dealloc_data(c.at(fld!(AV1_COMP, td.gm_data)));
                av1_cdef_dealloc_data(csc);
                av1_dealloc_mb_wiener_var_pred_buf(td);
                av1_free_pmc(fp_ctx, np);
                tf_dealloc_data(c.at(fld!(AV1_COMP, td.tf_data)), tf_hbd);
                av1_dealloc_mb_data(c.at(fld!(AV1_COMP, td.mb)), np);
                av1_free_pc_tree_recursive(pc_root, np, 0, 0, part);
                av1_free_txb_buf(c);
                av1_free_context_buffers(cm);
                av1_free_restoration_buffers(cm);
                av1_free_firstpass_data(c.at(fld!(AV1_COMP, firstpass_data)));
                if not_stat {
                    av1_free_cdef_buffers(cm, pcw, c.at(fld!(AV1_COMP, mt_info.cdef_sync)));
                }
                for p in &rusi[..np as usize] {
                    aom_free(p.cast());
                }
                for fb in owned_frame_buffers(c) {
                    aom_free_frame_buffer(fb);
                }
                free_token_info(c.at(fld!(AV1_COMP, token_info)));
                av1_free_shared_coeff_buffer(c.at(fld!(AV1_COMP, td.shared_coeff_buf)));
                av1_free_sms_tree(td);
                release_compound_type_rd_buffers(c.at(fld!(AV1_COMP, td.mb.comp_rd_buffer)));
                if !dnm.is_null() {
                    aom_denoise_and_model_free(dnm);
                }
                if !fgt.is_null() {
                    aom_film_grain_table_free(fgt);
                    aom_free(fgt.cast());
                }
                if use_svc {
                    av1_free_svc_cyclic_refresh(c);
                }
                if rg_dq {
                    aom_free(prep_re.cast());
                    aom_free(ext_rd.cast());
                }
                for slot in owned_heap_slots(c) {
                    aom_free(slot.replace(::core::ptr::null_mut()));
                }
                av1_remove_common(cm);
                aom_free(c.cast());
            }
        }

        pub(super) fn new_framerate(&mut self, framerate: f64) {
            self.wr(
                fld!(AV1_COMP, framerate),
                core::normalize_framerate(framerate),
            );
            self.enc_op(0, 0, 0, 2);
        }

        #[inline]
        fn run_err_scope<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
            let err = self.rd(fld!(AV1_COMP, common.error));
            // SAFETY: `self.cpi` is exclusively owned with valid `common.error`.
            unsafe { err_scope(err, || f(self)) }
        }

        fn primary_ref_buf_safe(&mut self) -> *mut RefCntBuffer {
            self.with_cpi(|p| {
                let pf = p.features.primary_ref_frame;
                if pf == PRIMARY_REF_NONE {
                    return ::core::ptr::null_mut();
                }
                let rf = i32::from((pf + 1) as MV_REFERENCE_FRAME);
                let idx = if rf >= LAST_FRAME as i32 && rf <= EXTREF_FRAME as i32 {
                    p.remapped_ref_idx[(rf - LAST_FRAME as i32) as usize]
                } else {
                    INVALID_IDX
                };
                if idx != INVALID_IDX {
                    p.ref_frame_map[idx as usize]
                } else {
                    ::core::ptr::null_mut()
                }
            })
        }

        pub(super) fn init_compressor_or_cleanup(
            mut self,
            oxcf: &AV1EncoderConfig,
            stage: COMPRESSOR_STAGE,
            lap_lag: i32,
        ) -> *mut AV1_COMP {
            if self
                .run_err_scope(|e| core::create_compressor_inner(e, oxcf, stage, lap_lag))
                .is_some()
            {
                self.cpi
            } else {
                self.remove_compressor_safe();
                ::core::ptr::null_mut()
            }
        }

        pub(super) fn get_compressed_data(&mut self, cd: &mut Live<&mut AV1_COMP_DATA>) -> i32 {
            self.run_err_scope(|e| core::get_compressed_data_inner(e, cd))
                .unwrap_or_else(|| self.rd(fld!(aom_internal_error_info, error_code)) as i32)
        }
    }

    /// Safe calls with bad arguments must panic instead of reaching a pointer or an array.
    #[cfg(test)]
    mod rule_a_tests {
        use super::*;

        fn zeroed<T>() -> Box<T> {
            // SAFETY: only used with C structs that are valid when zeroed.
            unsafe { Box::<T>::new_zeroed().assume_init() }
        }

        fn with_env(f: impl FnOnce(&mut EncEnv<'_>)) {
            let (mut cpi, mut ppi) = (zeroed::<AV1_COMP>(), zeroed::<AV1_PRIMARY>());
            let (mut seq, mut cur) = (zeroed::<SequenceHeader>(), zeroed::<RefCntBuffer>());
            let mut tpl = zeroed::<TplDepFrame>();
            ppi.tpl_data.tpl_frame = tpl.as_mut();
            cpi.ppi = ppi.as_mut();
            cpi.common.seq_params = seq.as_mut();
            cpi.common.cur_frame = cur.as_mut();
            // SAFETY: all structs outlive the environment and are used through it only.
            f(&mut unsafe { EncEnv::new(cpi.as_mut()) });
        }

        #[test]
        fn integer_arguments_never_become_addresses() {
            with_env(|e| {
                _ = e.raw_cfg(32, 0x1000, 0, None, c"");
                _ = e.enc_op(137, 0x1000, 0, 0);
            });
        }

        #[test]
        #[should_panic(expected = "arguments of op 21 are out of range")]
        fn raw_enc_rejects_a_quantizer_index_past_the_tables() {
            with_env(|e| _ = e.enc_op(21, MAXQ as i64 + 1, 0, 0));
        }

        #[test]
        #[should_panic(expected = "arguments of op 39 are out of range")]
        fn a_last_frame_is_compared_up_to_the_end_of_its_allocation() {
            with_env(|e| {
                let (mut cur, mut last) = (
                    zeroed::<YV12_BUFFER_CONFIG>(),
                    zeroed::<YV12_BUFFER_CONFIG>(),
                );
                // A frame of 8x16 follows one of 8x8, whose allocation ends after 16 rows.
                let mut luma = [0_u8; 128];
                let (buf, size) = (luma.as_mut_ptr(), luma.len());
                for (f, h) in [(&mut cur, 16), (&mut last, 8)] {
                    (f.buffer_alloc, f.buffer_alloc_sz) = (buf, size);
                    f.c2rust_unnamed_4.c2rust_unnamed.y_buffer = f.buffer_alloc;
                    f.c2rust_unnamed_3.c2rust_unnamed.y_stride = 8;
                    f.c2rust_unnamed.c2rust_unnamed.y_width = 8;
                    f.c2rust_unnamed_0.c2rust_unnamed.y_height = h;
                }
                e.wr(fld!(AV1_COMP, source), cur.as_mut());
                e.wr(fld!(AV1_COMP, unscaled_last_source), last.as_mut());
                assert!(!e.covers(YvSlot::UnscaledLastSource, YvSlot::Source));
                assert!(e.can_compare_last_source());
                _ = e.enc_op(39, 0, 0, 0);
                last.buffer_alloc_sz -= 1;
                e.wr(fld!(AV1_COMP, unscaled_last_source), last.as_mut());
                assert!(!e.can_compare_last_source());
                _ = e.enc_op(39, 0, 0, 0);
            });
        }

        #[test]
        #[should_panic(expected = "arguments of op 42 are out of range")]
        fn a_smaller_previous_segment_map_limits_the_copy() {
            with_env(|e| {
                let (mut a, mut b) = ([0_u8; 16], [0_u8; 4]);
                let mut prev = zeroed::<RefCntBuffer>();
                (prev.mi_rows, prev.mi_cols, prev.seg_map) = (2, 2, b.as_mut_ptr());
                e.wr(fld!(RefCntBuffer, mi_rows), 4);
                e.wr(fld!(RefCntBuffer, mi_cols), 4);
                e.wr(fld!(RefCntBuffer, seg_map), a.as_mut_ptr());
                e.wr(fld!(AV1_COMP, common.last_frame_seg_map), prev.seg_map);
                e.wr(fld!(AV1_COMP, common.prev_frame), prev.as_mut());
                assert_eq!(e.common_seg_len(), 4);
                _ = e.enc_op(42, 16, 0, 0);
            });
        }

        #[test]
        #[should_panic(expected = "TPL frame index")]
        fn yv_meta_rejects_a_tpl_frame_past_the_statistics() {
            with_env(|e| _ = e.yv_meta(YvSlot::TplRecPic(1_000_000)));
        }

        #[test]
        fn yv_realloc_allocates_only_buffers_of_the_encoder() {
            with_env(|e| {
                let slot = YvSlot::ScaledSource;
                assert_eq!(e.yv_realloc(slot, 16, 16, 0, 32, true, 0), 0);
                let m = e.yv_meta(slot).unwrap();
                assert_eq!((m.w, m.h), (16, 16));
                // SAFETY: the slot is the frame allocated above.
                unsafe { aom_free_frame_buffer(e.yv_slot_ptr(slot)) };
            });
        }

        #[test]
        fn copy_ref_enc_reports_a_missing_reference() {
            with_env(|e| {
                let mut sd = zeroed::<YV12_BUFFER_CONFIG>();
                // SAFETY: `sd` describes an empty frame, and there is no reference to copy.
                assert_eq!(unsafe { e.copy_ref_enc(0, &mut sd, true) }, -1);
            });
        }
    }
}

#[inline]
fn zero_mv_stats() -> MV_STATS {
    MV_STATS {
        high_prec: 0,
        q: 0,
        order: 0,
        inter_count: 0,
        intra_count: 0,
        default_mvs: 0,
        mv_joint_count: [0; 4],
        last_bit_zero: 0,
        last_bit_nonzero: 0,
        total_mv_rate: 0,
        hp_total_mv_rate: 0,
        lp_total_mv_rate: 0,
        horz_text: 0,
        vert_text: 0,
        diag_text: 0,
        valid: 0,
    }
}

#[inline]
fn mi_free_ptrs(m: &mut CommonModeInfoParams) -> [*mut ::core::ffi::c_void; 3] {
    let ps = [
        m.mi_alloc.cast(),
        m.mi_grid_base.cast(),
        m.tx_type_map.cast(),
    ];
    clear_mi_params_fields(m);
    ps
}

#[inline]
fn set_mb_mi_bsize(m: &mut CommonModeInfoParams, w: i32, h: i32, b: BLOCK_SIZE) {
    m.mi_alloc_bsize = b;
    core::set_mb_mi(m, w, h);
}

#[inline]
fn ref_flags_safe(sf: &SPEED_FEATURES, rt: i32, addrs: &[usize; 7], ext: i32) -> i32 {
    core::get_ref_frame_flags(rt != 0, sf.rt_sf.use_nonrd_altref_frame, addrs, ext)
}

#[inline]
fn mi_ext_off(m: &CommonModeInfoParams, e: &MBMIExtFrameBufferInfo, r: i32, c: i32) -> isize {
    core::get_mi_ext_idx(r, c, m.mi_alloc_bsize, e.stride) as isize
}

#[inline]
#[allow(clippy::too_many_arguments)]
pub(crate) fn set_pix_edge_safe(
    x: &mut MACROBLOCK,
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
    (x.pix_to_bottom_edge, x.pix_to_right_edge) =
        core::compute_pixels_to_frame_edge(bw, bh, mc, mr, mcs, mrs, fw, fh, pad);
}

use env_boundary::{CfgCall, CmRef, EncCall, EncEnv, EncParts, Live, PpiCall, PpiEnv};

#[inline]
fn mi_clear_sizes(m: &CommonModeInfoParams) -> (usize, usize, usize) {
    let rows = m
        .mi_rows
        .checked_add((1 << (7 - 2)) - 1)
        .map(|v| v & !((1 << (7 - 2)) - 1))
        .and_then(|v| usize::try_from(v).ok())
        .expect("mi_clear_sizes overflow");
    let n = usize::try_from(m.mi_stride)
        .expect("negative mi_stride")
        .checked_mul(rows)
        .expect("mi_clear_sizes overflow");
    (
        usize::try_from(m.mi_alloc_size)
            .expect("negative mi_alloc_size")
            .checked_mul(::core::mem::size_of::<MB_MODE_INFO>())
            .expect("mi_alloc_size overflow"),
        n.checked_mul(::core::mem::size_of::<*mut MB_MODE_INFO>())
            .expect("mi_grid overflow"),
        n.checked_mul(::core::mem::size_of::<TX_TYPE>())
            .expect("tx_type_map overflow"),
    )
}

#[inline]
fn map_slice_len(rows: i32, cols: i32, exp_r: i32, exp_c: i32) -> Option<usize> {
    if rows < 0 || cols < 0 || rows != exp_r || cols != exp_c {
        return None;
    }
    usize::try_from(rows)
        .ok()?
        .checked_mul(usize::try_from(cols).ok()?)
}

#[inline]
fn roi_slice_len(rows: u32, cols: u32, exp_r: i32, exp_c: i32) -> Option<usize> {
    if exp_r < 0 || exp_c < 0 || exp_r as u32 != rows || exp_c as u32 != cols {
        return None;
    }
    usize::try_from(rows)
        .ok()?
        .checked_mul(usize::try_from(cols).ok()?)
}

#[inline]
fn plane_buf_len(rows: i32, cols: i32, stride: i32) -> Option<(usize, usize, usize, usize)> {
    if rows <= 0 || cols <= 0 || stride < 0 {
        return None;
    }
    let (r, c, s) = (rows as usize, cols as usize, stride as usize);
    let len = (r - 1).checked_mul(s)?.checked_add(c)?;
    Some((r, c, s, len))
}

#[inline]
pub(crate) fn encode_show_existing_frame_safe(
    show_existing: i32,
    err_resilient: bool,
    frame_type: FRAME_TYPE,
) -> bool {
    core::encode_show_existing_frame(show_existing, err_resilient, frame_type)
}

#[inline]
pub(crate) fn resize_scaled_safe(up_w: i32, up_h: i32, ren_w: i32, ren_h: i32) -> bool {
    core::resize_scaled(up_w, up_h, ren_w, ren_h)
}

#[inline]
pub(crate) fn warped_num_proj_safe(aw: bool, mi: &MB_MODE_INFO) -> i32 {
    let ib = crate::av1::common::blockd::mbmi_is_inter(mi);
    let sr = crate::av1::common::blockd::mbmi_has_second_ref(mi);
    let mv = is_motion_variation_allowed_bsize(mi.bsize) != 0;
    i32::from(core::warped_motion_update_num_proj_ref(
        aw,
        ib,
        mi.skip_mode(),
        mv,
        sr,
    ))
}

#[inline]
fn mi_clear_ptrs(m: &CommonModeInfoParams) -> [(*mut ::core::ffi::c_void, usize); 3] {
    let (a, b, c) = mi_clear_sizes(m);
    [
        (m.mi_alloc.cast(), a),
        (m.mi_grid_base.cast(), b),
        (m.tx_type_map.cast(), c),
    ]
}

#[inline]
fn ppi_set_svc_seq(p: &mut AV1_PRIMARY) {
    core::set_svc_seq_params(
        &mut p.seq_params,
        p.number_spatial_layers,
        p.number_temporal_layers,
    );
}

#[inline]
fn sync_sc_feats(f: &mut FeatureFlags, cf: &FeatureFlags) {
    (f.allow_screen_content_tools, f.allow_intrabc) =
        (cf.allow_screen_content_tools, cf.allow_intrabc);
}

#[inline]
fn write_use_ref_safe(out: &mut i32, flags: i32) -> i32 {
    core::validate_use_as_reference(flags).map_or(-1, |v| {
        *out = v;
        0
    })
}

#[inline]
fn pick_cost_list(s: &MV_SPEED_FEATURES, cl: *mut i32) -> *mut i32 {
    if core::use_fullpel_cost_list(s.subpel_search_method, s.use_fullpel_costlist) {
        cl
    } else {
        ::core::ptr::null_mut()
    }
}

// ---- Boundary shims: MI callbacks, public predicates, lifecycle, and frame entry points ----

// SAFETY: `m` must be a valid, non-null pointer to an initialized `CommonModeInfoParams`.
#[inline]
unsafe extern "C-unwind" fn enc_free_mi(m: *mut CommonModeInfoParams) {
    for p in mi_free_ptrs(&mut *m) {
        aom_free(p);
    }
}

// SAFETY: `m` must be a valid, non-null pointer to an initialized `CommonModeInfoParams`.
#[inline]
unsafe extern "C-unwind" fn enc_set_mb_mi(
    m: *mut CommonModeInfoParams,
    w: i32,
    h: i32,
    min_p: BLOCK_SIZE,
) {
    set_mb_mi_bsize(&mut *m, w, h, min_p);
}

// SAFETY: `m` must be a valid, non-null pointer to an initialized `CommonModeInfoParams`.
#[inline]
unsafe extern "C-unwind" fn stat_stage_set_mb_mi(
    m: *mut CommonModeInfoParams,
    w: i32,
    h: i32,
    _: BLOCK_SIZE,
) {
    set_mb_mi_bsize(&mut *m, w, h, BLOCK_16X16);
}

// SAFETY: `m` must point to a valid `CommonModeInfoParams` with allocated MI/grid/tx buffers.
#[inline]
unsafe extern "C-unwind" fn enc_setup_mi(m: *mut CommonModeInfoParams) {
    let _ = mi_clear_ptrs(&*m).map(|(p, n)| memset(p, 0, n));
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
    out.cast::<[RefFrameMapPair; 8]>()
        .write(EncEnv::new(cpi).init_ref_map_pair_safe());
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn frame_is_kf_gf_arf(cpi: *const AV1_COMP) -> i32 {
    i32::from(EncEnv::new(cpi.cast_mut()).is_kf_gf_arf())
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_ref_frame_yv12_buf(
    cm: *const AV1_COMMON,
    rf: MV_REFERENCE_FRAME,
) -> *const YV12_BUFFER_CONFIG {
    get_ref_frame_buf(cm, rf)
        .as_ref()
        .map_or(::core::ptr::null(), |b| &raw const b.buf)
}

#[inline]
fn assert_buf_non_null(non_null: bool) {
    assert_enc_cond(
        non_null,
        c"buf != NULL",
        c"upstream/aom/av1/encoder/encoder.h",
        4088,
        c"alloc_frame_mvs",
    );
}

// SAFETY: `cm` and `buf` must be valid, non-null pointers to initialized `AV1_COMMON` and `RefCntBuffer`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn alloc_frame_mvs(
    cm: *mut AV1_COMMON,
    buf: *mut RefCntBuffer,
) {
    assert_buf_non_null(!buf.is_null());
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
    i32::from(EncEnv::new(cpi.cast_mut()).is_stat_gen())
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
    i32::from(EncEnv::new(cpi.cast_mut()).is_stat_cons())
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn has_no_stats_stage(cpi: *const AV1_COMP) -> i32 {
    i32::from(EncEnv::new(cpi.cast_mut()).has_no_stats())
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_one_pass_rt_params(cpi: *const AV1_COMP) -> i32 {
    i32::from(EncEnv::new(cpi.cast_mut()).is_one_pass_rt())
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn use_rtc_reference_structure_one_layer(
    cpi: *const AV1_COMP,
) -> i32 {
    i32::from(EncEnv::new(cpi.cast_mut()).use_rtc_ref_one_layer())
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
    CmRef::new(cm).encode_show_existing()
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_psnr_calc_enabled(cpi: *const AV1_COMP) -> i32 {
    i32::from(EncEnv::new(cpi.cast_mut()).is_psnr_enabled())
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_frame_resize_pending(cpi: *const AV1_COMP) -> i32 {
    i32::from(EncEnv::new(cpi.cast_mut()).is_resize_pending())
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_loopfilter_used(cm: *const AV1_COMMON) -> i32 {
    CmRef::new(cm).is_loopfilter_used()
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON` with valid `seq_params`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_cdef_used(cm: *const AV1_COMMON) -> i32 {
    CmRef::new(cm).is_cdef_used()
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON` with valid `seq_params`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_restoration_used(cm: *const AV1_COMMON) -> i32 {
    CmRef::new(cm).is_restoration_used()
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

#[inline]
fn pp_defaults(l: &mut loopfilter, c: &mut CdefInfo, r: &mut [RestorationInfo; 3]) {
    core::set_postproc_filter_default_params(l, c, r);
}

// SAFETY: `cm` must be a valid, non-null pointer whose filter subfields (`lf`, `cdef_info`, `rst_info`) are exclusively accessible.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_postproc_filter_default_params(cm: *mut AV1_COMMON) {
    pp_defaults(&mut (*cm).lf, &mut (*cm).cdef_info, &mut (*cm).rst_info);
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

#[inline]
fn set_roi_safe(
    e: &mut EncEnv<'_>,
    m: Option<&[u8]>,
    r: u32,
    c: u32,
    p: (&[i32; 8], &[i32; 8], &[i32; 8], &[i32; 8]),
) -> i32 {
    core::set_roi_map(e, m, r, c, p.0, p.1, p.2, p.3)
}

#[inline]
fn dilate_lens(
    r: i32,
    c: i32,
    ss: i32,
    ds: i32,
) -> Option<(usize, usize, usize, usize, usize, usize)> {
    let ((r, c, s1, l1), (_, _, s2, l2)) = (plane_buf_len(r, c, ss)?, plane_buf_len(r, c, ds)?);
    Some((r, c, s1, l1, s2, l2))
}

#[inline]
fn gf_prune_ok(g: &GF_GROUP, sel: i32, pr: i32, idx: i32) -> i32 {
    i32::from(core::is_frame_eligible_for_ref_pruning(
        g.update_type[idx as usize],
        sel,
        pr,
    ))
}

// SAFETY: `cpi`, `dq`, `dlf`, `sk`, `rf` (8 `i32`s each), and optional `map` (`rows*cols` when dimensions match `mi_rows*mi_cols`) must be valid.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_set_roi_map(
    cpi: *mut AV1_COMP,
    map: *mut u8,
    r: u32,
    c: u32,
    dq: *mut i32,
    dlf: *mut i32,
    sk: *mut i32,
    rf: *mut i32,
) -> i32 {
    use ::core::slice::from_raw_parts as sl;
    let mut e = EncEnv::new(cpi);
    let m = e.roi_len(r, c, !map.is_null()).map(|k| sl(map, k));
    let p = (&*dq.cast(), &*dlf.cast(), &*sk.cast(), &*rf.cast());
    set_roi_safe(&mut e, m, r, c, p)
}

// SAFETY: `cpi` and optional `new_map` (`rows*cols` bytes when dimensions match `mb_rows*mb_cols`) must be valid.
pub unsafe extern "C-unwind" fn av1_set_active_map(
    cpi: *mut AV1_COMP,
    nm: *mut u8,
    r: i32,
    c: i32,
) -> i32 {
    use ::core::slice::from_raw_parts as sl;
    let mut e = EncEnv::new(cpi);
    let m = e.map_len(r, c, !nm.is_null()).map(|k| sl(nm, k));
    core::set_active_map(&mut e, m, r, c)
}

// SAFETY: `cpi` and optional `new_map` (`rows*cols` writable bytes when dimensions match `mb_rows*mb_cols`) must be valid.
pub unsafe extern "C-unwind" fn av1_get_active_map(
    cpi: *mut AV1_COMP,
    nm: *mut u8,
    r: i32,
    c: i32,
) -> i32 {
    use ::core::slice::from_raw_parts_mut as sm;
    let mut e = EncEnv::new(cpi);
    let o = e.map_len(r, c, !nm.is_null()).map(|k| sm(nm.cast(), k));
    core::get_active_map(&mut e, o, r, c)
}

fn init_enc_safe(usage: u32, end_usage: aom_rc_mode) {
    let ai = usage == AOM_USAGE_ALL_INTRA;
    av1_rtcd();
    aom_dsp_rtcd();
    aom_scale_rtcd();
    av1_init_intra_predictors();
    if !ai {
        av1_init_wedge_masks();
    }
    if !ai || end_usage as u32 != AOM_Q as u32 {
        av1_rc_init_minq_luts();
    }
}

// SAFETY: initializes process-global RTCD dispatch tables and lookup tables; called once per encoder init.
pub unsafe extern "C-unwind" fn av1_initialize_enc(usage: u32, end_usage: aom_rc_mode) {
    init_enc_safe(usage, end_usage);
    av1_init_me_luts();
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
pub unsafe extern "C-unwind" fn av1_new_framerate(cpi: *mut AV1_COMP, framerate: f64) {
    EncEnv::new(cpi).new_framerate(framerate);
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON` with valid `seq_params`.
pub unsafe extern "C-unwind" fn av1_get_compression_ratio(cm: *const AV1_COMMON, sz: usize) -> f64 {
    CmRef::new(cm).compression_ratio(sz)
}

// SAFETY: `cpi` must be a valid, non-null `AV1_COMP` with valid `ppi` and `seq_params`.
pub unsafe extern "C-unwind" fn av1_update_frame_size(cpi: *mut AV1_COMP) {
    core::update_frame_size(&mut EncEnv::new(cpi));
}

// SAFETY: `ppi` must be a valid, non-null pointer to an initialized `AV1_PRIMARY`.
pub unsafe extern "C-unwind" fn av1_set_svc_seq_params(ppi: *mut AV1_PRIMARY) {
    ppi_set_svc_seq(&mut *ppi);
}

// SAFETY: `ppi`, `oxcf`, and optional `changed` must be valid.
pub unsafe extern "C-unwind" fn av1_change_config_seq(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
    changed: *mut bool,
) {
    core::change_config_seq(&mut PpiEnv::new(ppi), &*oxcf, changed.as_mut());
}

// SAFETY: `cpi` and `oxcf` must be valid with an active `jump::scope` on `cpi->common.error`.
pub unsafe extern "C-unwind" fn av1_change_config(
    cpi: *mut AV1_COMP,
    oxcf: *const AV1EncoderConfig,
    changed: bool,
) {
    core::change_config(&mut EncEnv::new(cpi), &*oxcf, changed);
}

#[inline]
fn dangling_or_cast(p: *mut u8) -> *mut MaybeUninit<u8> {
    if p.is_null() {
        ::core::ptr::NonNull::dangling().as_ptr()
    } else {
        p.cast()
    }
}

// SAFETY: `err` must point to a valid, exclusively accessible `aom_internal_error_info`.
#[inline]
unsafe fn err_scope<R>(err: *mut aom_internal_error_info, f: impl FnOnce() -> R) -> Option<R> {
    let r = crate::jump::scope((&raw mut (*err).jmp).cast(), || ((*err).setjmp = 1, f()).1);
    ((*err).setjmp = 0, r).1
}

const SZ_PRI: usize = ::core::mem::size_of::<AV1_PRIMARY>();
const SZ_CMP: usize = ::core::mem::size_of::<AV1_COMP>();
const SZ_ERR: usize = ::core::mem::size_of::<aom_internal_error_info>();

#[inline]
fn init_cpi_hdr(
    c: &mut AV1_COMP,
    ppi: *mut AV1_PRIMARY,
    seq: *mut SequenceHeader,
    pool: *mut BufferPool,
    err: *mut aom_internal_error_info,
) {
    (
        c.ppi,
        c.common.seq_params,
        c.common.buffer_pool,
        c.common.error,
    ) = (ppi, seq, pool, err);
}

// SAFETY: `oxcf` and optional `pkt_list_head` must be valid.
pub unsafe extern "C-unwind" fn av1_create_primary_compressor(
    pkt: *mut aom_codec_pkt_list,
    num_lap: i32,
    oxcf: *const AV1EncoderConfig,
) -> *mut AV1_PRIMARY {
    let ppi = aom_memalign(32, SZ_PRI).cast::<AV1_PRIMARY>();
    if ppi.is_null() {
        return ppi;
    }
    (memset(ppi.cast(), 0, SZ_PRI), (*ppi).output_pkt_list = pkt);
    PpiEnv::new(ppi).init_primary_or_cleanup(num_lap, &*oxcf)
}

type ErrInfo = aom_internal_error_info;

// SAFETY: `ppi`, `oxcf`, and `pool` must be valid, non-null pointers to initialized structs.
pub unsafe extern "C-unwind" fn av1_create_compressor(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
    pool: *mut BufferPool,
    stage: COMPRESSOR_STAGE,
    lap_lag: i32,
) -> *mut AV1_COMP {
    let cpi = aom_memalign(32, SZ_CMP).cast::<AV1_COMP>();
    let err = aom_calloc(1, SZ_ERR).cast::<ErrInfo>();
    if cpi.is_null() || err.is_null() {
        (aom_free(cpi.cast()), aom_free(err.cast()));
        return ::core::ptr::null_mut();
    }
    memset(cpi.cast(), 0, SZ_CMP);
    init_cpi_hdr(&mut *cpi, ppi, &raw mut (*ppi).seq_params, pool, err);
    EncEnv::new(cpi).init_compressor_or_cleanup(&*oxcf, stage, lap_lag)
}

// SAFETY: `ppi` may be null or a valid pointer previously returned by `av1_create_primary_compressor`.
pub unsafe extern "C-unwind" fn av1_remove_primary_compressor(ppi: *mut AV1_PRIMARY) {
    if !ppi.is_null() {
        PpiEnv::new(ppi).remove_primary_safe();
    }
}

// SAFETY: `cpi` may be null or a valid pointer previously returned by `av1_create_compressor`.
pub unsafe extern "C-unwind" fn av1_remove_compressor(cpi: *mut AV1_COMP) {
    if !cpi.is_null() {
        EncEnv::new(cpi).remove_compressor_safe();
    }
}

// SAFETY: `out` must be writable when `flags` is in range.
pub unsafe extern "C-unwind" fn av1_use_as_reference(out: *mut i32, flags: i32) -> i32 {
    write_use_ref_safe(&mut *out, flags)
}

// SAFETY: `cpi` and `sd` must be valid, non-null pointers to initialized structs; the planes of
// `sd` must be live, have the geometry of the reference frame, and not overlap it.
pub unsafe extern "C-unwind" fn av1_copy_reference_enc(
    cpi: *mut AV1_COMP,
    idx: i32,
    sd: *mut YV12_BUFFER_CONFIG,
) -> i32 {
    EncEnv::new(cpi).copy_ref_enc(idx, &mut *sd, false)
}

// SAFETY: `cpi` and `sd` must be valid, non-null pointers to initialized structs; the planes of
// `sd` must be live, have the geometry of the reference frame, and not overlap it.
pub unsafe extern "C-unwind" fn av1_set_reference_enc(
    cpi: *mut AV1_COMP,
    idx: i32,
    sd: *mut YV12_BUFFER_CONFIG,
) -> i32 {
    EncEnv::new(cpi).copy_ref_enc(idx, &mut *sd, true)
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
    plane_buf_len(rows, cols, stride).map_or(0, |(r, c, s, n)| {
        core::find_dominant_value(::core::slice::from_raw_parts(src, n), s, r, c)
    })
}

// SAFETY: When `rows > 0 && cols > 0`, `src` and non-overlapping `dst` must cover `rows x cols` with their strides.
pub unsafe extern "C-unwind" fn av1_dilate_block(
    src: *const u8,
    ss: i32,
    dst: *mut u8,
    ds: i32,
    r: i32,
    c: i32,
) {
    use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as sm};
    _ = dilate_lens(r, c, ss, ds).map(|(r, c, s1, l1, s2, l2)| {
        core::dilate_block(sl(src, l1), s1, sm(dst.cast(), l2), s2, r, c)
    });
}

// SAFETY: `cpi` and `features` must be valid, non-null pointers to initialized structs.
pub unsafe extern "C-unwind" fn av1_set_screen_content_options(
    cpi: *mut AV1_COMP,
    f: *mut FeatureFlags,
) {
    core::set_screen_content_options(&mut EncEnv::new(cpi));
    _ = (!::core::ptr::eq(f, &raw const (*cpi).common.features))
        .then(|| sync_sc_feats(&mut *f, &(*cpi).common.features));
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
    let s = ::core::slice::from_raw_parts_mut(dangling_or_cast(dest), len);
    core::encode(&mut EncEnv::new(cpi), s, &*fi, &*fp, &mut *fsz)
}

// SAFETY: `cpi` and `sd` must be valid, non-null pointers to initialized structs, and the planes of
// `sd` must be readable with the sizes, strides and border it names.
pub unsafe extern "C-unwind" fn av1_receive_raw_frame(
    cpi: *mut AV1_COMP,
    fl: aom_enc_frame_flags_t,
    sd: *const YV12_BUFFER_CONFIG,
    ts: i64,
    te: i64,
) -> i32 {
    core::receive_raw_frame(&mut EncEnv::new(cpi), fl, &Live::new(&*sd), ts, te)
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
    EncEnv::new(cpi).get_compressed_data(&mut Live::new(&mut *cd))
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
pub unsafe extern "C-unwind" fn av1_release_scaled_references_fpmt(cpi: *mut AV1_COMP) {
    (*cpi).scaled_ref_buf = [::core::ptr::null_mut(); INTER_REFS_PER_FRAME as usize];
}

// SAFETY: `bp` must be valid with `frame_bufs` covering `num_frame_bufs`.
pub unsafe extern "C-unwind" fn av1_decrement_ref_counts_fpmt(bp: *mut BufferPool, map: i32) {
    env_boundary::av1_adjust_ref_counts_fpmt_raw(bp, map, -1);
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
    core::get_parallel_frame_enc_data(&mut PpiEnv::new(ppi), &mut Live::new(&mut *cd));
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
    EncEnv::new(cpi).get_last_show(&mut *frame)
}

// SAFETY: `cm`, `nf`, and `sd` must be valid, non-null pointers to initialized structs.
pub unsafe extern "C-unwind" fn av1_copy_new_frame_enc(
    cm: *mut AV1_COMMON,
    nf: *mut YV12_BUFFER_CONFIG,
    sd: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    match equal_dimensions_and_border(nf, sd) == 0 {
        true => aom_internal_error((*cm).error, AOM_CODEC_ERROR, ERR_DIMS.as_ptr().cast()),
        false => aom_yv12_copy_frame_c(nf, sd, av1_num_planes(cm)),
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
        .then(|| ::core::slice::from_raw_parts_mut(buffer.cast(), buffer_size));
    convert_sect5obus_to_annexb_safe(buf, buffer_size, &mut *frame_size)
}

// SAFETY: `cpi` must be a valid, non-null `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_apply_encoding_flags(
    cpi: *mut AV1_COMP,
    flags: aom_enc_frame_flags_t,
) {
    EncEnv::new(cpi).apply_flags(flags);
}

// SAFETY: `ppi` may be null or a valid `AV1_PRIMARY` with valid `cpi`; returns a `malloc`-allocated `aom_fixed_buf_t` or null.
pub unsafe extern "C-unwind" fn av1_get_global_headers(
    ppi: *mut AV1_PRIMARY,
) -> *mut aom_fixed_buf_t {
    (!ppi.is_null())
        .then(|| PpiEnv::new(ppi).get_global_headers())
        .unwrap_or(ppi.cast())
}

// ---- Bottom pub(crate) helpers ----

// SAFETY: `cpi` must be a valid, non-null `AV1_COMP` with valid `ppi`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_need_dv_costs(cpi: *const AV1_COMP) -> bool {
    EncEnv::new(cpi.cast_mut()).need_dv_costs()
}

#[inline]
pub(crate) extern "C-unwind" fn av1_pixels_to_mi(pixels: i32) -> i32 {
    core::pixels_to_mi(pixels)
}

// SAFETY: `cm` must be a valid, non-null pointer to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_resize_scaled(cm: *const AV1_COMMON) -> i32 {
    CmRef::new(cm).resize_scaled()
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_use_hash_me(cpi: *const AV1_COMP) -> i32 {
    i32::from(EncEnv::new(cpi.cast_mut()).use_hash_me())
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn cond_cost_list(
    cpi: *const AV1_COMP,
    cl: *mut i32,
) -> *mut i32 {
    pick_cost_list(&(*cpi).sf.mv_sf, cl)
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
    let a = ::core::array::from_fn(|i| *rf.add(i) as usize);
    ref_flags_safe(&*sf, rt, &a, ext)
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
    gf_prune_ok(&*g, sel, pr, idx)
}

// SAFETY: `g` must be valid with `i` in range.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_frame_tpl_eligible(g: *const GF_GROUP, i: u8) -> i32 {
    i32::from(core::is_frame_tpl_eligible((*g).update_type[i as usize]))
}

// SAFETY: `cpi` must be a valid, non-null pointer to an initialized `AV1_COMP`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_one_pass_rt_lag_params(cpi: *const AV1_COMP) -> i32 {
    i32::from(EncEnv::new(cpi.cast_mut()).is_one_pass_rt_lag())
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
    (*x).mbmi_ext_frame = (*e).frame_base.offset(mi_ext_off(&*m, &*e, r, c));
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
    set_pix_edge_safe(&mut *x, bw, bh, mc, mr, mcs, mrs, fw, fh, pad);
}

// SAFETY: `r` must be a valid, non-null pointer with `num != 0`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn ticks_to_timebase_units(
    r: *const aom_rational64_t,
    n: i64,
) -> i64 {
    core::ticks_to_timebase_units(&*r, n)
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    /// Still content that grows by 8 rows. libaom compares the new rows with the border of the
    /// last frame, so that it signals integer motion vectors. The hashes are those of libaom.
    #[test]
    #[cfg_attr(miri, ignore = "encodes two frames")]
    fn a_grown_frame_is_compared_with_the_last_one_like_in_libaom() {
        use crate::aom::aom_encoder::{
            enc_config_default, enc_encode, enc_next_packet, enc_open, enc_set_config,
        };
        use crate::aom::aom_image::{build_frame_image, PlaneRef};

        for (bits, expected) in [(8, 0xa1c0_e67c_e005_60af_u64), (10, 0xfb28_551e_69f9_6e08)] {
            let mut cfg = enc_config_default(0).expect("default config").0;
            (cfg.g_w, cfg.g_h, cfg.g_lag_in_frames, cfg.g_threads) = (64, 64, 0, 1);
            (cfg.g_forced_max_frame_width, cfg.g_forced_max_frame_height) = (200, 200);
            cfg.rc_end_usage = AOM_Q;
            let hbd = bits > 8;
            if hbd {
                (cfg.g_bit_depth, cfg.g_input_bit_depth) = (AOM_BITS_10, 10);
            }
            let flags = i32::from(hbd) * AOM_CODEC_USE_HIGHBITDEPTH;
            let mut enc = enc_open(&cfg, flags as aom_codec_flags_t).expect("open");
            for (id, v) in [
                (AOME_SET_CPUUSED, 6),
                (AOME_SET_CQ_LEVEL, 30),
                (AV1E_SET_TUNE_CONTENT, 1),
            ] {
                enc.control_int(id as i32, v).expect("control");
            }
            let mut hash = 0xcbf2_9ce4_8422_2325_u64;
            for (t, h) in [(0, 64_u32), (1, 72)] {
                cfg.g_h = h;
                enc_set_config(&mut enc, &cfg).expect("size");
                let narrow = [90_u8, 110, 130].map(|v| vec![v; 64 * 72]);
                let wide = [90_u16, 110, 130].map(|v| vec![v << 2; 64 * 72]);
                let plane = |i: usize| {
                    let w = [64, 32, 32][i];
                    Some(if hbd {
                        PlaneRef::from_u16(&wide[i], w)
                    } else {
                        PlaneRef::from_u8(&narrow[i], w)
                    })
                };
                let format = crate::PixelFormat::I420;
                let image = build_frame_image(64, h, hbd, format, [plane(0), plane(1), plane(2)]);
                enc_encode(&mut enc, Some(&image), t, 1, 0).expect("encode");
                while let Some(packet) = enc_next_packet(&mut enc) {
                    if let crate::Packet::Frame(f) = packet {
                        for &b in f.data {
                            hash = (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
                        }
                    }
                }
            }
            assert_eq!(hash, expected, "{bits} bit: {hash:016x}");
        }
    }

    /// A frame with fixed superres, one that is too large without a forced maximum size, and the
    /// first size again. The encoder goes on with the source that it had before the error.
    #[test]
    #[cfg_attr(miri, ignore = "encodes several frames")]
    #[cfg_attr(
        debug_assertions,
        ignore = "libaom's own assertion in init_rsc refuses these sizes"
    )]
    fn encoding_goes_on_after_a_frame_that_was_too_large() {
        use crate::aom::aom_encoder::{
            enc_config_default, enc_encode, enc_next_packet, enc_open, enc_set_config,
        };
        use crate::aom::aom_image::{build_frame_image, PlaneRef};

        let mut cfg = enc_config_default(0).expect("default config").0;
        (cfg.g_lag_in_frames, cfg.g_threads, cfg.rc_end_usage) = (0, 1, AOM_Q);
        (cfg.rc_superres_mode, cfg.rc_superres_denominator) = (AOM_SUPERRES_FIXED, 13);
        cfg.rc_superres_kf_denominator = 13;
        (cfg.g_w, cfg.g_h) = (128, 128);
        let mut enc = enc_open(&cfg, 0).expect("open");
        for (id, v) in [(AOME_SET_CPUUSED, 7), (AOME_SET_CQ_LEVEL, 30)] {
            enc.control_int(id as i32, v).expect("control");
        }
        let (mut hash, mut packets, mut accepted) = (0xcbf2_9ce4_8422_2325_u64, 0, Vec::new());
        for (t, (w, h)) in [(128, 128), (128, 128), (130, 64), (128, 128), (128, 128)]
            .into_iter()
            .enumerate()
        {
            (cfg.g_w, cfg.g_h) = (w as u32, h as u32);
            _ = enc_set_config(&mut enc, &cfg);
            let plane = |w: usize, h: usize, k: usize| -> Vec<u8> {
                (0..w * h)
                    .map(|i| ((i % w * 3) ^ (i / w * k) ^ (t * 7)) as u8)
                    .collect()
            };
            let (y, c) = (plane(w, h, 5), plane(w / 2, h / 2, 2));
            let (y, c) = (PlaneRef::from_u8(&y, w), PlaneRef::from_u8(&c, w / 2));
            let format = crate::PixelFormat::I420;
            let image = build_frame_image(
                w as u32,
                h as u32,
                false,
                format,
                [Some(y), Some(c), Some(c)],
            );
            accepted.push(enc_encode(&mut enc, Some(&image), t as i64, 1, 0).is_ok());
            while let Some(packet) = enc_next_packet(&mut enc) {
                if let crate::Packet::Frame(f) = packet {
                    packets += 1;
                    for &b in f.data {
                        hash = (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
                    }
                }
            }
        }
        assert_eq!(accepted, [true, true, false, true, false]);
        assert_eq!(
            (packets, hash),
            (4, 0xd526_47bb_942c_60ba_u64),
            "{hash:016x}"
        );
    }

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

    #[test]
    fn test_cm_ref_concurrent_unrelated_mutation_miri() {
        // SAFETY: zero-initialized `AV1_COMMON` and `SequenceHeader` are valid C POD structs.
        let mut seq: SequenceHeader = unsafe { ::core::mem::zeroed() };
        let mut cm: Box<AV1_COMMON> = unsafe { Box::from_raw(alloc_zeroed_box::<AV1_COMMON>()) };
        seq.enable_cdef = 1;
        seq.enable_restoration = 1;
        seq.profile = PROFILE_0 as BITSTREAM_PROFILE;
        cm.seq_params = &raw mut seq;
        cm.superres_upscaled_width = 640;
        cm.superres_upscaled_height = 480;
        cm.height = 480;
        cm.render_width = 640;
        cm.render_height = 480;
        let cm_ptr = Box::into_raw(cm);
        // SAFETY: `cm_ptr` points to a valid `AV1_COMMON`; mutating an unrelated field via raw pointer
        // must not violate aliasing because `CmRef` reads only targeted scalar fields.
        unsafe {
            let r = CmRef::new(cm_ptr);
            assert_eq!(r.resize_scaled(), 0);
            (*cm_ptr).width = 320;
            assert_eq!(r.is_loopfilter_used(), 1);
            assert_eq!(r.is_cdef_used(), 1);
            assert_eq!(r.is_restoration_used(), 1);
            assert!(r.compression_ratio(1000) > 0.0);
            drop(Box::from_raw(cm_ptr));
        }
    }

    #[test]
    #[should_panic(expected = "mi_clear_sizes overflow")]
    fn test_mi_clear_sizes_rejects_overflow_rule_a() {
        // SAFETY: zero-initialized POD struct.
        let mut m: CommonModeInfoParams = unsafe { ::core::mem::zeroed() };
        m.mi_stride = i32::MAX;
        m.mi_rows = i32::MAX;
        let _ = mi_clear_sizes(&m);
    }

    #[test]
    #[should_panic]
    fn test_ppi_copy_parallel_frame_rejects_zero_idx_rule_a() {
        // SAFETY: zero-initialized `AV1_PRIMARY` and `AV1_COMP_DATA`.
        let ppi_ptr = alloc_zeroed_box::<AV1_PRIMARY>();
        let mut data: AV1_COMP_DATA = unsafe { ::core::mem::zeroed() };
        // SAFETY: a zeroed value has only null pointers.
        let mut data = unsafe { Live::new(&mut data) };
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: `ppi_ptr` is exclusively owned for this call.
            let mut env = unsafe { PpiEnv::new(ppi_ptr) };
            env.copy_parallel_frame(0, &mut data);
        }));
        // SAFETY: reclaim allocation before re-panicking so Miri reports zero leaks.
        unsafe { drop(Box::from_raw(ppi_ptr)) };
        if let Err(p) = res {
            std::panic::resume_unwind(p);
        }
    }

    fn alloc_zeroed_box<T>() -> *mut T {
        let layout = std::alloc::Layout::new::<T>();
        // SAFETY: `layout` has non-zero size for `AV1_COMMON` / `AV1_PRIMARY`.
        let ptr = unsafe { std::alloc::alloc_zeroed(layout).cast::<T>() };
        assert!(!ptr.is_null());
        ptr
    }
}
