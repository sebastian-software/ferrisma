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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::{aom_internal_error, aom_set_error};
use crate::aom::aom_encoder::aom_codec_pkt_list_add;
use crate::aom::aom_integer::{aom_uleb_decode, aom_uleb_encode, aom_uleb_size_in_bytes};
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
use crate::aom_scale::aom_scale_rtcd::aom_scale_rtcd;
use crate::aom_scale::generic::yv12config::{
    aom_alloc_frame_buffer, aom_free_frame_buffer, aom_realloc_frame_buffer,
};
use crate::aom_scale::generic::yv12extend::{
    aom_extend_frame_borders_c, aom_extend_frame_borders_plane_row_c, aom_yv12_copy_frame_c,
    aom_yv12_copy_u_c, aom_yv12_copy_v_c, aom_yv12_copy_y_c,
};
use crate::av1::common::alloccommon::{
    av1_alloc_above_context_buffers, av1_alloc_context_buffers, av1_alloc_restoration_buffers,
    av1_free_above_context_buffers, av1_free_cdef_buffers, av1_free_context_buffers,
    av1_free_restoration_buffers, av1_remove_common,
};
use crate::av1::common::av1_loopfilter::av1_loop_filter_init;
use crate::av1::common::av1_rtcd::av1_rtcd;
use crate::av1::common::cdef::{av1_cdef_frame, av1_cdef_init_fb_row};
use crate::av1::common::cfl::cfl_init;
use crate::av1::common::debugmodes::av1_print_frame_contexts;
use crate::av1::common::entropy::{av1_default_coef_probs, av1_reset_cdf_symbol_counters};
use crate::av1::common::entropymode::av1_setup_frame_contexts;
use crate::av1::common::quant_common::av1_qm_init;
use crate::av1::common::reconinter::av1_init_wedge_masks;
use crate::av1::common::reconintra::av1_init_intra_predictors;
use crate::av1::common::resize::{
    av1_realloc_and_scale_if_required, av1_resize_and_extend_frame_nonnormative,
};
use crate::av1::common::restoration::{
    av1_loop_restoration_filter_frame, av1_loop_restoration_precal,
    av1_loop_restoration_save_boundary_lines,
};
use crate::av1::common::scale::av1_setup_scale_factors_for_frame;
use crate::av1::common::seg_common::av1_calculate_segdata;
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
use crate::av1::encoder::av1_ext_ratectrl::{
    av1_extrc_get_encodeframe_decision, av1_extrc_update_encodeframe_result,
};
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
};
use crate::av1::encoder::encodeframe::{av1_encode_frame, av1_get_perpixel_variance};
use crate::av1::encoder::encodeframe_utils::av1_dealloc_src_diff_buf;
use crate::av1::encoder::encoder_utils::{
    av1_apply_active_map, av1_apply_roi_map, av1_determine_sc_tools_with_encoding,
    av1_finalize_encoded_frame, av1_is_integer_mv, av1_save_all_coding_context,
    av1_scale_references, av1_select_sb_size, av1_set_mb_ssim_rdmult_scaling,
    av1_set_size_dependent_vars, av1_setup_frame, av1_setup_interp_filter_search_mask,
    av1_update_film_grain_parameters, av1_update_film_grain_parameters_seq, default_obmc_probs,
    default_switchable_interp_probs, default_tx_type_probs, default_warped_probs,
};
use crate::av1::encoder::encodetxb::{av1_alloc_txb_buf, av1_free_txb_buf};
use crate::av1::encoder::ethread::{
    av1_cdef_mt_dealloc, av1_init_cdef_worker, av1_init_lr_mt_buffers, av1_row_mt_mem_dealloc,
    av1_row_mt_sync_mem_dealloc, av1_terminate_workers, av1_tf_mt_dealloc, av1_tpl_dealloc,
};
use crate::av1::encoder::external_partition::av1_ext_part_delete;
use crate::av1::encoder::firstpass::{
    av1_first_pass, av1_firstpass_info_init, av1_firstpass_info_move_cur_index,
    av1_firstpass_info_move_cur_index_and_pop, av1_free_firstpass_data, av1_noop_first_pass_frame,
};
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
use crate::av1::encoder::mv_prec::{av1_collect_mv_stats, av1_pick_and_set_high_precision_mv};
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
use crate::av1::encoder::rd::{
    av1_compute_rd_mult_based_on_qindex, av1_init_me_luts, av1_set_rd_speed_thresholds,
};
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
    av1_svc_check_reset_layer_rc_flag, av1_svc_set_reference_was_previous,
    av1_svc_update_buffer_slot_refreshed, av1_update_layer_context_change_config,
};
use crate::av1::encoder::temporal_filter::{
    av1_estimate_noise_level, av1_tf_info_alloc, av1_tf_info_free,
};
use crate::av1::encoder::tpl_model::{av1_free_tpl_gop_stats, av1_tpl_stats_ready};
use crate::av1::encoder::types::*;
use crate::av1::encoder::var_based_part::av1_set_variance_partition_thresholds;
use crate::platform::libm::log1p;
use crate::platform::{pthread_cond_t, pthread_mutex_t};
use crate::types::*;
use libc::{free, malloc, memcpy, memmove, memset, rand};

pub const kBlockArea: u32 = 256;
pub const CONFIG_INTERNAL_STATS: i32 = 0;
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
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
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
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
#[inline]
extern "C-unwind" fn aom_calc_y_stride(aligned_width: i32, border: i32) -> i32 {
    return aligned_width + 2 * border + 31 & !(31);
}
static default_warp_params: WarpedMotionParams = {
    let init = WarpedMotionParams {
        wmmat: [
            0,
            0,
            1 << WARPEDMODEL_PREC_BITS,
            0,
            0,
            1 << WARPEDMODEL_PREC_BITS,
        ],
        alpha: 0,
        beta: 0,
        gamma: 0,
        delta: 0,
        wmtype: IDENTITY as i32 as TransformationType,
        invalid: 0,
    };
    init
};
#[inline]
unsafe extern "C-unwind" fn av1_is_valid_scale(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            65 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_is_valid_scale\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*sf).x_scale_fp != REF_INVALID_SCALE && (*sf).y_scale_fp != REF_INVALID_SCALE) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_scaled(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            71 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_is_scaled\0"))
                .as_ptr(),
        );
    } else {
    };
    return (av1_is_valid_scale(sf) != 0
        && ((*sf).x_scale_fp != REF_NO_SCALE || (*sf).y_scale_fp != REF_NO_SCALE))
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn segfeatures_copy(dst: *mut segmentation, src: *const segmentation) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    i = 0;
    while i < MAX_SEGMENTS {
        (*dst).feature_mask[i as usize] = (*src).feature_mask[i as usize];
        j = 0;
        while j < SEG_LVL_MAX as i32 {
            (*dst).feature_data[i as usize][j as usize] =
                (*src).feature_data[i as usize][j as usize];
            j += 1;
        }
        i += 1;
    }
    (*dst).segid_preskip = (*src).segid_preskip;
    (*dst).last_active_segid = (*src).last_active_segid;
}
unsafe extern "C-unwind" fn lock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
        &raw mut (*pool).pool_mutex,
    ));
}
unsafe extern "C-unwind" fn unlock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        &raw mut (*pool).pool_mutex,
    ));
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame(
    cm: *mut AV1_COMMON,
    index: i32,
) -> *mut YV12_BUFFER_CONFIG {
    if index < 0 || index >= REF_FRAMES as i32 {
        return 0 as *mut YV12_BUFFER_CONFIG;
    }
    if ((*cm).ref_frame_map[index as usize]).is_null() {
        return 0 as *mut YV12_BUFFER_CONFIG;
    }
    return &raw mut (**((*cm).ref_frame_map).as_mut_ptr().offset(index as isize)).buf;
}
#[inline]
unsafe extern "C-unwind" fn get_free_fb(cm: *mut AV1_COMMON) -> i32 {
    let frame_bufs: *mut RefCntBuffer = (*(*cm).buffer_pool).frame_bufs;
    let mut i: i32 = 0;
    lock_buffer_pool((*cm).buffer_pool);
    let num_frame_bufs: i32 = (*(*cm).buffer_pool).num_frame_bufs as i32;
    i = 0;
    while i < num_frame_bufs {
        if (*frame_bufs.offset(i as isize)).ref_count == 0 {
            break;
        }
        i += 1;
    }
    if i != num_frame_bufs {
        if (*frame_bufs.offset(i as isize))
            .buf
            .use_external_reference_buffers
            != 0
        {
            let ybf: *mut YV12_BUFFER_CONFIG = &raw mut (*frame_bufs.offset(i as isize)).buf;
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.y_buffer = (*ybf).store_buf_adr[0];
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.u_buffer = (*ybf).store_buf_adr[1];
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.v_buffer = (*ybf).store_buf_adr[2];
            (*ybf).use_external_reference_buffers = 0;
        }
        (*frame_bufs.offset(i as isize)).ref_count = 1;
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Ran out of free frame buffers. Likely a reference leak.\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1131 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_free_fb\0"))
                    .as_ptr(),
            );
        } else {
        };
        i = INVALID_IDX;
    }
    unlock_buffer_pool((*cm).buffer_pool);
    return i;
}
#[inline]
unsafe extern "C-unwind" fn assign_cur_frame_new_fb(cm: *mut AV1_COMMON) -> *mut RefCntBuffer {
    if !((*cm).cur_frame).is_null() {
        (*(*cm).cur_frame).ref_count -= 1;
        (*cm).cur_frame = 0 as *mut RefCntBuffer;
    }
    let new_fb_idx: i32 = get_free_fb(cm) as i32;
    if new_fb_idx == INVALID_IDX {
        return 0 as *mut RefCntBuffer;
    }
    (*cm).cur_frame = &raw mut *((*(*cm).buffer_pool).frame_bufs).offset(new_fb_idx as isize)
        as *mut RefCntBuffer;
    aom_invalidate_pyramid((*(*cm).cur_frame).buf.y_pyramid as *mut ImagePyramid);
    av1_invalidate_corner_list((*(*cm).cur_frame).buf.corners as *mut CornerList);
    memset(
        &raw mut (*(*cm).cur_frame).interp_filter_selected as *mut [i32; 4]
            as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 4]>() as usize,
    );
    return (*cm).cur_frame;
}
#[inline]
unsafe extern "C-unwind" fn assign_frame_buffer_p(
    lhs_ptr: *mut *mut RefCntBuffer,
    rhs_ptr: *mut RefCntBuffer,
) {
    let old_ptr: *mut RefCntBuffer = *lhs_ptr;
    if !old_ptr.is_null() {
        if cfg!(debug_assertions) as i32 != 0 && !((*old_ptr).ref_count > 0) {
            crate::platform::ferrisma_assert_fail(
                b"old_ptr->ref_count > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1166 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"assign_frame_buffer_p\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*old_ptr).ref_count -= 1;
    }
    *lhs_ptr = rhs_ptr;
    (*rhs_ptr).ref_count += 1;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_sframe(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == S_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_map_idx(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> i32 {
    return if ref_frame as i32 >= LAST_FRAME as i32 && ref_frame as i32 <= EXTREF_FRAME as i32 {
        (*cm).remapped_ref_idx[(ref_frame as i32 - LAST_FRAME as i32) as usize]
    } else {
        INVALID_IDX
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut RefCntBuffer {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_scale_factors_const(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const scale_factors {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        &*((*cm).ref_scale_factors).as_ptr().offset(map_idx as isize) as *const scale_factors
    } else {
        0 as *const scale_factors
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_scale_factors(
    cm: *mut AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut scale_factors {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        &raw mut *((*cm).ref_scale_factors)
            .as_mut_ptr()
            .offset(map_idx as isize) as *mut scale_factors
    } else {
        0 as *mut scale_factors
    };
}
#[inline]
unsafe extern "C-unwind" fn get_primary_ref_frame_buf(cm: *const AV1_COMMON) -> *mut RefCntBuffer {
    let primary_ref_frame: i32 = (*cm).features.primary_ref_frame;
    if primary_ref_frame == PRIMARY_REF_NONE {
        return 0 as *mut RefCntBuffer;
    }
    let map_idx: i32 =
        get_ref_frame_map_idx(cm, (primary_ref_frame + 1) as MV_REFERENCE_FRAME) as i32;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
    };
}
#[inline]
unsafe extern "C-unwind" fn frame_might_allow_ref_frame_mvs(cm: *const AV1_COMMON) -> i32 {
    return (!(*cm).features.error_resilient_mode
        && (*(*cm).seq_params).order_hint_info.enable_ref_frame_mvs != 0
        && (*(*cm).seq_params).order_hint_info.enable_order_hint != 0
        && frame_is_intra_only(cm) == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn frame_might_allow_warped_motion(cm: *const AV1_COMMON) -> i32 {
    return (!(*cm).features.error_resilient_mode
        && frame_is_intra_only(cm) == 0
        && (*(*cm).seq_params).enable_warped_motion as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn ensure_mv_buffer(buf: *mut RefCntBuffer, cm: *mut AV1_COMMON) {
    let buf_rows: i32 = (*buf).mi_rows;
    let buf_cols: i32 = (*buf).mi_cols;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    if ((*buf).mvs).is_null()
        || buf_rows != (*mi_params).mi_rows
        || buf_cols != (*mi_params).mi_cols
    {
        aom_free((*buf).mvs as *mut core::ffi::c_void);
        (*buf).mi_rows = (*mi_params).mi_rows;
        (*buf).mi_cols = (*mi_params).mi_cols;
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1250 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"ensure_mv_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*buf).mvs = aom_calloc(
            (((*mi_params).mi_rows + 1 >> 1) * ((*mi_params).mi_cols + 1 >> 1)) as usize,
            ::core::mem::size_of::<MV_REF>() as usize,
        ) as *mut MV_REF;
        if ((*buf).mvs).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->mvs at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1250,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->mvs\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
        aom_free((*buf).seg_map as *mut core::ffi::c_void);
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1255 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"ensure_mv_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*buf).seg_map = aom_calloc(
            ((*mi_params).mi_rows * (*mi_params).mi_cols) as usize,
            ::core::mem::size_of::<u8>() as usize,
        ) as *mut u8;
        if ((*buf).seg_map).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->seg_map at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1255,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->seg_map\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
    }
    let mem_size: i32 = ((*mi_params).mi_rows + MAX_MIB_SIZE >> 1) * ((*mi_params).mi_stride >> 1);
    if ((*cm).tpl_mvs).is_null() || (*cm).tpl_mvs_mem_size < mem_size {
        aom_free((*cm).tpl_mvs as *mut core::ffi::c_void);
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1264 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"ensure_mv_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cm).tpl_mvs = aom_calloc(
            mem_size as usize,
            ::core::mem::size_of::<TPL_MV_REF>() as usize,
        ) as *mut TPL_MV_REF;
        if ((*cm).tpl_mvs).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->tpl_mvs at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1264,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->tpl_mvs\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
        (*cm).tpl_mvs_mem_size = mem_size;
    }
}
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_init_macroblockd(cm: *mut AV1_COMMON, xd: *mut MACROBLOCKD) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let quant_params: *const CommonQuantParams = &raw mut (*cm).quant_params;
    let mut i: i32 = 0;
    while i < num_planes {
        if (*xd).plane[i as usize].plane_type as i32 == PLANE_TYPE_Y as i32 {
            memcpy(
                ((*xd).plane[i as usize].seg_dequant_QTX).as_mut_ptr() as *mut core::ffi::c_void,
                ((*quant_params).y_dequant_QTX).as_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[[i16; 2]; 8]>() as usize,
            );
            memcpy(
                ((*xd).plane[i as usize].seg_iqmatrix).as_mut_ptr() as *mut core::ffi::c_void,
                ((*quant_params).y_iqmatrix).as_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[[*const qm_val_t; 19]; 8]>() as usize,
            );
        } else if i == AOM_PLANE_U {
            memcpy(
                ((*xd).plane[i as usize].seg_dequant_QTX).as_mut_ptr() as *mut core::ffi::c_void,
                ((*quant_params).u_dequant_QTX).as_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[[i16; 2]; 8]>() as usize,
            );
            memcpy(
                ((*xd).plane[i as usize].seg_iqmatrix).as_mut_ptr() as *mut core::ffi::c_void,
                ((*quant_params).u_iqmatrix).as_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[[*const qm_val_t; 19]; 8]>() as usize,
            );
        } else {
            memcpy(
                ((*xd).plane[i as usize].seg_dequant_QTX).as_mut_ptr() as *mut core::ffi::c_void,
                ((*quant_params).v_dequant_QTX).as_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[[i16; 2]; 8]>() as usize,
            );
            memcpy(
                ((*xd).plane[i as usize].seg_iqmatrix).as_mut_ptr() as *mut core::ffi::c_void,
                ((*quant_params).v_iqmatrix).as_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[[*const qm_val_t; 19]; 8]>() as usize,
            );
        }
        i += 1;
    }
    (*xd).mi_stride = (*cm).mi_params.mi_stride;
    (*xd).error_info = (*cm).error as *mut aom_internal_error_info;
    cfl_init(&raw mut (*xd).cfl, (*cm).seq_params);
}
#[inline]
extern "C-unwind" fn calc_mi_size(len: i32) -> i32 {
    return len + ((1 << 7 - 2) - 1) & !((1 << 7 - 2) - 1);
}
#[inline]
unsafe extern "C-unwind" fn set_sb_size(seq_params: *mut SequenceHeader, sb_size: BLOCK_SIZE) {
    (*seq_params).sb_size = sb_size;
    (*seq_params).mib_size = mi_size_wide[(*seq_params).sb_size as usize] as i32;
    (*seq_params).mib_size_log2 = mi_size_wide_log2[(*seq_params).sb_size as usize] as i32;
}
#[inline]
extern "C-unwind" fn is_valid_seq_level_idx(seq_level_idx: AV1_LEVEL) -> i32 {
    return (seq_level_idx as i32 == SEQ_LEVEL_MAX as i32
        || (seq_level_idx as i32) < SEQ_LEVELS as i32
            && seq_level_idx as i32 != SEQ_LEVEL_2_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_2_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_3_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_3_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_4_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_4_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_0 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_1 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_0 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_1 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_3 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_superres_scaled(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).width != (*cm).superres_upscaled_width) as i32;
}
#[inline]
unsafe extern "C-unwind" fn free_token_info(token_info: *mut TokenInfo) {
    aom_free((*token_info).tile_tok[0][0] as *mut core::ffi::c_void);
    (*token_info).tile_tok[0][0] = 0 as *mut TokenExtra;
    aom_free((*token_info).tplist[0][0] as *mut core::ffi::c_void);
    (*token_info).tplist[0][0] = 0 as *mut TokenList;
    (*token_info).tokens_allocated = 0 as u32;
}
#[inline]
unsafe extern "C-unwind" fn is_fp_wavelet_energy_invalid(fp_stats: *const FIRSTPASS_STATS) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && fp_stats.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"fp_stats != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/firstpass.h\0" as *const u8 as *const core::ffi::c_char,
            550 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"is_fp_wavelet_energy_invalid\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return ((*fp_stats).frame_avg_wavelet_energy < 0 as f64) as i32;
}
#[inline]
extern "C-unwind" fn get_fp_block_size(is_screen_content_type: i32) -> BLOCK_SIZE {
    return (if is_screen_content_type != 0 {
        BLOCK_8X8 as i32
    } else {
        BLOCK_16X16 as i32
    }) as BLOCK_SIZE;
}
#[inline]
unsafe extern "C-unwind" fn tf_dealloc_data(
    tf_data: *mut TemporalFilterData,
    is_high_bitdepth: i32,
) {
    if is_high_bitdepth != 0 {
        (*tf_data).pred = (((*tf_data).pred as usize) << 1) as *mut u16 as *mut u8;
    }
    aom_free((*tf_data).tmp_mbmi as *mut core::ffi::c_void);
    (*tf_data).tmp_mbmi = 0 as *mut MB_MODE_INFO;
    aom_free((*tf_data).accum as *mut core::ffi::c_void);
    (*tf_data).accum = 0 as *mut u32;
    aom_free((*tf_data).count as *mut core::ffi::c_void);
    (*tf_data).count = 0 as *mut u16;
    aom_free((*tf_data).pred as *mut core::ffi::c_void);
    (*tf_data).pred = 0 as *mut u8;
}
#[inline]
unsafe extern "C-unwind" fn tpl_dealloc_temp_buffers(tpl_tmp_buffers: *mut TplBuffers) {
    aom_free((*tpl_tmp_buffers).predictor8 as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).predictor8 = 0 as *mut u8;
    aom_free((*tpl_tmp_buffers).src_diff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).src_diff = 0 as *mut i16;
    aom_free((*tpl_tmp_buffers).coeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).coeff = 0 as *mut tran_low_t;
    aom_free((*tpl_tmp_buffers).qcoeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).qcoeff = 0 as *mut tran_low_t;
    aom_free((*tpl_tmp_buffers).dqcoeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).dqcoeff = 0 as *mut tran_low_t;
}
#[inline]
extern "C-unwind" fn get_true_pyr_level(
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
    return if 1 > frame_level { 1 } else { frame_level };
}
#[inline]
unsafe extern "C-unwind" fn is_lossless_requested(rc_cfg: *const RateControlCfg) -> i32 {
    return ((*rc_cfg).best_allowed_q == 0 && (*rc_cfg).worst_allowed_q == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn init_ref_map_pair(
    cpi: *mut AV1_COMP,
    ref_frame_map_pairs: *mut RefFrameMapPair,
) {
    if (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize] as i32 == KF_UPDATE as i32
    {
        memset(
            ref_frame_map_pairs as *mut core::ffi::c_void,
            -1,
            (::core::mem::size_of::<RefFrameMapPair>() as usize)
                .wrapping_mul(REF_FRAMES as i32 as usize),
        );
        return;
    }
    memset(
        ref_frame_map_pairs as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<RefFrameMapPair>() as usize)
            .wrapping_mul(REF_FRAMES as i32 as usize),
    );
    let mut map_idx: i32 = 0;
    while map_idx < REF_FRAMES as i32 {
        let buf: *const RefCntBuffer = (*cpi).common.ref_frame_map[map_idx as usize];
        if !((*ref_frame_map_pairs.offset(map_idx as isize)).disp_order == -1) {
            if buf.is_null() {
                (*ref_frame_map_pairs.offset(map_idx as isize)).disp_order = -1;
                (*ref_frame_map_pairs.offset(map_idx as isize)).pyr_level = -1;
            } else {
                if (*buf).ref_count > 1 {
                    let mut idx2: i32 = map_idx + 1;
                    while idx2 < REF_FRAMES as i32 {
                        let buf2: *const RefCntBuffer = (*cpi).common.ref_frame_map[idx2 as usize];
                        if buf2 == buf {
                            (*ref_frame_map_pairs.offset(idx2 as isize)).disp_order = -1;
                            (*ref_frame_map_pairs.offset(idx2 as isize)).pyr_level = -1;
                        }
                        idx2 += 1;
                    }
                }
                (*ref_frame_map_pairs.offset(map_idx as isize)).disp_order =
                    (*buf).display_order_hint as i32;
                (*ref_frame_map_pairs.offset(map_idx as isize)).pyr_level =
                    (*buf).pyramid_level as i32;
            }
        }
        map_idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn frame_is_kf_gf_arf(cpi: *const AV1_COMP) -> i32 {
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[(*cpi).gf_frame_index as usize];
    return (frame_is_intra_only(&(*cpi).common) != 0
        || update_type as i32 == ARF_UPDATE as i32
        || update_type as i32 == GF_UPDATE as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_yv12_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const YV12_BUFFER_CONFIG {
    let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame);
    return if !buf.is_null() {
        &(*buf).buf
    } else {
        0 as *const YV12_BUFFER_CONFIG
    };
}
#[inline]
unsafe extern "C-unwind" fn alloc_frame_mvs(cm: *mut AV1_COMMON, buf: *mut RefCntBuffer) {
    if cfg!(debug_assertions) as i32 != 0 && buf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"buf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8 as *const core::ffi::c_char,
            4088 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"alloc_frame_mvs\0"))
                .as_ptr(),
        );
    } else {
    };
    ensure_mv_buffer(buf, cm);
    (*buf).width = (*cm).width;
    (*buf).height = (*cm).height;
}
#[inline]
extern "C-unwind" fn get_num_blocks(frame_length: i32, mb_length: i32) -> i32 {
    return (frame_length + mb_length - 1) / mb_length;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_generation_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*cpi).compressor_stage as i32 == LAP_STAGE as i32)
            || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
                && (*(*cpi).ppi).lap_enabled != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->compressor_stage == LAP_STAGE, cpi->oxcf.pass == AOM_RC_ONE_PASS && cpi->ppi->lap_enabled)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8
                as *const core::ffi::c_char,
            4142 as u32,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"is_stat_generation_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
        || (*cpi).compressor_stage as i32 == LAP_STAGE as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage_twopass(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage(cpi: *const AV1_COMP) -> i32 {
    return (is_stat_consumption_stage_twopass(cpi) != 0
        || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
            && (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32
            && (*(*cpi).ppi).lap_enabled != 0
            && (*cpi).oxcf.mode as i32 != REALTIME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_no_stats_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*cpi).ppi).lap_enabled != 0
            || (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!cpi->ppi->lap_enabled, cpi->compressor_stage == ENCODE_STAGE)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8 as *const core::ffi::c_char,
            4176 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"has_no_stats_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && ((*(*cpi).ppi).lap_enabled == 0 || (*cpi).oxcf.mode as i32 == REALTIME as i32))
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_one_pass_rt_params(cpi: *const AV1_COMP) -> i32 {
    return (has_no_stats_stage(cpi) != 0
        && (*cpi).oxcf.gf_cfg.lag_in_frames == 0
        && ((*cpi).oxcf.mode as i32 == REALTIME as i32 || (*cpi).svc.number_spatial_layers > 1))
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn use_rtc_reference_structure_one_layer(cpi: *const AV1_COMP) -> i32 {
    return (is_one_pass_rt_params(cpi) != 0
        && (*(*cpi).ppi).number_spatial_layers == 1 as u32
        && (*(*cpi).ppi).number_temporal_layers == 1 as u32
        && (*(*cpi).ppi).rtc_ref.set_ref_frame_config == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn allow_postencode_drop_rtc(cpi: *const AV1_COMP) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    return (is_one_pass_rt_params(cpi) != 0
        && (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32
        && (*cpi).oxcf.rc_cfg.drop_frames_water_mark > 0
        && (*cpi).rc.rtc_external_ratectrl == 0
        && frame_is_intra_only(cm) == 0
        && (*cpi).svc.spatial_layer_id == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn set_ref_ptrs(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    ref0: MV_REFERENCE_FRAME,
    ref1: MV_REFERENCE_FRAME,
) {
    (*xd).block_ref_scale_factors[0] = get_ref_scale_factors_const(
        cm,
        (if ref0 as i32 >= LAST_FRAME as i32 {
            ref0 as i32
        } else {
            1
        }) as MV_REFERENCE_FRAME,
    );
    (*xd).block_ref_scale_factors[1] = get_ref_scale_factors_const(
        cm,
        (if ref1 as i32 >= LAST_FRAME as i32 {
            ref1 as i32
        } else {
            1
        }) as MV_REFERENCE_FRAME,
    );
}
#[inline]
unsafe extern "C-unwind" fn av1_encode_for_extrc(ext_rc: *const AOM_EXT_RATECTRL) -> bool {
    return (*ext_rc).ready != 0
        && (*ext_rc).funcs.rc_type as u32 & AOM_RC_QP as i32 as u32 != 0 as u32
        && ((*ext_rc).funcs.get_encodeframe_decision).is_some();
}
#[inline]
unsafe extern "C-unwind" fn encode_show_existing_frame(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).show_existing_frame != 0
        && (!(*cm).features.error_resilient_mode
            || (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32)) as i32;
}
static av1_ref_frame_flag_list: [u8; 8] = [
    0,
    AOM_LAST_FLAG as i32 as u8,
    AOM_LAST2_FLAG as i32 as u8,
    AOM_LAST3_FLAG as i32 as u8,
    AOM_GOLD_FLAG as i32 as u8,
    AOM_BWD_FLAG as i32 as u8,
    AOM_ALT2_FLAG as i32 as u8,
    AOM_ALT_FLAG as i32 as u8,
];
#[inline]
unsafe extern "C-unwind" fn is_psnr_calc_enabled(cpi: *const AV1_COMP) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    return ((*(*cpi).ppi).b_calculate_psnr != 0
        && is_stat_generation_stage(cpi) == 0
        && (*cm).show_frame != 0
        && !(*cpi).is_dropped_frame) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_frame_resize_pending(cpi: *const AV1_COMP) -> i32 {
    let resize_pending_params: *const ResizePendingParams = &(*cpi).resize_pending_params;
    return ((*resize_pending_params).width != 0
        && (*resize_pending_params).height != 0
        && ((*cpi).common.width != (*resize_pending_params).width
            || (*cpi).common.height != (*resize_pending_params).height)) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_loopfilter_used(cm: *const AV1_COMMON) -> i32 {
    return (!(*cm).features.coded_lossless && (*cm).tiles.large_scale == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_cdef_used(cm: *const AV1_COMMON) -> i32 {
    return ((*(*cm).seq_params).enable_cdef as i32 != 0
        && !(*cm).features.coded_lossless
        && (*cm).tiles.large_scale == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_restoration_used(cm: *const AV1_COMMON) -> i32 {
    return ((*(*cm).seq_params).enable_restoration as i32 != 0
        && !(*cm).features.all_lossless
        && (*cm).tiles.large_scale == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn derive_skip_apply_postproc_filters(
    cpi: *const AV1_COMP,
    use_loopfilter: i32,
    use_cdef: i32,
    use_superres: i32,
    use_restoration: i32,
) -> u32 {
    if (*(*cpi).ppi).rtc_ref.non_reference_frame != 0 {
        return (SKIP_APPLY_LOOPFILTER as i32 | SKIP_APPLY_CDEF as i32) as u32;
    }
    if !(*cpi).oxcf.algo_cfg.skip_postproc_filtering || (*(*cpi).ppi).b_calculate_psnr != 0 {
        return 0 as u32;
    }
    if cfg!(debug_assertions) as i32 != 0 && !((*cpi).oxcf.mode as i32 == ALLINTRA as i32) {
        crate::platform::ferrisma_assert_fail(
            b"cpi->oxcf.mode == ALLINTRA\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8 as *const core::ffi::c_char,
            4490 as u32,
            (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                *b"derive_skip_apply_postproc_filters\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if use_restoration != 0 {
        return SKIP_APPLY_RESTORATION as i32 as u32;
    }
    if use_superres != 0 {
        return SKIP_APPLY_SUPERRES as i32 as u32;
    }
    if use_cdef != 0 {
        return (if (*cpi).sf.lpf_sf.cdef_pick_method as u32 == CDEF_PICK_FROM_Q as i32 as u32
            && use_loopfilter != 0
        {
            SKIP_APPLY_LOOPFILTER as i32 | SKIP_APPLY_CDEF as i32
        } else {
            SKIP_APPLY_CDEF as i32
        }) as u32;
    }
    if use_loopfilter != 0 {
        return SKIP_APPLY_LOOPFILTER as i32 as u32;
    }
    return 0 as u32;
}
#[inline]
unsafe extern "C-unwind" fn set_postproc_filter_default_params(cm: *mut AV1_COMMON) {
    let lf: *mut loopfilter = &raw mut (*cm).lf;
    let cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    let rst_info: *mut RestorationInfo = ((*cm).rst_info).as_mut_ptr();
    (*lf).filter_level[0] = 0;
    (*lf).filter_level[1] = 0;
    (*lf).backup_filter_level[0] = 0;
    (*lf).backup_filter_level[1] = 0;
    (*cdef_info).cdef_bits = 0;
    (*cdef_info).cdef_strengths[0] = 0;
    (*cdef_info).nb_cdef_strengths = 1;
    (*cdef_info).cdef_uv_strengths[0] = 0;
    (*rst_info.offset(0)).frame_restoration_type = RESTORE_NONE;
    (*rst_info.offset(1)).frame_restoration_type = RESTORE_NONE;
    (*rst_info.offset(2)).frame_restoration_type = RESTORE_NONE;
}
#[inline]
unsafe extern "C-unwind" fn is_inter_tx_size_search_level_one(
    tx_sf: *const TX_SPEED_FEATURES,
) -> i32 {
    return ((*tx_sf).inter_tx_size_search_init_depth_rect >= 1
        && (*tx_sf).inter_tx_size_search_init_depth_sqr >= 1) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_lpf_opt_level(sf: *const SPEED_FEATURES) -> i32 {
    let mut lpf_opt_level: i32 = 0;
    if is_inter_tx_size_search_level_one(&(*sf).tx_sf) != 0 {
        lpf_opt_level = if (*sf).lpf_sf.lpf_pick as i32 == LPF_PICK_FROM_Q as i32 {
            2
        } else {
            1
        };
    }
    return lpf_opt_level;
}
#[inline]
extern "C-unwind" fn is_switchable_motion_mode_allowed(
    allow_warped_motion: bool,
    enable_obmc: bool,
) -> bool {
    return allow_warped_motion as i32 != 0 || enable_obmc as i32 != 0;
}
#[inline]
unsafe extern "C-unwind" fn is_frame_droppable(
    rtc_ref: *const RTC_REF,
    ext_refresh_frame_flags: *const ExtRefreshFrameFlagsInfo,
) -> i32 {
    if (*rtc_ref).set_ref_frame_config != 0 {
        return (*rtc_ref).non_reference_frame;
    } else if (*ext_refresh_frame_flags).update_pending {
        return !((*ext_refresh_frame_flags).alt_ref_frame as i32 != 0
            || (*ext_refresh_frame_flags).alt2_ref_frame as i32 != 0
            || (*ext_refresh_frame_flags).bwd_ref_frame as i32 != 0
            || (*ext_refresh_frame_flags).golden_frame as i32 != 0
            || (*ext_refresh_frame_flags).last_frame as i32 != 0) as i32;
    } else {
        return 0;
    };
}
#[inline]
unsafe extern "C-unwind" fn get_current_frame_ref_type(cpi: *const AV1_COMP) -> i32 {
    match (*(*cpi).ppi).gf_group.layer_depth[(*cpi).gf_frame_index as usize] {
        0 => return 0,
        1 => return 1,
        MAX_ARF_LAYERS | 7 => return 4,
        _ => return 7,
    };
}
#[inline]
extern "C-unwind" fn coded_to_superres_mi(mi_col: i32, denom: i32) -> i32 {
    return (mi_col * denom + SCALE_NUMERATOR / 2) / SCALE_NUMERATOR;
}
#[inline]
unsafe extern "C-unwind" fn av1_dealloc_mb_data(mb: *mut macroblock, num_planes: i32) {
    aom_free((*mb).txfm_search_info.mb_rd_record as *mut core::ffi::c_void);
    (*mb).txfm_search_info.mb_rd_record = 0 as *mut MB_RD_RECORD;
    aom_free((*mb).inter_modes_info as *mut core::ffi::c_void);
    (*mb).inter_modes_info = 0 as *mut inter_modes_info;
    av1_dealloc_src_diff_buf(mb, num_planes);
    aom_free((*mb).e_mbd.seg_mask as *mut core::ffi::c_void);
    (*mb).e_mbd.seg_mask = 0 as *mut u8;
    aom_free((*mb).winner_mode_stats as *mut core::ffi::c_void);
    (*mb).winner_mode_stats = 0 as *mut WinnerModeStats;
    aom_free((*mb).dqcoeff_buf as *mut core::ffi::c_void);
    (*mb).dqcoeff_buf = 0 as *mut tran_low_t;
}
#[inline]
extern "C-unwind" fn size_in_mi(size: i32) -> i32 {
    let aligned_size: i32 = size + ((1 << 3) - 1) & !((1 << 3) - 1);
    return aligned_size >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn set_mb_mi(
    mi_params: *mut CommonModeInfoParams,
    width: i32,
    height: i32,
) {
    (*mi_params).mi_cols = size_in_mi(width);
    (*mi_params).mi_rows = size_in_mi(height);
    (*mi_params).mi_stride = calc_mi_size((*mi_params).mi_cols);
    (*mi_params).mb_cols = (*mi_params).mi_cols + (1 << 2 >> 1) >> 2;
    (*mi_params).mb_rows = (*mi_params).mi_rows + (1 << 2 >> 1) >> 2;
    (*mi_params).MBs = (*mi_params).mb_rows * (*mi_params).mb_cols;
    let mi_alloc_size_1d: i32 = mi_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32;
    (*mi_params).mi_alloc_stride =
        ((*mi_params).mi_stride + mi_alloc_size_1d - 1) / mi_alloc_size_1d;
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32
            == mi_size_high[(*mi_params).mi_alloc_bsize as usize] as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_wide[mi_params->mi_alloc_bsize] == mi_size_high[mi_params->mi_alloc_bsize]\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_utils.h\0" as *const u8 as *const core::ffi::c_char,
            80 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"set_mb_mi\0")).as_ptr(),
        );
    } else {
    };
}
#[inline]
unsafe extern "C-unwind" fn enc_free_mi(mi_params: *mut CommonModeInfoParams) {
    aom_free((*mi_params).mi_alloc as *mut core::ffi::c_void);
    (*mi_params).mi_alloc = 0 as *mut MB_MODE_INFO;
    (*mi_params).mi_alloc_size = 0;
    aom_free((*mi_params).mi_grid_base as *mut core::ffi::c_void);
    (*mi_params).mi_grid_base = 0 as *mut *mut MB_MODE_INFO;
    (*mi_params).mi_grid_size = 0;
    aom_free((*mi_params).tx_type_map as *mut core::ffi::c_void);
    (*mi_params).tx_type_map = 0 as *mut TX_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn enc_set_mb_mi(
    mi_params: *mut CommonModeInfoParams,
    width: i32,
    height: i32,
    min_partition_size: BLOCK_SIZE,
) {
    (*mi_params).mi_alloc_bsize = min_partition_size;
    set_mb_mi(mi_params, width, height);
}
#[inline]
unsafe extern "C-unwind" fn stat_stage_set_mb_mi(
    mi_params: *mut CommonModeInfoParams,
    width: i32,
    height: i32,
    min_partition_size: BLOCK_SIZE,
) {
    (*mi_params).mi_alloc_bsize = BLOCK_16X16;
    set_mb_mi(mi_params, width, height);
}
#[inline]
unsafe extern "C-unwind" fn enc_setup_mi(mi_params: *mut CommonModeInfoParams) {
    let mi_grid_size: i32 = (*mi_params).mi_stride * calc_mi_size((*mi_params).mi_rows) as i32;
    memset(
        (*mi_params).mi_alloc as *mut core::ffi::c_void,
        0,
        ((*mi_params).mi_alloc_size as usize)
            .wrapping_mul(::core::mem::size_of::<MB_MODE_INFO>() as usize),
    );
    memset(
        (*mi_params).mi_grid_base as *mut core::ffi::c_void,
        0,
        (mi_grid_size as usize).wrapping_mul(::core::mem::size_of::<*mut MB_MODE_INFO>() as usize),
    );
    memset(
        (*mi_params).tx_type_map as *mut core::ffi::c_void,
        0,
        (mi_grid_size as usize).wrapping_mul(::core::mem::size_of::<TX_TYPE>() as usize),
    );
}
#[inline]
unsafe extern "C-unwind" fn init_buffer_indices(
    force_intpel_info: *mut ForceIntegerMVInfo,
    remapped_ref_idx: *mut i32,
) {
    let mut fb_idx: i32 = 0;
    fb_idx = 0;
    while fb_idx < REF_FRAMES as i32 {
        *remapped_ref_idx.offset(fb_idx as isize) = fb_idx;
        fb_idx += 1;
    }
    (*force_intpel_info).rate_index = 0;
    (*force_intpel_info).rate_size = 0;
}
unsafe extern "C-unwind" fn aom_highbd_sad128x128_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad128x128_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad128x128_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad128x128_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad128x128_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad128x128_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad128x128_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad128x128_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad128x128_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad128x128_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad128x128_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad128x128_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad128x128x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad128x128x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad128x128x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad128x128x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad128x128x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad128x128x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad128x128x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad128x128x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad128x128x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad128x128x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad128x128x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad128x128x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad128x64_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad128x64_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad128x64_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad128x64_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad128x64_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad128x64_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad128x64_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad128x64_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad128x64_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad128x64_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad128x64_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad128x64_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad128x64x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad128x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad128x64x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad128x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad128x64x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad128x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad128x64x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad128x64x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad128x64x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad128x64x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad128x64x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad128x64x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x128_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad64x128_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x128_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad64x128_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x128_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad64x128_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad64x128_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad64x128_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x128_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad64x128_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad64x128_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad64x128_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x128x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x128x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x128x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad64x128x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad64x128x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x128x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x128x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad64x128x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad64x128x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x128x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x128x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x128x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x16_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad32x16_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x16_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad32x16_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x16_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad32x16_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad32x16_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad32x16_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x16_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad32x16_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad32x16_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad32x16_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x16x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x16x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad32x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad32x16x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x16x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x16x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad32x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad32x16x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x32_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x32_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x32_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x32_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad16x32_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x32_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x32_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad16x32_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad16x32_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad16x32_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x32_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad16x32_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x32x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x32x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x32x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad16x32x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x32x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad16x32x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x32x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x32x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x32x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x32_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad64x32_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad64x32_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad64x32_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x32_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad64x32_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x32_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad64x32_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad64x32_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad64x32_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x32_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad64x32_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x32x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x32x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad64x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad64x32x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x32x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad64x32x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad64x32x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x32x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x32x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x32x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x64_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad32x64_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x64_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad32x64_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad32x64_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad32x64_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x64_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad32x64_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad32x64_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad32x64_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x64_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad32x64_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x64x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x64x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad32x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad32x64x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x64x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x64x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x64x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad32x64x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad32x64x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x64x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x32_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad32x32_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x32_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad32x32_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad32x32_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad32x32_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x32_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad32x32_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x32_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad32x32_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad32x32_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad32x32_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x32x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x32x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x32x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad32x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad32x32x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x32x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x32x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad32x32x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad32x32x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x32x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x64_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad64x64_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x64_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad64x64_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad64x64_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad64x64_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x64_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad64x64_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x64_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad64x64_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad64x64_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad64x64_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x64x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x64x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad64x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad64x64x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x64x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad64x64x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad64x64x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x64x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x64x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x64x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x16_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x16_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x16_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x16_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad16x16_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x16_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x16_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad16x16_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad16x16_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad16x16_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x16_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad16x16_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x16x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x16x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad16x16x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x16x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad16x16x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x16x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x8_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x8_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad16x8_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x8_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x8_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x8_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x8_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad16x8_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x8_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad16x8_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad16x8_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad16x8_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x8x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x8x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x8x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x8x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x8x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x8x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad16x8x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x8x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x8x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x8x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad16x8x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x8x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x16_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad8x16_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad8x16_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad8x16_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x16_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad8x16_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x16_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad8x16_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad8x16_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad8x16_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x16_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad8x16_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x16x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x16x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad8x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad8x16x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x16x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad8x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad8x16x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x16x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x8_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad8x8_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad8x8_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad8x8_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x8_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad8x8_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x8_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad8x8_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x8_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad8x8_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad8x8_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad8x8_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x8x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x8x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x8x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x8x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x8x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad8x8x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad8x8x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x8x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x8x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x8x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x8x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad8x8x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad8x4_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad8x4_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x4_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad8x4_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad8x4_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad8x4_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x4x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x4x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x4x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad8x4x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad8x4x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x4x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x4x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad8x4x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad8x4x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x4x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x4x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x4x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad4x8_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad4x8_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad4x8_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad4x8_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad4x8_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad4x8_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad4x8x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad4x8x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad4x8x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad4x8x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad4x8x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad4x8x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad4x8x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad4x8x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad4x8x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad4x8x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad4x8x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad4x8x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad4x4_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad4x4_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad4x4_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad4x4_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad4x4_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad4x4_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad4x4x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad4x4x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad4x4x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad4x4x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad4x4x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad4x4x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad4x4x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad4x4x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad4x4x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad4x4x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad4x4x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad4x4x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad4x16_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad4x16_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad4x16_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad4x16_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad4x16_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad4x16_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad4x16x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad4x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad4x16x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad4x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad4x16x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad4x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad4x16x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad4x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad4x16x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad4x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad4x16x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad4x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x4_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x4_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x4_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x4_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x4_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x4_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad16x4x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x4x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad16x4x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x4x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x4x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x4x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x4x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x4x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x4x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x4x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad16x4x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x4x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x32_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad8x32_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad8x32_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad8x32_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x32_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad8x32_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x32_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad8x32_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad8x32_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad8x32_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x32_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad8x32_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad8x32x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad8x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad8x32x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x32x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x32x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad8x32x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad8x32x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x32x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad8x32x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad8x32x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x8_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad32x8_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad32x8_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad32x8_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x8_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad32x8_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x8_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad32x8_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x8_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad32x8_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad32x8_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad32x8_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad32x8x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x8x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x8x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x8x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x8x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad32x8x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad32x8x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x8x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x8x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad32x8x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad32x8x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad32x8x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad16x64_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x64_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad16x64_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x64_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x64_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad16x64_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x64_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad16x64_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x64_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad16x64_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad16x64_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad16x64_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad16x64x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x64x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x64x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad16x64x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x64x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad16x64x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x64x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad16x64x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad16x64x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x16_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad64x16_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x16_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad64x16_c(src_ptr, source_stride, ref_ptr, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x16_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad64x16_c(src_ptr, source_stride, ref_ptr, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad64x16_avg_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad64x16_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred);
}
unsafe extern "C-unwind" fn aom_highbd_sad64x16_avg_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad64x16_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x16_avg_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    return aom_highbd_sad64x16_avg_c(src_ptr, source_stride, ref_ptr, ref_stride, second_pred)
        >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad64x16x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad64x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad64x16x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x16x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x16x3d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad64x16x3d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad64x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad64x16x3d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad64x16x3d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad128x128_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad128x128_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad128x128_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad128x128_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad128x128_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad128x128_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad128x64_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad128x64_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad128x64_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad128x64_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad128x64_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad128x64_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad64x128_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad64x128_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad64x128_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad64x128_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad64x128_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad64x128_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad64x64_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad64x64_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad64x64_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad64x64_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad64x64_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad64x64_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad64x32_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad64x32_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad64x32_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad64x32_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad64x32_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad64x32_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad32x64_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad32x64_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad32x64_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad32x64_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad32x64_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad32x64_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad32x32_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad32x32_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad32x32_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad32x32_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad32x32_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad32x32_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad32x16_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad32x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad32x16_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad32x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad32x16_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad32x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x32_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x32_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x32_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x32_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x32_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x32_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x16_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x16_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x16_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x8_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x8_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x8_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x8_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x8_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x8_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad8x16_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad8x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad8x16_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad8x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad8x16_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad8x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad8x8_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad8x8_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad8x8_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad8x8_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad8x8_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad8x8_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad8x4_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad8x4_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad8x4_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad8x4_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad8x4_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad8x4_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad4x8_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad4x8_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad4x8_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad4x8_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad4x8_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad4x8_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad4x4_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad4x4_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad4x4_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad4x4_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad4x4_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad4x4_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad4x16_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad4x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad4x16_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad4x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad4x16_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad4x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x4_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x4_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x4_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x4_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x4_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x4_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad8x32_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad8x32_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad8x32_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad8x32_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad8x32_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad8x32_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad32x8_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad32x8_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad32x8_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad32x8_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad32x8_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad32x8_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x64_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x64_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x64_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x64_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad16x64_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad16x64_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad64x16_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad64x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    );
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad64x16_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad64x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_masked_sad64x16_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    second_pred_ptr: *const u8,
    m: *const u8,
    m_stride: i32,
    invert_mask: i32,
) -> u32 {
    return aom_highbd_masked_sad64x16_c(
        src_ptr,
        source_stride,
        ref_ptr,
        ref_stride,
        second_pred_ptr,
        m,
        m_stride,
        invert_mask,
    ) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x128_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_128x128_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x128_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_128x128_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x128_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_128x128_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x64_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_128x64_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x64_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_128x64_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x64_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_128x64_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x128_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_64x128_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x128_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_64x128_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x128_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_64x128_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x64_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_64x64_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x64_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_64x64_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x64_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_64x64_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x32_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_64x32_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x32_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_64x32_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x32_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_64x32_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x64_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_32x64_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x64_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_32x64_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x64_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_32x64_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x32_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_32x32_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x32_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_32x32_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x32_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_32x32_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x16_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_32x16_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x16_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_32x16_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x16_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_32x16_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x32_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_16x32_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x32_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_16x32_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x32_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_16x32_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x16_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_16x16_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x16_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_16x16_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x16_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_16x16_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x16_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_8x16_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x16_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_8x16_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x16_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_8x16_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x16_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_64x16_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x16_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_64x16_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x16_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_64x16_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x64_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_16x64_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x64_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_16x64_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x64_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_16x64_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_4x16_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_4x16_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_4x16_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_4x16_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_4x16_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_4x16_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x32_bits8(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_8x32_c(src, src_stride, ref_0, ref_stride);
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x32_bits12(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_8x32_c(src, src_stride, ref_0, ref_stride) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x32_bits10(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return aom_highbd_sad_skip_8x32_c(src, src_stride, ref_0, ref_stride) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x128x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_128x128x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x128x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_128x128x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x128x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_128x128x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x64x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_128x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x64x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_128x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x64x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_128x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x128x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_64x128x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x128x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_64x128x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x128x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_64x128x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x64x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_64x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x64x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_64x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x64x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_64x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x32x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_64x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x32x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_64x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x32x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_64x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x64x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_32x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x64x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_32x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x64x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_32x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x32x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_32x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x32x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_32x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x32x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_32x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x16x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_32x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x16x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_32x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x16x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_32x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x32x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_16x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x32x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_16x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x32x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_16x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x16x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_16x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x16x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_16x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x16x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_16x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x16x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_8x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x16x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_8x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x16x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_8x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x16x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_64x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x16x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_64x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x16x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_64x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x64x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_16x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x64x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_16x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x64x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_16x64x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_4x16x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_4x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_4x16x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_4x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_4x16x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_4x16x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x32x4d_bits8(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad_skip_8x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x32x4d_bits12(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_8x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 4;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x32x4d_bits10(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    aom_highbd_sad_skip_8x32x4d_c(
        src_ptr,
        source_stride,
        ref_ptr as *const *const u8,
        ref_stride,
        sad_array as *mut u32,
    );
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) >>= 2;
        i += 1;
    }
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad128x128_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad128x128_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad128x128_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad128x128_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad128x128_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad128x128_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad128x64_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad128x64_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad128x64_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad128x64_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad128x64_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad128x64_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x128_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad64x128_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x128_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad64x128_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x128_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad64x128_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x64_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad64x64_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x64_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad64x64_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x64_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad64x64_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x32_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad64x32_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x32_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad64x32_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x32_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad64x32_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x64_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad32x64_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x64_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad32x64_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x64_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad32x64_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x32_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad32x32_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x32_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad32x32_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x32_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad32x32_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x16_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad32x16_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x16_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad32x16_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x16_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad32x16_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x32_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x32_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x32_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x32_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x32_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x32_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x16_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x16_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x16_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x16_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x16_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x16_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x8_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x8_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x8_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x8_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x8_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x8_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x16_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad8x16_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x16_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad8x16_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x16_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad8x16_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x8_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad8x8_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x8_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad8x8_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x8_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad8x8_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x4_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad8x4_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x4_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad8x4_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x4_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad8x4_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad4x8_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad4x8_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad4x8_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad4x8_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad4x8_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad4x8_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad4x4_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad4x4_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad4x4_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad4x4_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad4x4_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad4x4_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad4x16_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad4x16_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad4x16_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad4x16_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad4x16_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad4x16_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x4_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x4_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x4_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x4_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x4_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x4_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x32_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad8x32_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x32_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad8x32_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad8x32_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad8x32_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x8_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad32x8_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x8_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad32x8_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad32x8_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad32x8_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x64_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x64_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x64_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x64_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad16x64_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad16x64_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x16_bits8(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad64x16_c(ref_0, ref_stride, wsrc, msk);
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x16_bits12(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad64x16_c(ref_0, ref_stride, wsrc, msk) >> 4;
}
unsafe extern "C-unwind" fn aom_highbd_obmc_sad64x16_bits10(
    ref_0: *const u8,
    ref_stride: i32,
    wsrc: *const i32,
    msk: *const i32,
) -> u32 {
    return aom_highbd_obmc_sad64x16_c(ref_0, ref_stride, wsrc, msk) >> 2;
}
#[cfg(target_arch = "aarch64")]
#[inline]
unsafe extern "C-unwind" fn highbd_set_var_fns(ppi: *mut AV1_PRIMARY) {
    let seq_params: *mut SequenceHeader = &raw mut (*ppi).seq_params;
    if (*seq_params).use_highbitdepth != 0 {
        match (*seq_params).bit_depth as u32 {
            8 => {
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdf = Some(aom_highbd_sad64x16_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x16_avg_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].vf =
                    aom_highbd_8_variance64x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x16x3d_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdf = Some(aom_highbd_sad16x64_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x64_avg_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].vf =
                    aom_highbd_8_variance16x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x64x3d_bits8);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdf = Some(aom_highbd_sad32x8_bits8);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdaf = Some(aom_highbd_sad32x8_avg_bits8);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].vf =
                    aom_highbd_8_variance32x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x8x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x8x3d_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdf = Some(aom_highbd_sad8x32_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdaf = Some(aom_highbd_sad8x32_avg_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].vf =
                    aom_highbd_8_variance8x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad8x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad8x32x3d_bits8);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdf = Some(aom_highbd_sad16x4_bits8);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].vf =
                    aom_highbd_8_variance16x4 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x4x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x4x3d_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdf = Some(aom_highbd_sad4x16_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].vf =
                    aom_highbd_8_variance4x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad4x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad4x16x3d_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdf = Some(aom_highbd_sad32x16_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x16_avg_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].vf =
                    aom_highbd_8_variance32x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x16x3d_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdf = Some(aom_highbd_sad16x32_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x32_avg_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].vf =
                    aom_highbd_8_variance16x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x32x3d_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdf = Some(aom_highbd_sad64x32_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x32_avg_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].vf =
                    aom_highbd_8_variance64x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x32x3d_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdf = Some(aom_highbd_sad32x64_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x64_avg_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].vf =
                    aom_highbd_8_variance32x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x64x3d_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdf = Some(aom_highbd_sad32x32_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x32_avg_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].vf =
                    aom_highbd_8_variance32x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x32x3d_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdf = Some(aom_highbd_sad64x64_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x64_avg_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].vf =
                    aom_highbd_8_variance64x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x64x3d_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdf = Some(aom_highbd_sad16x16_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x16_avg_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].vf =
                    aom_highbd_8_variance16x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x16x3d_bits8);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdf = Some(aom_highbd_sad16x8_bits8);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdaf = Some(aom_highbd_sad16x8_avg_bits8);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].vf =
                    aom_highbd_8_variance16x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x8x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x8x3d_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdf = Some(aom_highbd_sad8x16_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdaf = Some(aom_highbd_sad8x16_avg_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].vf =
                    aom_highbd_8_variance8x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad8x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad8x16x3d_bits8);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdf = Some(aom_highbd_sad8x8_bits8);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdaf = Some(aom_highbd_sad8x8_avg_bits8);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].vf =
                    aom_highbd_8_variance8x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx4df = Some(aom_highbd_sad8x8x4d_bits8);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx3df = Some(aom_highbd_sad8x8x3d_bits8);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdf = Some(aom_highbd_sad8x4_bits8);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].vf =
                    aom_highbd_8_variance8x4 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx4df = Some(aom_highbd_sad8x4x4d_bits8);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx3df = Some(aom_highbd_sad8x4x3d_bits8);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdf = Some(aom_highbd_sad4x8_bits8);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].vf =
                    aom_highbd_8_variance4x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx4df = Some(aom_highbd_sad4x8x4d_bits8);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx3df = Some(aom_highbd_sad4x8x3d_bits8);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdf = Some(aom_highbd_sad4x4_bits8);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].vf =
                    aom_highbd_8_variance4x4 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx4df = Some(aom_highbd_sad4x4x4d_bits8);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx3df = Some(aom_highbd_sad4x4x3d_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdf =
                    Some(aom_highbd_sad128x128_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdaf =
                    Some(aom_highbd_sad128x128_avg_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].vf =
                    aom_highbd_8_variance128x128 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad128x128x4d_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad128x128x3d_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdf = Some(aom_highbd_sad128x64_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad128x64_avg_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].vf =
                    aom_highbd_8_variance128x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad128x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad128x64x3d_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdf = Some(aom_highbd_sad64x128_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x128_avg_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].vf =
                    aom_highbd_8_variance64x128 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x128x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x128x3d_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad128x128_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad128x64_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x128_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x64_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x32_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x64_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x32_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x16_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x32_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x16_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x16_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x8_bits8);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x8_bits8);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x8_bits8);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x4_bits8);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x4_bits8);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x16_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x64_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x8_bits8);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x32_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x4_bits8);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x16_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad128x128_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad128x64_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x128_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x64_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x32_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x64_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x32_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x16_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x32_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x16_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad8x16_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x8_bits8);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osdf = Some(aom_highbd_obmc_sad8x8_bits8);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osdf = Some(aom_highbd_obmc_sad4x8_bits8);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osdf = Some(aom_highbd_obmc_sad8x4_bits8);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osdf = Some(aom_highbd_obmc_sad4x4_bits8);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x16_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x64_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x8_bits8);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad8x32_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x4_bits8);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad4x16_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_128x128_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_128x128x4d_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_128x64_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_128x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x128_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x128x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x64_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x32_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x64_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x32_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x16_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x32_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x16_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_8x16_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_8x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x16_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x64_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_8x32_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_8x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_4x16_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_4x16x4d_bits8);
            }
            10 => {
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdf = Some(aom_highbd_sad64x16_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x16_avg_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].vf =
                    aom_highbd_10_variance64x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x16x3d_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdf = Some(aom_highbd_sad16x64_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x64_avg_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].vf =
                    aom_highbd_10_variance16x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x64x3d_bits10);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdf = Some(aom_highbd_sad32x8_bits10);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x8_avg_bits10);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].vf =
                    aom_highbd_10_variance32x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x8x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x8x3d_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdf = Some(aom_highbd_sad8x32_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad8x32_avg_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].vf =
                    aom_highbd_10_variance8x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad8x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad8x32x3d_bits10);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdf = Some(aom_highbd_sad16x4_bits10);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].vf =
                    aom_highbd_10_variance16x4 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x4x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x4x3d_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdf = Some(aom_highbd_sad4x16_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].vf =
                    aom_highbd_10_variance4x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad4x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad4x16x3d_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdf = Some(aom_highbd_sad32x16_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x16_avg_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].vf =
                    aom_highbd_10_variance32x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x16x3d_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdf = Some(aom_highbd_sad16x32_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x32_avg_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].vf =
                    aom_highbd_10_variance16x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x32x3d_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdf = Some(aom_highbd_sad64x32_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x32_avg_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].vf =
                    aom_highbd_10_variance64x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x32x3d_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdf = Some(aom_highbd_sad32x64_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x64_avg_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].vf =
                    aom_highbd_10_variance32x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x64x3d_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdf = Some(aom_highbd_sad32x32_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x32_avg_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].vf =
                    aom_highbd_10_variance32x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x32x3d_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdf = Some(aom_highbd_sad64x64_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x64_avg_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].vf =
                    aom_highbd_10_variance64x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x64x3d_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdf = Some(aom_highbd_sad16x16_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x16_avg_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].vf =
                    aom_highbd_10_variance16x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x16x3d_bits10);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdf = Some(aom_highbd_sad16x8_bits10);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x8_avg_bits10);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].vf =
                    aom_highbd_10_variance16x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x8x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x8x3d_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdf = Some(aom_highbd_sad8x16_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad8x16_avg_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].vf =
                    aom_highbd_10_variance8x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad8x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad8x16x3d_bits10);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdf = Some(aom_highbd_sad8x8_bits10);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdaf = Some(aom_highbd_sad8x8_avg_bits10);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].vf =
                    aom_highbd_10_variance8x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx4df = Some(aom_highbd_sad8x8x4d_bits10);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx3df = Some(aom_highbd_sad8x8x3d_bits10);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdf = Some(aom_highbd_sad8x4_bits10);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].vf =
                    aom_highbd_10_variance8x4 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx4df = Some(aom_highbd_sad8x4x4d_bits10);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx3df = Some(aom_highbd_sad8x4x3d_bits10);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdf = Some(aom_highbd_sad4x8_bits10);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].vf =
                    aom_highbd_10_variance4x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx4df = Some(aom_highbd_sad4x8x4d_bits10);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx3df = Some(aom_highbd_sad4x8x3d_bits10);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdf = Some(aom_highbd_sad4x4_bits10);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].vf =
                    aom_highbd_10_variance4x4 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx4df = Some(aom_highbd_sad4x4x4d_bits10);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx3df = Some(aom_highbd_sad4x4x3d_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdf =
                    Some(aom_highbd_sad128x128_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdaf =
                    Some(aom_highbd_sad128x128_avg_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].vf =
                    aom_highbd_10_variance128x128 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad128x128x4d_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad128x128x3d_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdf = Some(aom_highbd_sad128x64_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad128x64_avg_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].vf =
                    aom_highbd_10_variance128x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad128x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad128x64x3d_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdf = Some(aom_highbd_sad64x128_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x128_avg_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].vf =
                    aom_highbd_10_variance64x128 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x128x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x128x3d_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad128x128_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad128x64_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x128_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x64_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x32_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x64_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x32_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x16_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x32_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x16_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x16_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x8_bits10);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x8_bits10);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x8_bits10);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x4_bits10);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x4_bits10);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x16_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x64_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x8_bits10);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x32_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x4_bits10);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x16_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad128x128_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad128x64_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x128_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x64_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x32_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x64_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x32_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x16_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x32_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x16_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad8x16_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x8_bits10);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osdf = Some(aom_highbd_obmc_sad8x8_bits10);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osdf = Some(aom_highbd_obmc_sad4x8_bits10);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osdf = Some(aom_highbd_obmc_sad8x4_bits10);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osdf = Some(aom_highbd_obmc_sad4x4_bits10);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x16_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x64_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x8_bits10);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad8x32_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x4_bits10);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad4x16_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_128x128_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_128x128x4d_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_128x64_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_128x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x128_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x128x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x64_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x32_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x64_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x32_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x16_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x32_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x16_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_8x16_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_8x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x16_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x64_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_8x32_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_8x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_4x16_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_4x16x4d_bits10);
            }
            12 => {
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdf = Some(aom_highbd_sad64x16_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x16_avg_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].vf =
                    aom_highbd_12_variance64x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x16x3d_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdf = Some(aom_highbd_sad16x64_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x64_avg_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].vf =
                    aom_highbd_12_variance16x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x64x3d_bits12);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdf = Some(aom_highbd_sad32x8_bits12);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x8_avg_bits12);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].vf =
                    aom_highbd_12_variance32x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x8x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x8x3d_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdf = Some(aom_highbd_sad8x32_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad8x32_avg_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].vf =
                    aom_highbd_12_variance8x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad8x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad8x32x3d_bits12);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdf = Some(aom_highbd_sad16x4_bits12);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].vf =
                    aom_highbd_12_variance16x4 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x4x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x4x3d_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdf = Some(aom_highbd_sad4x16_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].vf =
                    aom_highbd_12_variance4x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad4x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad4x16x3d_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdf = Some(aom_highbd_sad32x16_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x16_avg_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].vf =
                    aom_highbd_12_variance32x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x16x3d_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdf = Some(aom_highbd_sad16x32_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x32_avg_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].vf =
                    aom_highbd_12_variance16x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x32x3d_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdf = Some(aom_highbd_sad64x32_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x32_avg_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].vf =
                    aom_highbd_12_variance64x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x32x3d_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdf = Some(aom_highbd_sad32x64_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x64_avg_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].vf =
                    aom_highbd_12_variance32x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x64x3d_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdf = Some(aom_highbd_sad32x32_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x32_avg_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].vf =
                    aom_highbd_12_variance32x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x32x3d_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdf = Some(aom_highbd_sad64x64_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x64_avg_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].vf =
                    aom_highbd_12_variance64x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x64x3d_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdf = Some(aom_highbd_sad16x16_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x16_avg_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].vf =
                    aom_highbd_12_variance16x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x16x3d_bits12);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdf = Some(aom_highbd_sad16x8_bits12);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x8_avg_bits12);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].vf =
                    aom_highbd_12_variance16x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x8x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x8x3d_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdf = Some(aom_highbd_sad8x16_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad8x16_avg_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].vf =
                    aom_highbd_12_variance8x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad8x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad8x16x3d_bits12);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdf = Some(aom_highbd_sad8x8_bits12);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdaf = Some(aom_highbd_sad8x8_avg_bits12);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].vf =
                    aom_highbd_12_variance8x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx4df = Some(aom_highbd_sad8x8x4d_bits12);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx3df = Some(aom_highbd_sad8x8x3d_bits12);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdf = Some(aom_highbd_sad8x4_bits12);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].vf =
                    aom_highbd_12_variance8x4 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx4df = Some(aom_highbd_sad8x4x4d_bits12);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx3df = Some(aom_highbd_sad8x4x3d_bits12);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdf = Some(aom_highbd_sad4x8_bits12);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].vf =
                    aom_highbd_12_variance4x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx4df = Some(aom_highbd_sad4x8x4d_bits12);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx3df = Some(aom_highbd_sad4x8x3d_bits12);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdf = Some(aom_highbd_sad4x4_bits12);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].vf =
                    aom_highbd_12_variance4x4 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx4df = Some(aom_highbd_sad4x4x4d_bits12);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx3df = Some(aom_highbd_sad4x4x3d_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdf =
                    Some(aom_highbd_sad128x128_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdaf =
                    Some(aom_highbd_sad128x128_avg_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].vf =
                    aom_highbd_12_variance128x128 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad128x128x4d_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad128x128x3d_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdf = Some(aom_highbd_sad128x64_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad128x64_avg_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].vf =
                    aom_highbd_12_variance128x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad128x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad128x64x3d_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdf = Some(aom_highbd_sad64x128_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x128_avg_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].vf =
                    aom_highbd_12_variance64x128 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x128x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x128x3d_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad128x128_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad128x64_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x128_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x64_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x32_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x64_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x32_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x16_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x32_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x16_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x16_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x8_bits12);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x8_bits12);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x8_bits12);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x4_bits12);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x4_bits12);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x16_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x64_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x8_bits12);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x32_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x4_bits12);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x16_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad128x128_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad128x64_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x128_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x64_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x32_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x64_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x32_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x16_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x32_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x16_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad8x16_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x8_bits12);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osdf = Some(aom_highbd_obmc_sad8x8_bits12);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osdf = Some(aom_highbd_obmc_sad4x8_bits12);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osdf = Some(aom_highbd_obmc_sad8x4_bits12);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osdf = Some(aom_highbd_obmc_sad4x4_bits12);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x16_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x64_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x8_bits12);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad8x32_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x4_bits12);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad4x16_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_128x128_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_128x128x4d_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_128x64_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_128x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x128_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x128x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x64_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x32_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x64_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x32_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x16_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x32_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x16_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_8x16_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_8x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x16_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x64_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_8x32_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_8x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_4x16_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_4x16x4d_bits12);
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"0 && \"cm->seq_params->bit_depth should be AOM_BITS_8, \" \"AOM_BITS_10 or AOM_BITS_12\"\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder_utils.h\0" as *const u8
                            as *const core::ffi::c_char,
                        811 as u32,
                        (::core::mem::transmute::<
                            [u8; 19],
                            [core::ffi::c_char; 19],
                        >(*b"highbd_set_var_fns\0"))
                            .as_ptr(),
                    );
                } else {
                };
            }
        }
    }
}
#[cfg(target_arch = "x86_64")]
#[inline]
unsafe extern "C-unwind" fn highbd_set_var_fns(ppi: *mut AV1_PRIMARY) {
    let seq_params: *mut SequenceHeader = &raw mut (*ppi).seq_params;
    if (*seq_params).use_highbitdepth != 0 {
        match (*seq_params).bit_depth as u32 {
            8 => {
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdf = Some(aom_highbd_sad64x16_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x16_avg_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].vf = Some(aom_highbd_8_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x16x3d_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdf = Some(aom_highbd_sad16x64_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x64_avg_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].vf = Some(aom_highbd_8_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x64x3d_bits8);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdf = Some(aom_highbd_sad32x8_bits8);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdaf = Some(aom_highbd_sad32x8_avg_bits8);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].vf = Some(aom_highbd_8_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x8x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x8x3d_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdf = Some(aom_highbd_sad8x32_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdaf = Some(aom_highbd_sad8x32_avg_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].vf = Some(aom_highbd_8_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad8x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad8x32x3d_bits8);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdf = Some(aom_highbd_sad16x4_bits8);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].vf = Some(aom_highbd_8_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x4x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x4x3d_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdf = Some(aom_highbd_sad4x16_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].vf = Some(aom_highbd_8_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad4x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad4x16x3d_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdf = Some(aom_highbd_sad32x16_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x16_avg_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].vf = Some(aom_highbd_8_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x16x3d_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdf = Some(aom_highbd_sad16x32_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x32_avg_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].vf = Some(aom_highbd_8_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x32x3d_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdf = Some(aom_highbd_sad64x32_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x32_avg_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].vf = Some(aom_highbd_8_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x32x3d_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdf = Some(aom_highbd_sad32x64_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x64_avg_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].vf = Some(aom_highbd_8_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x64x3d_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdf = Some(aom_highbd_sad32x32_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x32_avg_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].vf = Some(aom_highbd_8_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x32x3d_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdf = Some(aom_highbd_sad64x64_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x64_avg_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].vf = Some(aom_highbd_8_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x64x3d_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdf = Some(aom_highbd_sad16x16_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x16_avg_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].vf = Some(aom_highbd_8_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x16x3d_bits8);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdf = Some(aom_highbd_sad16x8_bits8);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdaf = Some(aom_highbd_sad16x8_avg_bits8);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].vf = Some(aom_highbd_8_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x8x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x8x3d_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdf = Some(aom_highbd_sad8x16_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdaf = Some(aom_highbd_sad8x16_avg_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].vf = Some(aom_highbd_8_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad8x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad8x16x3d_bits8);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdf = Some(aom_highbd_sad8x8_bits8);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdaf = Some(aom_highbd_sad8x8_avg_bits8);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].vf = Some(aom_highbd_8_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx4df = Some(aom_highbd_sad8x8x4d_bits8);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx3df = Some(aom_highbd_sad8x8x3d_bits8);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdf = Some(aom_highbd_sad8x4_bits8);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].vf = Some(aom_highbd_8_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx4df = Some(aom_highbd_sad8x4x4d_bits8);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx3df = Some(aom_highbd_sad8x4x3d_bits8);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdf = Some(aom_highbd_sad4x8_bits8);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].vf = Some(aom_highbd_8_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx4df = Some(aom_highbd_sad4x8x4d_bits8);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx3df = Some(aom_highbd_sad4x8x3d_bits8);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdf = Some(aom_highbd_sad4x4_bits8);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].vf =
                    aom_highbd_8_variance4x4 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx4df = Some(aom_highbd_sad4x4x4d_bits8);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx3df = Some(aom_highbd_sad4x4x3d_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdf =
                    Some(aom_highbd_sad128x128_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdaf =
                    Some(aom_highbd_sad128x128_avg_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].vf =
                    Some(aom_highbd_8_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad128x128x4d_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad128x128x3d_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdf = Some(aom_highbd_sad128x64_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad128x64_avg_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].vf =
                    Some(aom_highbd_8_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad128x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad128x64x3d_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdf = Some(aom_highbd_sad64x128_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x128_avg_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].vf =
                    Some(aom_highbd_8_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svf =
                    Some(aom_highbd_8_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svaf =
                    Some(aom_highbd_8_sub_pixel_avg_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x128x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x128x3d_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad128x128_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad128x64_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x128_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x64_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x32_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x64_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x32_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x16_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x32_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x16_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x16_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x8_bits8);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x8_bits8);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x8_bits8);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x4_bits8);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x4_bits8);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x16_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x64_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x8_bits8);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x32_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x4_bits8);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x16_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msvf =
                    Some(aom_highbd_8_masked_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad128x128_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad128x64_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x128_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x64_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x32_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x64_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x32_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x16_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x32_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x16_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad8x16_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x8_bits8);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osdf = Some(aom_highbd_obmc_sad8x8_bits8);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osdf = Some(aom_highbd_obmc_sad4x8_bits8);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osdf = Some(aom_highbd_obmc_sad8x4_bits8);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osdf = Some(aom_highbd_obmc_sad4x4_bits8);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x16_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x64_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x8_bits8);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad8x32_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x4_bits8);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad4x16_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].ovf =
                    Some(aom_highbd_8_obmc_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osvf =
                    Some(aom_highbd_8_obmc_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_128x128_bits8);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_128x128x4d_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_128x64_bits8);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_128x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x128_bits8);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x128x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x64_bits8);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x32_bits8);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x64_bits8);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x32_bits8);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x16_bits8);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x32_bits8);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x16_bits8);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_8x16_bits8);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_8x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x16_bits8);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x16x4d_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x64_bits8);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x64x4d_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_8x32_bits8);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_8x32x4d_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_4x16_bits8);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_4x16x4d_bits8);
            }
            10 => {
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdf = Some(aom_highbd_sad64x16_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x16_avg_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].vf =
                    aom_highbd_10_variance64x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x16x3d_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdf = Some(aom_highbd_sad16x64_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x64_avg_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].vf =
                    aom_highbd_10_variance16x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x64x3d_bits10);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdf = Some(aom_highbd_sad32x8_bits10);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x8_avg_bits10);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].vf =
                    aom_highbd_10_variance32x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x8x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x8x3d_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdf = Some(aom_highbd_sad8x32_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad8x32_avg_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].vf =
                    aom_highbd_10_variance8x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad8x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad8x32x3d_bits10);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdf = Some(aom_highbd_sad16x4_bits10);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].vf = Some(aom_highbd_10_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x4x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x4x3d_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdf = Some(aom_highbd_sad4x16_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].vf = Some(aom_highbd_10_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad4x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad4x16x3d_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdf = Some(aom_highbd_sad32x16_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x16_avg_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].vf =
                    aom_highbd_10_variance32x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x16x3d_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdf = Some(aom_highbd_sad16x32_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x32_avg_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].vf =
                    aom_highbd_10_variance16x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x32x3d_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdf = Some(aom_highbd_sad64x32_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x32_avg_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].vf =
                    aom_highbd_10_variance64x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x32x3d_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdf = Some(aom_highbd_sad32x64_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x64_avg_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].vf =
                    aom_highbd_10_variance32x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x64x3d_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdf = Some(aom_highbd_sad32x32_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x32_avg_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].vf =
                    aom_highbd_10_variance32x32 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x32x3d_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdf = Some(aom_highbd_sad64x64_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x64_avg_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].vf =
                    aom_highbd_10_variance64x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x64x3d_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdf = Some(aom_highbd_sad16x16_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x16_avg_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].vf =
                    aom_highbd_10_variance16x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x16x3d_bits10);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdf = Some(aom_highbd_sad16x8_bits10);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x8_avg_bits10);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].vf =
                    aom_highbd_10_variance16x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x8x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x8x3d_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdf = Some(aom_highbd_sad8x16_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad8x16_avg_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].vf =
                    aom_highbd_10_variance8x16 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad8x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad8x16x3d_bits10);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdf = Some(aom_highbd_sad8x8_bits10);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdaf = Some(aom_highbd_sad8x8_avg_bits10);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].vf =
                    aom_highbd_10_variance8x8 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx4df = Some(aom_highbd_sad8x8x4d_bits10);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx3df = Some(aom_highbd_sad8x8x3d_bits10);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdf = Some(aom_highbd_sad8x4_bits10);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].vf = Some(aom_highbd_10_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx4df = Some(aom_highbd_sad8x4x4d_bits10);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx3df = Some(aom_highbd_sad8x4x3d_bits10);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdf = Some(aom_highbd_sad4x8_bits10);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].vf = Some(aom_highbd_10_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx4df = Some(aom_highbd_sad4x8x4d_bits10);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx3df = Some(aom_highbd_sad4x8x3d_bits10);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdf = Some(aom_highbd_sad4x4_bits10);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].vf =
                    aom_highbd_10_variance4x4 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx4df = Some(aom_highbd_sad4x4x4d_bits10);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx3df = Some(aom_highbd_sad4x4x3d_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdf =
                    Some(aom_highbd_sad128x128_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdaf =
                    Some(aom_highbd_sad128x128_avg_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].vf =
                    aom_highbd_10_variance128x128 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad128x128x4d_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad128x128x3d_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdf = Some(aom_highbd_sad128x64_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad128x64_avg_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].vf =
                    aom_highbd_10_variance128x64 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad128x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad128x64x3d_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdf = Some(aom_highbd_sad64x128_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x128_avg_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].vf =
                    aom_highbd_10_variance64x128 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svf =
                    Some(aom_highbd_10_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svaf =
                    Some(aom_highbd_10_sub_pixel_avg_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x128x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x128x3d_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad128x128_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad128x64_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x128_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x64_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x32_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x64_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x32_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x16_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x32_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x16_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x16_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x8_bits10);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x8_bits10);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x8_bits10);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x4_bits10);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x4_bits10);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x16_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x64_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x8_bits10);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x32_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x4_bits10);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x16_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msvf =
                    Some(aom_highbd_10_masked_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad128x128_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad128x64_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x128_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x64_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x32_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x64_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x32_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x16_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x32_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x16_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad8x16_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x8_bits10);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osdf = Some(aom_highbd_obmc_sad8x8_bits10);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osdf = Some(aom_highbd_obmc_sad4x8_bits10);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osdf = Some(aom_highbd_obmc_sad8x4_bits10);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osdf = Some(aom_highbd_obmc_sad4x4_bits10);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x16_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x64_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x8_bits10);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad8x32_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x4_bits10);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad4x16_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].ovf =
                    Some(aom_highbd_10_obmc_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osvf =
                    Some(aom_highbd_10_obmc_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_128x128_bits10);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_128x128x4d_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_128x64_bits10);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_128x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x128_bits10);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x128x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x64_bits10);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x32_bits10);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x64_bits10);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x32_bits10);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x16_bits10);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x32_bits10);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x16_bits10);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_8x16_bits10);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_8x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x16_bits10);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x16x4d_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x64_bits10);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x64x4d_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_8x32_bits10);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_8x32x4d_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_4x16_bits10);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_4x16x4d_bits10);
            }
            12 => {
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdf = Some(aom_highbd_sad64x16_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x16_avg_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].vf = Some(aom_highbd_12_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x16x3d_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdf = Some(aom_highbd_sad16x64_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x64_avg_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].vf = Some(aom_highbd_12_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x64x3d_bits12);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdf = Some(aom_highbd_sad32x8_bits12);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x8_avg_bits12);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].vf = Some(aom_highbd_12_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x8x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x8x3d_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdf = Some(aom_highbd_sad8x32_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad8x32_avg_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].vf = Some(aom_highbd_12_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad8x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad8x32x3d_bits12);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdf = Some(aom_highbd_sad16x4_bits12);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].vf = Some(aom_highbd_12_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x4x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x4x3d_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdf = Some(aom_highbd_sad4x16_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].vf = Some(aom_highbd_12_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad4x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad4x16x3d_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdf = Some(aom_highbd_sad32x16_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x16_avg_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].vf = Some(aom_highbd_12_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x16x3d_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdf = Some(aom_highbd_sad16x32_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x32_avg_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].vf = Some(aom_highbd_12_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x32x3d_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdf = Some(aom_highbd_sad64x32_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x32_avg_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].vf = Some(aom_highbd_12_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x32x3d_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdf = Some(aom_highbd_sad32x64_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x64_avg_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].vf = Some(aom_highbd_12_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x64x3d_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdf = Some(aom_highbd_sad32x32_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdaf =
                    Some(aom_highbd_sad32x32_avg_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].vf = Some(aom_highbd_12_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad32x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad32x32x3d_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdf = Some(aom_highbd_sad64x64_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x64_avg_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].vf = Some(aom_highbd_12_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x64x3d_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdf = Some(aom_highbd_sad16x16_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x16_avg_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].vf = Some(aom_highbd_12_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x16x3d_bits12);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdf = Some(aom_highbd_sad16x8_bits12);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdaf =
                    Some(aom_highbd_sad16x8_avg_bits12);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].vf = Some(aom_highbd_12_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad16x8x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad16x8x3d_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdf = Some(aom_highbd_sad8x16_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdaf =
                    Some(aom_highbd_sad8x16_avg_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].vf = Some(aom_highbd_12_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad8x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad8x16x3d_bits12);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdf = Some(aom_highbd_sad8x8_bits12);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdaf = Some(aom_highbd_sad8x8_avg_bits12);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].vf = Some(aom_highbd_12_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx4df = Some(aom_highbd_sad8x8x4d_bits12);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx3df = Some(aom_highbd_sad8x8x3d_bits12);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdf = Some(aom_highbd_sad8x4_bits12);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].vf = Some(aom_highbd_12_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx4df = Some(aom_highbd_sad8x4x4d_bits12);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx3df = Some(aom_highbd_sad8x4x3d_bits12);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdf = Some(aom_highbd_sad4x8_bits12);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].vf = Some(aom_highbd_12_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx4df = Some(aom_highbd_sad4x8x4d_bits12);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx3df = Some(aom_highbd_sad4x8x3d_bits12);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdf = Some(aom_highbd_sad4x4_bits12);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdaf = None;
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].vf =
                    aom_highbd_12_variance4x4 as aom_variance_fn_t;
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx4df = Some(aom_highbd_sad4x4x4d_bits12);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx3df = Some(aom_highbd_sad4x4x3d_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdf =
                    Some(aom_highbd_sad128x128_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdaf =
                    Some(aom_highbd_sad128x128_avg_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].vf =
                    Some(aom_highbd_12_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad128x128x4d_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad128x128x3d_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdf = Some(aom_highbd_sad128x64_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdaf =
                    Some(aom_highbd_sad128x64_avg_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].vf =
                    Some(aom_highbd_12_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad128x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad128x64x3d_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdf = Some(aom_highbd_sad64x128_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdaf =
                    Some(aom_highbd_sad64x128_avg_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].vf =
                    Some(aom_highbd_12_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svf =
                    Some(aom_highbd_12_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svaf =
                    Some(aom_highbd_12_sub_pixel_avg_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx4df =
                    Some(aom_highbd_sad64x128x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx3df =
                    Some(aom_highbd_sad64x128x3d_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad128x128_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad128x64_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x128_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x64_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x32_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x64_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x32_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x16_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x32_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x16_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x16_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x8_bits12);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x8_bits12);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x8_bits12);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x4_bits12);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x4_bits12);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad64x16_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x64_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad32x8_bits12);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad8x32_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad16x4_bits12);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msdf =
                    Some(aom_highbd_masked_sad4x16_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msvf =
                    Some(aom_highbd_12_masked_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad128x128_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance128x128_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad128x64_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance128x64_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x128_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance64x128_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x64_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance64x64_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x32_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance64x32_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x64_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance32x64_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x32_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance32x32_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x16_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance32x16_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x32_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance16x32_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x16_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance16x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad8x16_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance8x16_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x8_bits12);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance16x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osdf = Some(aom_highbd_obmc_sad8x8_bits12);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance8x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osdf = Some(aom_highbd_obmc_sad4x8_bits12);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance4x8_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osdf = Some(aom_highbd_obmc_sad8x4_bits12);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance8x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osdf = Some(aom_highbd_obmc_sad4x4_bits12);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance4x4_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad64x16_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance64x16_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x64_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance16x64_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad32x8_bits12);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance32x8_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad8x32_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance8x32_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad16x4_bits12);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance16x4_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osdf =
                    Some(aom_highbd_obmc_sad4x16_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].ovf =
                    Some(aom_highbd_12_obmc_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osvf =
                    Some(aom_highbd_12_obmc_sub_pixel_variance4x16_c);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_128x128_bits12);
                (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_128x128x4d_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_128x64_bits12);
                (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_128x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x128_bits12);
                (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x128x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x64_bits12);
                (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x32_bits12);
                (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x64_bits12);
                (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x32_bits12);
                (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_32x16_bits12);
                (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_32x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x32_bits12);
                (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x16_bits12);
                (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_8x16_bits12);
                (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_8x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_64x16_bits12);
                (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_64x16x4d_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_16x64_bits12);
                (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_16x64x4d_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_8x32_bits12);
                (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_8x32x4d_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsf =
                    Some(aom_highbd_sad_skip_4x16_bits12);
                (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsx4df =
                    Some(aom_highbd_sad_skip_4x16x4d_bits12);
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"0 && \"cm->seq_params->bit_depth should be AOM_BITS_8, \" \"AOM_BITS_10 or AOM_BITS_12\"\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder_utils.h\0" as *const u8
                            as *const core::ffi::c_char,
                        811 as u32,
                        (::core::mem::transmute::<
                            [u8; 19],
                            [core::ffi::c_char; 19],
                        >(*b"highbd_set_var_fns\0"))
                            .as_ptr(),
                    );
                } else {
                };
            }
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn copy_frame_prob_info(cpi: *mut AV1_COMP) {
    let frame_probs: *mut FrameProbInfo = &raw mut (*(*cpi).ppi).frame_probs;
    if (*cpi).sf.tx_sf.tx_type_search.prune_tx_type_using_stats != 0 {
        memcpy(
            ((*frame_probs).tx_type_probs).as_mut_ptr() as *mut core::ffi::c_void,
            default_tx_type_probs.as_ptr() as *const core::ffi::c_void,
            ::core::mem::size_of::<[[[i32; 16]; 19]; 7]>() as usize,
        );
    }
    if (*cpi).sf.inter_sf.prune_obmc_prob_thresh > 0
        && (*cpi).sf.inter_sf.prune_obmc_prob_thresh < i32::MAX
    {
        memcpy(
            ((*frame_probs).obmc_probs).as_mut_ptr() as *mut core::ffi::c_void,
            default_obmc_probs.as_ptr() as *const core::ffi::c_void,
            ::core::mem::size_of::<[[i32; 22]; 7]>() as usize,
        );
    }
    if (*cpi).sf.inter_sf.prune_warped_prob_thresh > 0 {
        memcpy(
            ((*frame_probs).warped_probs).as_mut_ptr() as *mut core::ffi::c_void,
            default_warped_probs.as_ptr() as *const core::ffi::c_void,
            ::core::mem::size_of::<[i32; 7]>() as usize,
        );
    }
    if (*cpi).sf.interp_sf.adaptive_interp_filter_search == 2 {
        memcpy(
            ((*frame_probs).switchable_interp_probs).as_mut_ptr() as *mut core::ffi::c_void,
            default_switchable_interp_probs.as_ptr() as *const core::ffi::c_void,
            ::core::mem::size_of::<[[[i32; 3]; 16]; 7]>() as usize,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn restore_cdef_coding_context(dst: *mut CdefInfo, src: *const CdefInfo) {
    (*dst).cdef_bits = (*src).cdef_bits;
    (*dst).cdef_damping = (*src).cdef_damping;
    memcpy(
        ((*dst).cdef_strengths).as_mut_ptr() as *mut core::ffi::c_void,
        ((*src).cdef_strengths).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[i32; 16]>() as usize,
    );
    memcpy(
        ((*dst).cdef_uv_strengths).as_mut_ptr() as *mut core::ffi::c_void,
        ((*src).cdef_uv_strengths).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[i32; 16]>() as usize,
    );
    (*dst).nb_cdef_strengths = (*src).nb_cdef_strengths;
}
#[inline]
unsafe extern "C-unwind" fn restore_extra_coding_context(cpi: *mut AV1_COMP) {
    let cc: *mut CODING_CONTEXT = &raw mut (*cpi).coding_context;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    (*cm).lf = (*cc).lf;
    restore_cdef_coding_context(&raw mut (*cm).cdef_info, &raw mut (*cc).cdef_info);
    (*cpi).rc = (*cc).rc;
    (*(*cpi).ppi).mv_stats = (*cc).mv_stats;
    (*cpi).common.current_frame.frame_number = (*cc).frame_number;
    (*cpi).frame_index_set = (*cc).frame_index_set;
}
#[inline]
unsafe extern "C-unwind" fn equal_dimensions_and_border(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i32 {
    return ((*a).c2rust_unnamed_0.c2rust_unnamed.y_height
        == (*b).c2rust_unnamed_0.c2rust_unnamed.y_height
        && (*a).c2rust_unnamed.c2rust_unnamed.y_width == (*b).c2rust_unnamed.c2rust_unnamed.y_width
        && (*a).c2rust_unnamed_0.c2rust_unnamed.uv_height
            == (*b).c2rust_unnamed_0.c2rust_unnamed.uv_height
        && (*a).c2rust_unnamed.c2rust_unnamed.uv_width
            == (*b).c2rust_unnamed.c2rust_unnamed.uv_width
        && (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride
            == (*b).c2rust_unnamed_3.c2rust_unnamed.y_stride
        && (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride
            == (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride
        && (*a).border == (*b).border
        && (*a).flags & YV12_FLAG_HIGHBITDEPTH == (*b).flags & YV12_FLAG_HIGHBITDEPTH)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn update_entropy(
    ext_refresh_frame_context: *mut bool,
    ext_refresh_frame_context_pending: *mut bool,
    update: bool,
) -> i32 {
    *ext_refresh_frame_context = update;
    *ext_refresh_frame_context_pending = 1 != 0;
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn set_size_independent_vars(cpi: *mut AV1_COMP) {
    let mut i: i32 = 0;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let features: *mut FeatureFlags = &raw mut (*cm).features;
    i = LAST_FRAME as i32;
    while i <= ALTREF_FRAME as i32 {
        (*cm).global_motion[i as usize] = default_warp_params;
        i += 1;
    }
    (*cpi).gm_info.search_done = 0 != 0;
    av1_set_speed_features_framesize_independent(cpi as *mut AV1_COMP, (*cpi).speed);
    av1_set_rd_speed_thresholds(cpi as *mut AV1_COMP);
    (*features).interp_filter = SWITCHABLE;
    (*features).switchable_motion_mode = is_switchable_motion_mode_allowed(
        (*features).allow_warped_motion,
        (*cpi).oxcf.motion_mode_cfg.enable_obmc,
    );
}
#[inline]
unsafe extern "C-unwind" fn release_scaled_references(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let refresh_golden: bool = if (*cpi).refresh_frame.golden_frame as i32 != 0 {
        1
    } else {
        0
    } != 0;
    let mut release_golden: bool = 1 != 0;
    let mut i: i32 = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        let buf: *mut RefCntBuffer = (*cpi).scaled_ref_buf[i as usize];
        let golden_ref: i32 = (i == GOLDEN_FRAME as i32 - 1) as i32;
        if golden_ref != 0
            && is_one_pass_rt_params(cpi) != 0
            && (*(*cpi).ppi).use_svc == 0
            && !buf.is_null()
        {
            let ref_0: *const RefCntBuffer =
                get_ref_frame_buf(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME);
            let same_resoln: bool = (*buf).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                == (*ref_0).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                && (*buf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                    == (*ref_0).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
            release_golden = refresh_golden as i32 != 0 || same_resoln as i32 != 0;
        }
        if !buf.is_null() && (golden_ref == 0 || golden_ref != 0 && release_golden as i32 != 0) {
            (*buf).ref_count -= 1;
            (*cpi).scaled_ref_buf[i as usize] = 0 as *mut RefCntBuffer;
        }
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn restore_all_coding_context(cpi: *mut AV1_COMP) {
    restore_extra_coding_context(cpi);
    if frame_is_intra_only(&raw mut (*cpi).common) == 0 {
        release_scaled_references(cpi);
    }
}
#[inline]
unsafe extern "C-unwind" fn reduce_num_ref_buffers(cpi: *const AV1_COMP) -> i32 {
    let seq_params: *const SequenceHeader = (*cpi).common.seq_params;
    return (is_one_pass_rt_params(cpi) != 0
        && use_rtc_reference_structure_one_layer(cpi) != 0
        && (*seq_params).order_hint_info.enable_order_hint == 0
        && (*cpi).rt_reduce_num_ref_buffers != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn refresh_reference_frames(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut num_ref_buffers: i32 = REF_FRAMES as i32;
    if reduce_num_ref_buffers(cpi) != 0 {
        let refresh_all_bufs: i32 = ((*(*cpi).ppi).gf_group.refbuf_state
            [(*cpi).gf_frame_index as usize] as i32
            == REFBUF_RESET as i32
            || frame_is_sframe(cm) != 0) as i32;
        if cfg!(debug_assertions) as i32 != 0
            && !(!((*cm).current_frame.refresh_frame_flags >> 7 & 1 == 1) || refresh_all_bufs != 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(((cm->current_frame.refresh_frame_flags >> 7) & 1) == 1, refresh_all_bufs)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_utils.h\0" as *const u8
                    as *const core::ffi::c_char,
                997 as u32,
                (::core::mem::transmute::<
                    [u8; 25],
                    [core::ffi::c_char; 25],
                >(*b"refresh_reference_frames\0"))
                    .as_ptr(),
            );
        } else {
        };
        num_ref_buffers -= 1;
    }
    let mut ref_frame: i32 = 0;
    while ref_frame < num_ref_buffers {
        if (*cm).current_frame.refresh_frame_flags >> ref_frame & 1 == 1 {
            assign_frame_buffer_p(
                &raw mut *((*cm).ref_frame_map)
                    .as_mut_ptr()
                    .offset(ref_frame as isize),
                (*cm).cur_frame,
            );
        }
        ref_frame += 1;
    }
}
#[inline]
extern "C-unwind" fn av1_get_enc_border_size(
    resize: bool,
    all_intra: bool,
    sb_size: BLOCK_SIZE,
) -> i32 {
    if resize {
        return AOM_BORDER_IN_PIXELS;
    }
    if all_intra {
        return AOM_ENC_ALLINTRA_BORDER;
    }
    return block_size_wide[sb_size as usize] as i32 + 32;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_resize_needed(oxcf: *const AV1EncoderConfig) -> bool {
    let resize_cfg: *const ResizeCfg = &(*oxcf).resize_cfg;
    let superres_cfg: *const SuperResCfg = &(*oxcf).superres_cfg;
    return (*resize_cfg).resize_mode as i32 != 0 || (*superres_cfg).superres_mode as u32 != 0;
}
#[inline]
unsafe extern "C-unwind" fn gm_dealloc_data(gm_data: *mut GlobalMotionData) {
    aom_free((*gm_data).segment_map as *mut core::ffi::c_void);
    (*gm_data).segment_map = 0 as *mut u8;
    let mut m: i32 = 0;
    while m < RANSAC_NUM_MOTIONS {
        aom_free((*gm_data).motion_models[m as usize].inliers as *mut core::ffi::c_void);
        (*gm_data).motion_models[m as usize].inliers = 0 as *mut i32;
        m += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn is_gradient_caching_for_hog_enabled(cpi: *const AV1_COMP) -> bool {
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    return frame_is_intra_only(&(*cpi).common) != 0
        && (*sf).rt_sf.use_nonrd_pick_mode == 0
        && (*sf).part_sf.partition_search_type as i32 == SEARCH_PARTITION as i32
        && ((*sf).intra_sf.intra_pruning_with_hog != 0
            || (*sf).intra_sf.chroma_intra_pruning_with_hog != 0);
}
#[inline]
unsafe extern "C-unwind" fn is_src_var_for_4x4_sub_blocks_caching_enabled(
    cpi: *const AV1_COMP,
) -> bool {
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    if (*cpi).oxcf.mode as i32 != ALLINTRA as i32 {
        return 0 != 0;
    }
    if (*sf).part_sf.partition_search_type as i32 == SEARCH_PARTITION as i32 {
        return 1 != 0;
    }
    if 1.0f64 - 0.25f64 * (*cpi).oxcf.speed as f64 <= 0 as f64
        || (*sf).rt_sf.use_nonrd_pick_mode != 0 && (*sf).rt_sf.hybrid_intra_pickmode == 0
    {
        return 0 != 0;
    }
    return 1 != 0;
}
#[inline]
unsafe extern "C-unwind" fn dealloc_context_buffers_ext(
    mbmi_ext_info: *mut MBMIExtFrameBufferInfo,
) {
    aom_free((*mbmi_ext_info).frame_base as *mut core::ffi::c_void);
    (*mbmi_ext_info).frame_base = 0 as *mut MB_MODE_INFO_EXT_FRAME;
    (*mbmi_ext_info).alloc_size = 0;
}
#[inline]
unsafe extern "C-unwind" fn alloc_context_buffers_ext(
    cm: *mut AV1_COMMON,
    mbmi_ext_info: *mut MBMIExtFrameBufferInfo,
) {
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let mi_alloc_size_1d: i32 = mi_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32;
    let mi_alloc_rows: i32 = ((*mi_params).mi_rows + mi_alloc_size_1d - 1) / mi_alloc_size_1d;
    let mi_alloc_cols: i32 = ((*mi_params).mi_cols + mi_alloc_size_1d - 1) / mi_alloc_size_1d;
    let new_ext_mi_size: i32 = mi_alloc_rows * mi_alloc_cols;
    if new_ext_mi_size > (*mbmi_ext_info).alloc_size {
        dealloc_context_buffers_ext(mbmi_ext_info);
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                51 as u32,
                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                    *b"alloc_context_buffers_ext\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*mbmi_ext_info).frame_base = aom_malloc(
            (new_ext_mi_size as usize)
                .wrapping_mul(::core::mem::size_of::<MB_MODE_INFO_EXT_FRAME>() as usize),
        ) as *mut MB_MODE_INFO_EXT_FRAME;
        if ((*mbmi_ext_info).frame_base).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate mbmi_ext_info->frame_base at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                        as *const core::ffi::c_char,
                    51,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate mbmi_ext_info->frame_base\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        (*mbmi_ext_info).alloc_size = new_ext_mi_size;
    }
    (*mbmi_ext_info).stride = mi_alloc_cols;
}
#[inline]
unsafe extern "C-unwind" fn alloc_compressor_data(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *mut CommonModeInfoParams = &raw mut (*cm).mi_params;
    ((*mi_params).set_mb_mi).expect("non-null function pointer")(
        mi_params as *mut CommonModeInfoParams,
        (*cm).width,
        (*cm).height,
        (*cpi).sf.part_sf.default_min_partition_size,
    );
    if is_stat_generation_stage(cpi) == 0 {
        av1_alloc_txb_buf(cpi);
    }
    aom_free((*cpi).td.mv_costs_alloc as *mut core::ffi::c_void);
    (*cpi).td.mv_costs_alloc = 0 as *mut MvCosts;
    if (*cpi).oxcf.kf_cfg.key_freq_max != 0 {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                75 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"alloc_compressor_data\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cpi).td.mv_costs_alloc =
            aom_calloc(1 as usize, ::core::mem::size_of::<MvCosts>() as usize) as *mut MvCosts;
        if ((*cpi).td.mv_costs_alloc).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->td.mv_costs_alloc at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                        as *const core::ffi::c_char,
                    75,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->td.mv_costs_alloc\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        (*cpi).td.mb.mv_costs = (*cpi).td.mv_costs_alloc;
    }
    av1_setup_shared_coeff_buffer(
        (*cm).seq_params,
        &raw mut (*cpi).td.shared_coeff_buf,
        (*cm).error,
    );
    if av1_setup_sms_tree(cpi as *mut AV1_COMP, &raw mut (*cpi).td) != 0 {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate SMS tree\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    (*cpi).td.firstpass_ctx = av1_alloc_pmc(cpi, BLOCK_16X16, &raw mut (*cpi).td.shared_coeff_buf);
    if ((*cpi).td.firstpass_ctx).is_null() {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8 as *const core::ffi::c_char,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn alloc_mb_mode_info_buffers(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if av1_alloc_context_buffers(
        cm as *mut AV1Common,
        (*cm).width,
        (*cm).height,
        (*cpi).sf.part_sf.default_min_partition_size,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate context buffers\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if is_stat_generation_stage(cpi) == 0 {
        alloc_context_buffers_ext(cm, &raw mut (*cpi).mbmi_ext_info);
    }
}
#[inline]
unsafe extern "C-unwind" fn realloc_segmentation_maps(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *mut CommonModeInfoParams = &raw mut (*cm).mi_params;
    let mut max_mi_cols: i32 = (*mi_params).mi_cols;
    let mut max_mi_rows: i32 = (*mi_params).mi_rows;
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
        max_mi_cols = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_width);
    }
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_height != 0 {
        max_mi_rows = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_height);
    }
    aom_free((*cpi).enc_seg.map as *mut core::ffi::c_void);
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            121 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"realloc_segmentation_maps\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cpi).enc_seg.map = aom_calloc((max_mi_rows * max_mi_cols) as usize, 1 as usize) as *mut u8;
    if ((*cpi).enc_seg.map).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->enc_seg.map at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                121,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->enc_seg.map\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if !((*cpi).cyclic_refresh).is_null() {
        av1_cyclic_refresh_free((*cpi).cyclic_refresh);
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            126 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"realloc_segmentation_maps\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cpi).cyclic_refresh = av1_cyclic_refresh_alloc(max_mi_rows, max_mi_cols);
    if ((*cpi).cyclic_refresh).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->cyclic_refresh at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                126,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->cyclic_refresh\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    aom_free((*cpi).active_map.map as *mut core::ffi::c_void);
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            131 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"realloc_segmentation_maps\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cpi).active_map.map = aom_calloc((max_mi_rows * max_mi_cols) as usize, 1 as usize) as *mut u8;
    if ((*cpi).active_map.map).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->active_map.map at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                131,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->active_map.map\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn alloc_obmc_buffers(
    obmc_buffer: *mut OBMCBuffer,
    error: *mut aom_internal_error_info,
) {
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            138 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"alloc_obmc_buffers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*obmc_buffer).wsrc = aom_memalign(
        16 as usize,
        (((1 << 7) * (1 << 7)) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    ) as *mut i32;
    if ((*obmc_buffer).wsrc).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->wsrc at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                138,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->wsrc\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            141 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"alloc_obmc_buffers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*obmc_buffer).mask = aom_memalign(
        16 as usize,
        (((1 << 7) * (1 << 7)) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    ) as *mut i32;
    if ((*obmc_buffer).mask).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->mask at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                141,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->mask\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            145 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"alloc_obmc_buffers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*obmc_buffer).above_pred = aom_memalign(
        16 as usize,
        ((3 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*obmc_buffer).above_pred).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->above_pred at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                145,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->above_pred\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            149 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"alloc_obmc_buffers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*obmc_buffer).left_pred = aom_memalign(
        16 as usize,
        ((3 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*obmc_buffer).left_pred).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->left_pred at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                149,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->left_pred\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn release_obmc_buffers(obmc_buffer: *mut OBMCBuffer) {
    aom_free((*obmc_buffer).mask as *mut core::ffi::c_void);
    aom_free((*obmc_buffer).above_pred as *mut core::ffi::c_void);
    aom_free((*obmc_buffer).left_pred as *mut core::ffi::c_void);
    aom_free((*obmc_buffer).wsrc as *mut core::ffi::c_void);
    (*obmc_buffer).mask = 0 as *mut i32;
    (*obmc_buffer).above_pred = 0 as *mut u8;
    (*obmc_buffer).left_pred = 0 as *mut u8;
    (*obmc_buffer).wsrc = 0 as *mut i32;
}
#[inline]
unsafe extern "C-unwind" fn alloc_compound_type_rd_buffers(
    error: *mut aom_internal_error_info,
    bufs: *mut CompoundTypeRdBuffers,
) {
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            168 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).pred0 = aom_memalign(
        16 as usize,
        ((2 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*bufs).pred0).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->pred0 at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                168,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->pred0\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            171 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).pred1 = aom_memalign(
        16 as usize,
        ((2 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*bufs).pred1).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->pred1 at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                171,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->pred1\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            174 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).residual1 = aom_memalign(
        32 as usize,
        (((1 << 7) * (1 << 7)) as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
    ) as *mut i16;
    if ((*bufs).residual1).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->residual1 at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                174,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->residual1\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            177 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).diff10 = aom_memalign(
        32 as usize,
        (((1 << 7) * (1 << 7)) as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
    ) as *mut i16;
    if ((*bufs).diff10).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->diff10 at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                177,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->diff10\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            180 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).tmp_best_mask_buf = aom_malloc(
        ((2 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*bufs).tmp_best_mask_buf).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->tmp_best_mask_buf at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                180,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->tmp_best_mask_buf\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn release_compound_type_rd_buffers(bufs: *mut CompoundTypeRdBuffers) {
    aom_free((*bufs).pred0 as *mut core::ffi::c_void);
    aom_free((*bufs).pred1 as *mut core::ffi::c_void);
    aom_free((*bufs).residual1 as *mut core::ffi::c_void);
    aom_free((*bufs).diff10 as *mut core::ffi::c_void);
    aom_free((*bufs).tmp_best_mask_buf as *mut core::ffi::c_void);
    memset(
        bufs as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<CompoundTypeRdBuffers>() as usize,
    );
}
#[inline]
unsafe extern "C-unwind" fn dealloc_compressor_data(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let token_info: *mut TokenInfo = &raw mut (*cpi).token_info;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    dealloc_context_buffers_ext(&raw mut (*cpi).mbmi_ext_info);
    aom_free((*cpi).tile_data as *mut core::ffi::c_void);
    (*cpi).tile_data = 0 as *mut TileDataEnc;
    (*cpi).allocated_tiles = 0;
    aom_free((*cpi).enc_seg.map as *mut core::ffi::c_void);
    (*cpi).enc_seg.map = 0 as *mut u8;
    av1_cyclic_refresh_free((*cpi).cyclic_refresh);
    (*cpi).cyclic_refresh = 0 as *mut CYCLIC_REFRESH;
    aom_free((*cpi).active_map.map as *mut core::ffi::c_void);
    (*cpi).active_map.map = 0 as *mut u8;
    aom_free((*cpi).roi.roi_map as *mut core::ffi::c_void);
    (*cpi).roi.roi_map = 0 as *mut u8;
    aom_free((*cpi).ssim_rdmult_scaling_factors as *mut core::ffi::c_void);
    (*cpi).ssim_rdmult_scaling_factors = 0 as *mut f64;
    aom_free((*cpi).tpl_rdmult_scaling_factors as *mut core::ffi::c_void);
    (*cpi).tpl_rdmult_scaling_factors = 0 as *mut f64;
    release_obmc_buffers(&raw mut (*cpi).td.mb.obmc_buffer);
    aom_free((*cpi).td.mv_costs_alloc as *mut core::ffi::c_void);
    (*cpi).td.mv_costs_alloc = 0 as *mut MvCosts;
    aom_free((*cpi).td.dv_costs_alloc as *mut core::ffi::c_void);
    (*cpi).td.dv_costs_alloc = 0 as *mut IntraBCMVCosts;
    aom_free((*cpi).td.mb.sb_stats_cache as *mut core::ffi::c_void);
    (*cpi).td.mb.sb_stats_cache = 0 as *mut SB_FIRST_PASS_STATS;
    aom_free((*cpi).td.mb.sb_fp_stats as *mut core::ffi::c_void);
    (*cpi).td.mb.sb_fp_stats = 0 as *mut SB_FIRST_PASS_STATS;
    av1_free_pc_tree_recursive(
        (*cpi).td.pc_root,
        num_planes,
        0,
        0,
        (*cpi).sf.part_sf.partition_search_type,
    );
    (*cpi).td.pc_root = 0 as *mut PC_TREE;
    let mut i: i32 = 0;
    while i < 2 {
        aom_free(
            (*cpi).td.mb.intrabc_hash_info.hash_value_buffer[i as usize] as *mut core::ffi::c_void,
        );
        (*cpi).td.mb.intrabc_hash_info.hash_value_buffer[i as usize] = 0 as *mut u32;
        i += 1;
    }
    av1_hash_table_destroy(&raw mut (*cpi).td.mb.intrabc_hash_info.intrabc_hash_table);
    aom_free((*cm).tpl_mvs as *mut core::ffi::c_void);
    (*cm).tpl_mvs = 0 as *mut TPL_MV_REF;
    aom_free((*cpi).td.pixel_gradient_info as *mut core::ffi::c_void);
    (*cpi).td.pixel_gradient_info = 0 as *mut PixelLevelGradientInfo;
    aom_free((*cpi).td.src_var_info_of_4x4_sub_blocks as *mut core::ffi::c_void);
    (*cpi).td.src_var_info_of_4x4_sub_blocks = 0 as *mut Block4x4VarInfo;
    aom_free((*cpi).td.vt64x64 as *mut core::ffi::c_void);
    (*cpi).td.vt64x64 = 0 as *mut VP64x64;
    av1_free_pmc((*cpi).td.firstpass_ctx, num_planes);
    (*cpi).td.firstpass_ctx = 0 as *mut PICK_MODE_CONTEXT;
    let is_highbitdepth: i32 = (*cpi).tf_ctx.is_highbitdepth;
    tf_dealloc_data(&raw mut (*cpi).td.tf_data, is_highbitdepth);
    tpl_dealloc_temp_buffers(&raw mut (*cpi).td.tpl_tmp_buffers);
    gm_dealloc_data(&raw mut (*cpi).td.gm_data);
    av1_cdef_dealloc_data((*cpi).cdef_search_ctx);
    aom_free((*cpi).cdef_search_ctx as *mut core::ffi::c_void);
    (*cpi).cdef_search_ctx = 0 as *mut CdefSearchCtx;
    av1_dealloc_mb_data(&raw mut (*cpi).td.mb, num_planes);
    av1_dealloc_mb_wiener_var_pred_buf(&raw mut (*cpi).td);
    av1_free_txb_buf(cpi);
    av1_free_context_buffers(cm as *mut AV1Common);
    aom_free_frame_buffer(&raw mut (*cpi).last_frame_uf);
    av1_free_restoration_buffers(cm as *mut AV1Common);
    av1_free_firstpass_data(&raw mut (*cpi).firstpass_data);
    if is_stat_generation_stage(cpi) == 0 {
        av1_free_cdef_buffers(
            cm as *mut AV1Common,
            &raw mut (*(*cpi).ppi).p_mt_info.cdef_worker,
            &raw mut (*cpi).mt_info.cdef_sync,
        );
    }
    let mut plane: i32 = 0;
    while plane < num_planes {
        aom_free((*cpi).pick_lr_ctxt.rusi[plane as usize] as *mut core::ffi::c_void);
        (*cpi).pick_lr_ctxt.rusi[plane as usize] = 0 as *mut RestUnitSearchInfo;
        plane += 1;
    }
    aom_free((*cpi).pick_lr_ctxt.dgd_avg as *mut core::ffi::c_void);
    (*cpi).pick_lr_ctxt.dgd_avg = 0 as *mut i16;
    aom_free_frame_buffer(&raw mut (*cpi).trial_frame_rst);
    aom_free_frame_buffer(&raw mut (*cpi).scaled_source);
    aom_free_frame_buffer(&raw mut (*cpi).scaled_last_source);
    aom_free_frame_buffer(&raw mut (*cpi).orig_source);
    aom_free_frame_buffer(&raw mut (*cpi).svc.source_last_TL0);
    free_token_info(token_info);
    av1_free_shared_coeff_buffer(&raw mut (*cpi).td.shared_coeff_buf);
    av1_free_sms_tree(&raw mut (*cpi).td);
    aom_free((*cpi).td.mb.palette_buffer as *mut core::ffi::c_void);
    release_compound_type_rd_buffers(&raw mut (*cpi).td.mb.comp_rd_buffer);
    aom_free((*cpi).td.mb.tmp_conv_dst as *mut core::ffi::c_void);
    aom_free((*cpi).td.mb.upsample_pred as *mut core::ffi::c_void);
    let mut j: i32 = 0;
    while j < 2 {
        aom_free((*cpi).td.mb.tmp_pred_bufs[j as usize] as *mut core::ffi::c_void);
        j += 1;
    }
    if !((*cpi).denoise_and_model).is_null() {
        aom_denoise_and_model_free((*cpi).denoise_and_model);
        (*cpi).denoise_and_model = 0 as *mut aom_denoise_and_model_t;
    }
    if !((*cpi).film_grain_table).is_null() {
        aom_film_grain_table_free((*cpi).film_grain_table);
        aom_free((*cpi).film_grain_table as *mut core::ffi::c_void);
        (*cpi).film_grain_table = 0 as *mut aom_film_grain_table_t;
    }
    if (*(*cpi).ppi).use_svc != 0 {
        av1_free_svc_cyclic_refresh(cpi as *mut AV1_COMP);
    }
    aom_free((*cpi).svc.layer_context as *mut core::ffi::c_void);
    (*cpi).svc.layer_context = 0 as *mut LAYER_CONTEXT;
    aom_free((*cpi).consec_zero_mv as *mut core::ffi::c_void);
    (*cpi).consec_zero_mv = 0 as *mut u8;
    (*cpi).consec_zero_mv_alloc_size = 0;
    aom_free((*cpi).src_sad_blk_64x64 as *mut core::ffi::c_void);
    (*cpi).src_sad_blk_64x64 = 0 as *mut u64;
    aom_free((*cpi).mb_weber_stats as *mut core::ffi::c_void);
    (*cpi).mb_weber_stats = 0 as *mut WeberStats;
    if (*cpi).oxcf.enable_rate_guide_deltaq != 0 {
        aom_free((*cpi).prep_rate_estimates as *mut core::ffi::c_void);
        (*cpi).prep_rate_estimates = 0 as *mut i32;
        aom_free((*cpi).ext_rate_distribution as *mut core::ffi::c_void);
        (*cpi).ext_rate_distribution = 0 as *mut f64;
    }
    aom_free((*cpi).mb_delta_q as *mut core::ffi::c_void);
    (*cpi).mb_delta_q = 0 as *mut i32;
    av1_free_tpl_gop_stats(&raw mut (*cpi).extrc_tpl_gop_stats);
}
#[inline]
unsafe extern "C-unwind" fn allocate_gradient_info_for_hog(cpi: *mut AV1_COMP) {
    if !is_gradient_caching_for_hog_enabled(cpi) {
        return;
    }
    let mut pixel_gradient_info: *mut PixelLevelGradientInfo = (*cpi).td.pixel_gradient_info;
    if pixel_gradient_info.is_null() {
        let cm: *const AV1_COMMON = &raw mut (*cpi).common;
        let plane_types: i32 = PLANE_TYPES as i32 as i32 >> (*(*cm).seq_params).monochrome as i32;
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                402 as u32,
                (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                    *b"allocate_gradient_info_for_hog\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        pixel_gradient_info = aom_malloc(
            (::core::mem::size_of::<PixelLevelGradientInfo>() as usize)
                .wrapping_mul(plane_types as usize)
                .wrapping_mul(((1 << 7) * (1 << 7)) as usize),
        ) as *mut PixelLevelGradientInfo;
        if pixel_gradient_info.is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pixel_gradient_info at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                        as *const core::ffi::c_char,
                    402,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate pixel_gradient_info\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        (*cpi).td.pixel_gradient_info = pixel_gradient_info;
    }
    (*cpi).td.mb.pixel_gradient_info = pixel_gradient_info;
}
#[inline]
unsafe extern "C-unwind" fn allocate_src_var_of_4x4_sub_block_buf(cpi: *mut AV1_COMP) {
    if !is_src_var_for_4x4_sub_blocks_caching_enabled(cpi) {
        return;
    }
    let mut source_variance_info: *mut Block4x4VarInfo = (*cpi).td.src_var_info_of_4x4_sub_blocks;
    if source_variance_info.is_null() {
        let cm: *const AV1_COMMON = &raw mut (*cpi).common;
        let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
        let mi_count_in_sb: i32 =
            mi_size_wide[sb_size as usize] as i32 * mi_size_high[sb_size as usize] as i32;
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                419 as u32,
                (::core::mem::transmute::<[u8; 38], [core::ffi::c_char; 38]>(
                    *b"allocate_src_var_of_4x4_sub_block_buf\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        source_variance_info = aom_malloc(
            (::core::mem::size_of::<Block4x4VarInfo>() as usize)
                .wrapping_mul(mi_count_in_sb as usize),
        ) as *mut Block4x4VarInfo;
        if source_variance_info.is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate source_variance_info at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                        as *const core::ffi::c_char,
                    419,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate source_variance_info\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        (*cpi).td.src_var_info_of_4x4_sub_blocks = source_variance_info;
    }
    (*cpi).td.mb.src_var_info_of_4x4_sub_blocks = source_variance_info;
}
#[inline]
unsafe extern "C-unwind" fn variance_partition_alloc(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_64x64_blocks: i32 = if (*(*cm).seq_params).sb_size as i32 == BLOCK_64X64 as i32 {
        1
    } else {
        4
    };
    if !((*cpi).td.vt64x64).is_null() {
        if num_64x64_blocks as i32 != (*cpi).td.num_64x64_blocks {
            aom_free((*cpi).td.vt64x64 as *mut core::ffi::c_void);
            (*cpi).td.vt64x64 = 0 as *mut VP64x64;
        }
    }
    if ((*cpi).td.vt64x64).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                437 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"variance_partition_alloc\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cpi).td.vt64x64 = aom_malloc(
            (::core::mem::size_of::<VP64x64>() as usize).wrapping_mul(num_64x64_blocks as usize),
        ) as *mut VP64x64;
        if ((*cpi).td.vt64x64).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->td.vt64x64 at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                        as *const core::ffi::c_char,
                    437,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->td.vt64x64\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        (*cpi).td.num_64x64_blocks = num_64x64_blocks as i32;
    }
}
#[inline]
unsafe extern "C-unwind" fn realloc_and_scale_source(
    cpi: *mut AV1_COMP,
    scaled_width: i32,
    scaled_height: i32,
) -> *mut YV12_BUFFER_CONFIG {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if scaled_width
        == (*(*cpi).unscaled_source)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
        && scaled_height
            == (*(*cpi).unscaled_source)
                .c2rust_unnamed_2
                .c2rust_unnamed
                .y_crop_height
    {
        return (*cpi).unscaled_source;
    }
    if aom_realloc_frame_buffer(
        &raw mut (*cpi).scaled_source,
        scaled_width,
        scaled_height,
        (*(*cm).seq_params).subsampling_x,
        (*(*cm).seq_params).subsampling_y,
        (*(*cm).seq_params).use_highbitdepth as i32,
        AOM_BORDER_IN_PIXELS,
        (*cm).features.byte_alignment,
        0 as *mut aom_codec_frame_buffer_t,
        None,
        core::ptr::null_mut::<core::ffi::c_void>(),
        (*cpi).alloc_pyramid,
        0,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to reallocate scaled source buffer\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi)
            .scaled_source
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
            == scaled_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->scaled_source.y_crop_width == scaled_width\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            460 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"realloc_and_scale_source\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi)
            .scaled_source
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height
            == scaled_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->scaled_source.y_crop_height == scaled_height\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            461 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"realloc_and_scale_source\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if !av1_resize_and_extend_frame_nonnormative(
        (*cpi).unscaled_source,
        &raw mut (*cpi).scaled_source,
        (*(*cm).seq_params).bit_depth as i32,
        num_planes,
    ) {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to reallocate buffers during resize\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    return &raw mut (*cpi).scaled_source;
}
#[inline]
unsafe extern "C-unwind" fn free_thread_data(ppi: *mut AV1_PRIMARY) {
    let p_mt_info: *mut PrimaryMultiThreadInfo = &raw mut (*ppi).p_mt_info;
    let num_tf_workers: i32 =
        if (*p_mt_info).num_mod_workers[MOD_TF as i32 as usize] < (*p_mt_info).num_workers {
            (*p_mt_info).num_mod_workers[MOD_TF as i32 as usize]
        } else {
            (*p_mt_info).num_workers
        };
    let num_tpl_workers: i32 =
        if (*p_mt_info).num_mod_workers[MOD_TPL as i32 as usize] < (*p_mt_info).num_workers {
            (*p_mt_info).num_mod_workers[MOD_TPL as i32 as usize]
        } else {
            (*p_mt_info).num_workers
        };
    let is_highbitdepth: i32 = (*ppi).seq_params.use_highbitdepth as i32;
    let num_planes: i32 = if (*ppi).seq_params.monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
    let mut t: i32 = 1;
    while t < (*p_mt_info).num_workers {
        let thread_data: *mut EncWorkerData =
            &raw mut *((*p_mt_info).tile_thr_data).offset(t as isize) as *mut EncWorkerData;
        (*thread_data).td = (*thread_data).original_td;
        let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
        if !td.is_null() {
            aom_free((*td).tctx as *mut core::ffi::c_void);
            aom_free((*td).palette_buffer as *mut core::ffi::c_void);
            aom_free((*td).tmp_conv_dst as *mut core::ffi::c_void);
            aom_free((*td).upsample_pred as *mut core::ffi::c_void);
            release_compound_type_rd_buffers(&raw mut (*td).comp_rd_buffer);
            let mut j: i32 = 0;
            while j < 2 {
                aom_free((*td).tmp_pred_bufs[j as usize] as *mut core::ffi::c_void);
                j += 1;
            }
            aom_free((*td).pixel_gradient_info as *mut core::ffi::c_void);
            aom_free((*td).src_var_info_of_4x4_sub_blocks as *mut core::ffi::c_void);
            release_obmc_buffers(&raw mut (*td).obmc_buffer);
            aom_free((*td).vt64x64 as *mut core::ffi::c_void);
            let mut x: i32 = 0;
            while x < 2 {
                aom_free((*td).hash_value_buffer[x as usize] as *mut core::ffi::c_void);
                (*td).hash_value_buffer[x as usize] = 0 as *mut u32;
                x += 1;
            }
            aom_free((*td).mv_costs_alloc as *mut core::ffi::c_void);
            (*td).mv_costs_alloc = 0 as *mut MvCosts;
            aom_free((*td).dv_costs_alloc as *mut core::ffi::c_void);
            (*td).dv_costs_alloc = 0 as *mut IntraBCMVCosts;
            aom_free((*td).counts as *mut core::ffi::c_void);
            av1_free_pmc((*td).firstpass_ctx, num_planes);
            (*td).firstpass_ctx = 0 as *mut PICK_MODE_CONTEXT;
            av1_free_shared_coeff_buffer(&raw mut (*td).shared_coeff_buf);
            av1_free_sms_tree(td as *mut ThreadData);
            if t < num_tf_workers {
                tf_dealloc_data(&raw mut (*td).tf_data, is_highbitdepth);
            }
            if t < num_tpl_workers {
                tpl_dealloc_temp_buffers(&raw mut (*td).tpl_tmp_buffers);
            }
            gm_dealloc_data(&raw mut (*td).gm_data);
            av1_dealloc_mb_data(&raw mut (*td).mb, num_planes);
            aom_free((*td).mb.sb_stats_cache as *mut core::ffi::c_void);
            (*td).mb.sb_stats_cache = 0 as *mut SB_FIRST_PASS_STATS;
            aom_free((*td).mb.sb_fp_stats as *mut core::ffi::c_void);
            (*td).mb.sb_fp_stats = 0 as *mut SB_FIRST_PASS_STATS;
            av1_free_pc_tree_recursive(
                (*td).pc_root,
                num_planes,
                0,
                0,
                SEARCH_PARTITION as i32 as PARTITION_SEARCH_TYPE,
            );
            (*td).pc_root = 0 as *mut PC_TREE;
            av1_dealloc_mb_wiener_var_pred_buf(td);
            aom_free(td as *mut core::ffi::c_void);
            (*thread_data).td = 0 as *mut ThreadData;
            (*thread_data).original_td = 0 as *mut ThreadData;
        }
        t += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn av1_frame_allows_smart_mv(cpi: *const AV1_COMP) -> i32 {
    let gf_group_index: i32 = (*cpi).gf_frame_index as i32;
    let gf_update_type: i32 = (*(*cpi).ppi).gf_group.update_type[gf_group_index as usize] as i32;
    return (frame_is_intra_only(&(*cpi).common) == 0
        && !(gf_update_type == INTNL_OVERLAY_UPDATE as i32
            || gf_update_type == OVERLAY_UPDATE as i32)) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_set_high_precision_mv(
    cpi: *mut AV1_COMP,
    allow_high_precision_mv: i32,
    cur_frame_force_integer_mv: i32,
) {
    let mv_costs: *mut MvCosts = (*cpi).td.mb.mv_costs;
    if mv_costs.is_null() {
        return;
    }
    (*cpi).common.features.allow_high_precision_mv =
        allow_high_precision_mv != 0 && cur_frame_force_integer_mv == 0;
    let copy_hp: i32 = (*cpi).common.features.allow_high_precision_mv as i32;
    (*mv_costs).nmv_cost[0] = &raw mut *(*((*mv_costs).nmv_cost_alloc).as_mut_ptr().offset(0))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    (*mv_costs).nmv_cost[1] = &raw mut *(*((*mv_costs).nmv_cost_alloc).as_mut_ptr().offset(1))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    (*mv_costs).nmv_cost_hp[0] = &raw mut *(*((*mv_costs).nmv_cost_hp_alloc).as_mut_ptr().offset(0))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    (*mv_costs).nmv_cost_hp[1] = &raw mut *(*((*mv_costs).nmv_cost_hp_alloc).as_mut_ptr().offset(1))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    (*mv_costs).mv_cost_stack = if copy_hp != 0 {
        ((*mv_costs).nmv_cost_hp).as_mut_ptr()
    } else {
        ((*mv_costs).nmv_cost).as_mut_ptr()
    };
}
#[inline]
unsafe extern "C-unwind" fn check_reset_rc_flag(cpi: *mut AV1_COMP) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    if (*cpi).common.current_frame.frame_number > (*cpi).svc.number_spatial_layers as u32 {
        if (*(*cpi).ppi).use_svc != 0 {
            av1_svc_check_reset_layer_rc_flag(cpi as *mut AV1_COMP);
        } else if (*rc).avg_frame_bandwidth / 3 > (*rc).prev_avg_frame_bandwidth >> 1
            || (*rc).avg_frame_bandwidth < (*rc).prev_avg_frame_bandwidth >> 1
        {
            (*rc).rc_1_frame = 0;
            (*rc).rc_2_frame = 0;
            (*p_rc).bits_off_target = (*p_rc).optimal_buffer_level;
            (*p_rc).buffer_level = (*p_rc).optimal_buffer_level;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn set_primary_rc_buffer_sizes(
    oxcf: *const AV1EncoderConfig,
    ppi: *mut AV1_PRIMARY,
) {
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*ppi).p_rc;
    let rc_cfg: *const RateControlCfg = &(*oxcf).rc_cfg;
    let bandwidth: i64 = (*rc_cfg).target_bandwidth;
    let starting: i64 = (*rc_cfg).starting_buffer_level_ms;
    let optimal: i64 = (*rc_cfg).optimal_buffer_level_ms;
    let maximum: i64 = (*rc_cfg).maximum_buffer_size_ms;
    (*p_rc).starting_buffer_level = starting * bandwidth / 1000 as i64;
    (*p_rc).optimal_buffer_level = if optimal == 0 as i64 {
        bandwidth / 8 as i64
    } else {
        optimal * bandwidth / 1000 as i64
    };
    (*p_rc).maximum_buffer_size = if maximum == 0 as i64 {
        bandwidth / 8 as i64
    } else {
        maximum * bandwidth / 1000 as i64
    };
    (*p_rc).bits_off_target = if (*p_rc).bits_off_target < (*p_rc).maximum_buffer_size {
        (*p_rc).bits_off_target
    } else {
        (*p_rc).maximum_buffer_size
    };
    (*p_rc).buffer_level = if (*p_rc).buffer_level < (*p_rc).maximum_buffer_size {
        (*p_rc).buffer_level
    } else {
        (*p_rc).maximum_buffer_size
    };
}
#[inline]
unsafe extern "C-unwind" fn config_target_level(
    cpi: *mut AV1_COMP,
    target_level: AV1_LEVEL,
    tier: i32,
) {
    let oxcf: *mut AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let seq_params: *mut SequenceHeader = (*cpi).common.seq_params;
    let tile_cfg: *mut TileConfig = &raw mut (*oxcf).tile_cfg;
    let rc_cfg: *mut RateControlCfg = &raw mut (*oxcf).rc_cfg;
    let profile: BITSTREAM_PROFILE = (*seq_params).profile;
    let level_bitrate_limit: f64 =
        av1_get_max_bitrate_for_level(target_level, tier, profile) as f64;
    let max_bitrate: i64 = (level_bitrate_limit * 0.70f64) as i64;
    (*rc_cfg).target_bandwidth = if (*rc_cfg).target_bandwidth < max_bitrate {
        (*rc_cfg).target_bandwidth
    } else {
        max_bitrate
    };
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let stats: *mut FIRSTPASS_STATS = (*(*twopass).stats_buf_ctx).total_stats;
    if !stats.is_null() {
        (*(*cpi).ppi).twopass.bits_left =
            ((*stats).duration * (*rc_cfg).target_bandwidth as f64 / 10000000.0f64) as i64;
    }
    (*rc_cfg).over_shoot_pct = 0;
    (*rc_cfg).worst_allowed_q = 255;
    let mut max_tiles: i32 = 0;
    let mut max_tile_cols: i32 = 0;
    av1_get_max_tiles_for_level(target_level, &raw mut max_tiles, &raw mut max_tile_cols);
    while (*tile_cfg).tile_columns > 0 && 1 << (*tile_cfg).tile_columns > max_tile_cols {
        (*tile_cfg).tile_columns -= 1;
    }
    let tile_cols: i32 = 1 << (*tile_cfg).tile_columns;
    while (*tile_cfg).tile_rows > 0 && tile_cols * (1 << (*tile_cfg).tile_rows) > max_tiles {
        (*tile_cfg).tile_rows -= 1;
    }
    let still_picture: i32 = (*seq_params).still_picture as i32;
    let min_cr: f64 = av1_get_min_cr_for_level(target_level, tier, still_picture) as f64;
    (*rc_cfg).min_cr = if (*rc_cfg).min_cr > (min_cr * 100 as f64) as u32 {
        (*rc_cfg).min_cr
    } else {
        (min_cr * 100 as f64) as u32
    };
}
#[inline]
unsafe extern "C-unwind" fn recode_loop_test(
    cpi: *mut AV1_COMP,
    high_limit: i32,
    low_limit: i32,
    q: i32,
    maxq: i32,
    minq: i32,
) -> i32 {
    let rc: *const RATE_CONTROL = &raw mut (*cpi).rc;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let frame_is_kfgfarf: i32 = frame_is_kf_gf_arf(cpi) as i32;
    let mut force_recode: i32 = 0;
    if (*rc).projected_frame_size >= (*rc).max_frame_bandwidth
        || (*cpi).sf.hl_sf.recode_loop as i32 == ALLOW_RECODE as i32
        || frame_is_kfgfarf != 0
            && (*cpi).sf.hl_sf.recode_loop as i32 == ALLOW_RECODE_KFARFGF as i32
    {
        if (*rc).projected_frame_size > high_limit && q < maxq
            || (*rc).projected_frame_size < low_limit && q > minq
        {
            force_recode = 1;
        } else if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CQ as i32 as u32 {
            if q > (*oxcf).rc_cfg.cq_level
                && ((*rc).projected_frame_size as i64)
                    < (*rc).this_frame_target as i64 * 7 as i64 >> 3
            {
                force_recode = 1;
            }
        }
    }
    return force_recode;
}
#[inline]
unsafe extern "C-unwind" fn get_regulated_q_overshoot(
    cpi: *mut AV1_COMP,
    is_encode_stage: i32,
    q_low: i32,
    q_high: i32,
    top_index: i32,
    bottom_index: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let rc: *const RATE_CONTROL = &raw mut (*cpi).rc;
    av1_rc_update_rate_correction_factors(
        cpi as *mut AV1_COMP,
        is_encode_stage,
        (*cm).width,
        (*cm).height,
    );
    let mut q_regulated: i32 = av1_rc_regulate_q(
        cpi,
        (*rc).this_frame_target,
        bottom_index,
        if q_high > top_index {
            q_high
        } else {
            top_index
        },
        (*cm).width,
        (*cm).height,
    );
    let mut retries: i32 = 0;
    while q_regulated < q_low && retries < 10 {
        av1_rc_update_rate_correction_factors(
            cpi as *mut AV1_COMP,
            is_encode_stage,
            (*cm).width,
            (*cm).height,
        );
        q_regulated = av1_rc_regulate_q(
            cpi,
            (*rc).this_frame_target,
            bottom_index,
            if q_high > top_index {
                q_high
            } else {
                top_index
            },
            (*cm).width,
            (*cm).height,
        );
        retries += 1;
    }
    return q_regulated;
}
#[inline]
unsafe extern "C-unwind" fn get_regulated_q_undershoot(
    cpi: *mut AV1_COMP,
    is_encode_stage: i32,
    q_high: i32,
    top_index: i32,
    bottom_index: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let rc: *const RATE_CONTROL = &raw mut (*cpi).rc;
    av1_rc_update_rate_correction_factors(
        cpi as *mut AV1_COMP,
        is_encode_stage,
        (*cm).width,
        (*cm).height,
    );
    let mut q_regulated: i32 = av1_rc_regulate_q(
        cpi,
        (*rc).this_frame_target,
        bottom_index,
        top_index,
        (*cm).width,
        (*cm).height,
    );
    let mut retries: i32 = 0;
    while q_regulated > q_high && retries < 10 {
        av1_rc_update_rate_correction_factors(
            cpi as *mut AV1_COMP,
            is_encode_stage,
            (*cm).width,
            (*cm).height,
        );
        q_regulated = av1_rc_regulate_q(
            cpi,
            (*rc).this_frame_target,
            bottom_index,
            top_index,
            (*cm).width,
            (*cm).height,
        );
        retries += 1;
    }
    return q_regulated;
}
#[inline]
unsafe extern "C-unwind" fn recode_loop_update_q(
    cpi: *mut AV1_COMP,
    loop_0: *mut i32,
    q: *mut i32,
    q_low: *mut i32,
    q_high: *mut i32,
    top_index: i32,
    bottom_index: i32,
    undershoot_seen: *mut i32,
    overshoot_seen: *mut i32,
    low_cr_seen: *mut i32,
    loop_count: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let rc_cfg: *const RateControlCfg = &raw mut (*cpi).oxcf.rc_cfg;
    *loop_0 = 0;
    if (*rc).is_src_frame_alt_ref != 0 && (*rc).projected_frame_size < (*rc).max_frame_bandwidth {
        return;
    }
    let min_cr: i32 = (*rc_cfg).min_cr as i32;
    if min_cr > 0 {
        let compression_ratio: f64 =
            av1_get_compression_ratio(cm, ((*rc).projected_frame_size >> 3) as usize) as f64;
        let target_cr: f64 = min_cr as f64 / 100.0f64;
        if compression_ratio < target_cr {
            *low_cr_seen = 1;
            if *q < (*rc).worst_quality {
                let cr_ratio: f64 = target_cr / compression_ratio;
                let projected_q: i32 = if *q + 1 > (*q as f64 * cr_ratio * cr_ratio) as i32 {
                    *q + 1
                } else {
                    (*q as f64 * cr_ratio * cr_ratio) as i32
                };
                *q = if (if projected_q < *q + 32 {
                    projected_q
                } else {
                    *q + 32
                }) < (*rc).worst_quality
                {
                    if projected_q < *q + 32 {
                        projected_q
                    } else {
                        *q + 32
                    }
                } else {
                    (*rc).worst_quality
                };
                *q_low = if *q > *q_low { *q } else { *q_low };
                *q_high = if *q > *q_high { *q } else { *q_high };
                *loop_0 = 1;
            }
        }
        if *low_cr_seen != 0 {
            return;
        }
    }
    if (*(*cpi).ppi).level_params.keep_level_stats != 0 && is_stat_generation_stage(cpi) == 0 {
        if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
            && (*(*cpi).ppi).gf_group.refbuf_state[(*cpi).gf_frame_index as usize] as i32
                == REFBUF_RESET as i32
        {
            av1_init_level_info(cpi as *mut AV1_COMP);
        }
        let level_params: *const AV1LevelParams = &raw mut (*(*cpi).ppi).level_params;
        let level_info: *const AV1LevelInfo = (*level_params).level_info[0];
        let decoder_models: *const DECODER_MODEL = ((*level_info).decoder_models).as_ptr();
        let target_level: AV1_LEVEL = (*level_params).target_seq_level_idx[0];
        if (target_level as i32) < SEQ_LEVELS as i32
            && (*decoder_models.offset(target_level as isize)).status as i32
                == DECODER_MODEL_OK as i32
        {
            let status: DECODER_MODEL_STATUS = av1_decoder_model_try_smooth_buf(
                cpi,
                (*rc).projected_frame_size as usize,
                &*decoder_models.offset(target_level as isize),
            );
            if (status as i32 == SMOOTHING_BUFFER_UNDERFLOW as i32
                || status as i32 == SMOOTHING_BUFFER_OVERFLOW as i32)
                && *q < (*rc).worst_quality
            {
                *q = if (*q + 10) < (*rc).worst_quality {
                    *q + 10
                } else {
                    (*rc).worst_quality
                };
                *q_low = if *q > *q_low { *q } else { *q_low };
                *q_high = if *q > *q_high { *q } else { *q_high };
                *loop_0 = 1;
                return;
            }
        }
    }
    if (*rc_cfg).mode as u32 == AOM_Q as i32 as u32 {
        return;
    }
    let last_q: i32 = *q;
    let mut frame_over_shoot_limit: i32 = 0;
    let mut frame_under_shoot_limit: i32 = 0;
    av1_rc_compute_frame_size_bounds(
        cpi,
        (*rc).this_frame_target,
        &raw mut frame_under_shoot_limit,
        &raw mut frame_over_shoot_limit,
    );
    if frame_over_shoot_limit == 0 {
        frame_over_shoot_limit = 1;
    }
    if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        && (*p_rc).this_key_frame_forced != 0
        && (*rc).projected_frame_size < (*rc).max_frame_bandwidth
    {
        let mut kf_err: i64 = 0;
        let high_err_target: i64 = (*cpi).ambient_err;
        let low_err_target: i64 = (*cpi).ambient_err >> 1;
        if (*(*cm).seq_params).use_highbitdepth != 0 {
            kf_err = aom_highbd_get_y_sse((*cpi).source, &raw mut (*(*cm).cur_frame).buf);
        } else {
            kf_err = aom_get_y_sse((*cpi).source, &raw mut (*(*cm).cur_frame).buf);
        }
        kf_err += (kf_err == 0) as i32 as i64;
        if kf_err > high_err_target && (*rc).projected_frame_size <= frame_over_shoot_limit
            || kf_err > low_err_target && (*rc).projected_frame_size <= frame_under_shoot_limit
        {
            *q_high = if *q - 1 > *q_low { *q - 1 } else { *q_low };
            *q = (*q as i64 * high_err_target / kf_err) as i32;
            *q = if *q < *q_high + *q_low >> 1 {
                *q
            } else {
                *q_high + *q_low >> 1
            };
        } else if kf_err < low_err_target && (*rc).projected_frame_size >= frame_under_shoot_limit {
            *q_low = if (*q + 1) < *q_high { *q + 1 } else { *q_high };
            *q = (*q as i64 * low_err_target / kf_err) as i32;
            *q = if *q < *q_high + *q_low + 1 >> 1 {
                *q
            } else {
                *q_high + *q_low + 1 >> 1
            };
        }
        *q = clamp(*q, *q_low, *q_high);
        *loop_0 = (*q != last_q) as i32;
        return;
    }
    if recode_loop_test(
        cpi,
        frame_over_shoot_limit,
        frame_under_shoot_limit,
        *q,
        if *q_high > top_index {
            *q_high
        } else {
            top_index
        },
        bottom_index,
    ) != 0
    {
        if (*rc).projected_frame_size > (*rc).this_frame_target {
            if *q == *q_high && (*rc).projected_frame_size >= (*rc).max_frame_bandwidth {
                let q_val_high_current: f64 =
                    av1_convert_qindex_to_q(*q_high, (*(*cm).seq_params).bit_depth) as f64;
                let q_val_high_new: f64 = q_val_high_current
                    * ((*rc).projected_frame_size as f64 / (*rc).max_frame_bandwidth as f64);
                *q_high = av1_find_qindex(
                    q_val_high_new,
                    (*(*cm).seq_params).bit_depth,
                    (*rc).best_quality,
                    (*rc).worst_quality,
                );
            }
            *q_low = if (*q + 1) < *q_high { *q + 1 } else { *q_high };
            if *undershoot_seen != 0
                || loop_count > 2
                || loop_count == 2 && frame_is_intra_only(cm) == 0
            {
                av1_rc_update_rate_correction_factors(
                    cpi as *mut AV1_COMP,
                    1,
                    (*cm).width,
                    (*cm).height,
                );
                *q = (*q_high + *q_low + 1) / 2;
            } else if loop_count == 2 && frame_is_intra_only(cm) != 0 {
                let q_mid: i32 = (*q_high + *q_low + 1) / 2;
                let q_regulated: i32 =
                    get_regulated_q_overshoot(cpi, 1, *q_low, *q_high, top_index, bottom_index)
                        as i32;
                *q = (q_mid + q_regulated + 1) / 2;
            } else {
                *q = get_regulated_q_overshoot(cpi, 1, *q_low, *q_high, top_index, bottom_index);
            }
            *overshoot_seen = 1;
        } else {
            *q_high = if *q - 1 > *q_low { *q - 1 } else { *q_low };
            if *overshoot_seen != 0
                || loop_count > 2
                || loop_count == 2 && frame_is_intra_only(cm) == 0
            {
                av1_rc_update_rate_correction_factors(
                    cpi as *mut AV1_COMP,
                    1,
                    (*cm).width,
                    (*cm).height,
                );
                *q = (*q_high + *q_low) / 2;
            } else if loop_count == 2 && frame_is_intra_only(cm) != 0 {
                let q_mid_0: i32 = (*q_high + *q_low) / 2;
                let q_regulated_0: i32 =
                    get_regulated_q_undershoot(cpi, 1, *q_high, top_index, bottom_index) as i32;
                *q = (q_mid_0 + q_regulated_0) / 2;
                if (*rc_cfg).mode as u32 == AOM_CQ as i32 as u32 && q_regulated_0 < *q_low {
                    *q_low = *q;
                }
            } else {
                *q = get_regulated_q_undershoot(cpi, 1, *q_high, top_index, bottom_index);
                if (*rc_cfg).mode as u32 == AOM_CQ as i32 as u32 && *q < *q_low {
                    *q_low = *q;
                }
            }
            *undershoot_seen = 1;
        }
        *q = clamp(*q, *q_low, *q_high);
    }
    *loop_0 = (*q != last_q) as i32;
}
pub const DEFAULT_EXPLICIT_ORDER_HINT_BITS: i32 = 7;
#[inline]
unsafe extern "C-unwind" fn Scale2Ratio(mode: AOM_SCALING_MODE, hr: *mut i32, hs: *mut i32) {
    match mode as u32 {
        0 => {
            *hr = 1;
            *hs = 1;
        }
        1 => {
            *hr = 4;
            *hs = 5;
        }
        2 => {
            *hr = 3;
            *hs = 5;
        }
        3 => {
            *hr = 3;
            *hs = 4;
        }
        4 => {
            *hr = 1;
            *hs = 4;
        }
        5 => {
            *hr = 1;
            *hs = 8;
        }
        6 => {
            *hr = 1;
            *hs = 2;
        }
        7 => {
            *hr = 2;
            *hs = 3;
        }
        8 => {
            *hr = 1;
            *hs = 3;
        }
        _ => {
            *hr = 1;
            *hs = 1;
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    153 as u32,
                    (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                        *b"Scale2Ratio\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
unsafe extern "C-unwind" fn check_seg_range(seg_data: *mut i32, range: i32) -> i32 {
    let mut i: i32 = 0;
    while i < 8 {
        if *seg_data.offset(i as isize) > range || *seg_data.offset(i as isize) < -range {
            return 0;
        }
        i += 1;
    }
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_roi_map")]
pub unsafe extern "C-unwind" fn av1_set_roi_map(
    cpi: *mut AV1_COMP,
    map: *mut u8,
    rows: u32,
    cols: u32,
    delta_q: *mut i32,
    delta_lf: *mut i32,
    skip: *mut i32,
    ref_frame: *mut i32,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let roi: *mut aom_roi_map_t = &raw mut (*cpi).roi;
    let range: i32 = 63;
    let ref_frame_range: i32 = REF_FRAMES as i32 as i32;
    let skip_range: i32 = 1;
    let frame_rows: i32 = (*cpi).common.mi_params.mi_rows;
    let frame_cols: i32 = (*cpi).common.mi_params.mi_cols;
    if frame_rows != rows as i32 || frame_cols != cols as i32 {
        return AOM_CODEC_INVALID_PARAM as i32;
    }
    if check_seg_range(delta_q, range) == 0
        || check_seg_range(delta_lf, range) == 0
        || check_seg_range(ref_frame, ref_frame_range) == 0
        || check_seg_range(skip, skip_range) == 0
    {
        return AOM_CODEC_INVALID_PARAM as i32;
    }
    if map.is_null()
        || *delta_q.offset(0)
            | *delta_q.offset(1)
            | *delta_q.offset(2)
            | *delta_q.offset(3)
            | *delta_q.offset(4)
            | *delta_q.offset(5)
            | *delta_q.offset(6)
            | *delta_q.offset(7)
            | *delta_lf.offset(0)
            | *delta_lf.offset(1)
            | *delta_lf.offset(2)
            | *delta_lf.offset(3)
            | *delta_lf.offset(4)
            | *delta_lf.offset(5)
            | *delta_lf.offset(6)
            | *delta_lf.offset(7)
            | *skip.offset(0)
            | *skip.offset(1)
            | *skip.offset(2)
            | *skip.offset(3)
            | *skip.offset(4)
            | *skip.offset(5)
            | *skip.offset(6)
            | *skip.offset(7)
            == 0
            && (*ref_frame.offset(0) == -1
                && *ref_frame.offset(1) == -1
                && *ref_frame.offset(2) == -1
                && *ref_frame.offset(3) == -1
                && *ref_frame.offset(4) == -1
                && *ref_frame.offset(5) == -1
                && *ref_frame.offset(6) == -1
                && *ref_frame.offset(7) == -1)
    {
        av1_disable_segmentation(&raw mut (*cm).seg);
        (*cpi).roi.enabled = 0 as u8;
        return AOM_CODEC_OK as i32;
    }
    if !((*roi).roi_map).is_null() {
        aom_free((*roi).roi_map as *mut core::ffi::c_void);
        (*roi).roi_map = 0 as *mut u8;
    }
    (*roi).roi_map = aom_malloc(rows.wrapping_mul(cols) as usize) as *mut u8;
    if ((*roi).roi_map).is_null() {
        return AOM_CODEC_MEM_ERROR as i32;
    }
    memcpy(
        (*roi).roi_map as *mut core::ffi::c_void,
        map as *const core::ffi::c_void,
        rows.wrapping_mul(cols) as usize,
    );
    memcpy(
        &raw mut (*roi).delta_q as *mut [i32; 8] as *mut core::ffi::c_void,
        delta_q as *const core::ffi::c_void,
        (MAX_SEGMENTS as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    memcpy(
        &raw mut (*roi).delta_lf as *mut [i32; 8] as *mut core::ffi::c_void,
        delta_lf as *const core::ffi::c_void,
        (MAX_SEGMENTS as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    memcpy(
        &raw mut (*roi).skip as *mut [i32; 8] as *mut core::ffi::c_void,
        skip as *const core::ffi::c_void,
        (MAX_SEGMENTS as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    memcpy(
        &raw mut (*roi).ref_frame as *mut [i32; 8] as *mut core::ffi::c_void,
        ref_frame as *const core::ffi::c_void,
        (MAX_SEGMENTS as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    (*roi).enabled = 1 as u8;
    (*roi).rows = rows;
    (*roi).cols = cols;
    return AOM_CODEC_OK as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_active_map")]
pub unsafe extern "C-unwind" fn av1_set_active_map(
    cpi: *mut AV1_COMP,
    new_map_16x16: *mut u8,
    rows: i32,
    cols: i32,
) -> i32 {
    let mi_params: *const CommonModeInfoParams = &raw mut (*cpi).common.mi_params;
    if rows == (*mi_params).mb_rows && cols == (*mi_params).mb_cols {
        let active_map_4x4: *mut u8 = (*cpi).active_map.map;
        let mi_rows: i32 = (*mi_params).mi_rows;
        let mi_cols: i32 = (*mi_params).mi_cols;
        (*cpi).active_map.update = 0;
        (*cpi).rc.percent_blocks_inactive = 0;
        if cfg!(debug_assertions) as i32 != 0 && !(mi_rows % 2 == 0 && mi_rows > 0) {
            crate::platform::ferrisma_assert_fail(
                b"mi_rows % 2 == 0 && mi_rows > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
                234 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"av1_set_active_map\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(mi_cols % 2 == 0 && mi_cols > 0) {
            crate::platform::ferrisma_assert_fail(
                b"mi_cols % 2 == 0 && mi_cols > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
                235 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"av1_set_active_map\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if !new_map_16x16.is_null() {
            let mut num_samples: i32 = 0;
            let mut num_blocks_inactive: i32 = 0;
            let mut r: i32 = 0;
            while r < mi_rows {
                let mut c: i32 = 0;
                while c < mi_cols {
                    let val: u8 = (if *new_map_16x16.offset(((r >> 2) * cols + (c >> 2)) as isize)
                        as i32
                        != 0
                    {
                        AM_SEGMENT_ID_ACTIVE
                    } else {
                        AM_SEGMENT_ID_INACTIVE
                    }) as u8;
                    num_samples += 1;
                    if val as i32 == AM_SEGMENT_ID_INACTIVE {
                        num_blocks_inactive += 1;
                    }
                    let row_max: i32 = if 4 < mi_rows - r { 4 } else { mi_rows - r };
                    let col_max: i32 = if 4 < mi_cols - c { 4 } else { mi_cols - c };
                    let mut x: i32 = 0;
                    while x < row_max {
                        let mut y: i32 = 0;
                        while y < col_max {
                            *active_map_4x4.offset(((r + x) * mi_cols + (c + y)) as isize) =
                                val as u8;
                            y += 1;
                        }
                        x += 1;
                    }
                    c += 4;
                }
                r += 4;
            }
            (*cpi).active_map.enabled = 1;
            (*cpi).active_map.update = 1;
            if cfg!(debug_assertions) as i32 != 0 && num_samples == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"num_samples\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    257 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_set_active_map\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*cpi).rc.percent_blocks_inactive = num_blocks_inactive * 100 / num_samples;
        }
        return 0;
    }
    return -1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_active_map")]
pub unsafe extern "C-unwind" fn av1_get_active_map(
    cpi: *mut AV1_COMP,
    new_map_16x16: *mut u8,
    rows: i32,
    cols: i32,
) -> i32 {
    let mi_params: *const CommonModeInfoParams = &raw mut (*cpi).common.mi_params;
    if rows == (*mi_params).mb_rows && cols == (*mi_params).mb_cols && !new_map_16x16.is_null() {
        let seg_map_8x8: *mut u8 = (*cpi).enc_seg.map as *mut u8;
        let mi_rows: i32 = (*mi_params).mi_rows;
        let mi_cols: i32 = (*mi_params).mi_cols;
        let row_scale: i32 = mi_size_high_log2[BLOCK_16X16 as i32 as usize] as i32;
        let col_scale: i32 = mi_size_wide_log2[BLOCK_16X16 as i32 as usize] as i32;
        if cfg!(debug_assertions) as i32 != 0 && !(mi_rows % 2 == 0) {
            crate::platform::ferrisma_assert_fail(
                b"mi_rows % 2 == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
                277 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"av1_get_active_map\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(mi_cols % 2 == 0) {
            crate::platform::ferrisma_assert_fail(
                b"mi_cols % 2 == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
                278 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"av1_get_active_map\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        memset(
            new_map_16x16 as *mut core::ffi::c_void,
            ((*cpi).active_map.enabled == 0) as i32,
            (rows * cols) as usize,
        );
        if (*cpi).active_map.enabled != 0 {
            let mut r: i32 = 0;
            while r < mi_rows >> row_scale {
                let mut c: i32 = 0;
                while c < mi_cols >> col_scale {
                    let mut temp: u8 = 0 as u8;
                    temp = (temp as i32
                        | (*seg_map_8x8.offset(((2 * r + 0) * mi_cols + (2 * c + 0)) as isize)
                            as i32
                            != AM_SEGMENT_ID_INACTIVE) as i32) as u8;
                    temp = (temp as i32
                        | (*seg_map_8x8.offset(((2 * r + 0) * mi_cols + (2 * c + 1)) as isize)
                            as i32
                            != AM_SEGMENT_ID_INACTIVE) as i32) as u8;
                    temp = (temp as i32
                        | (*seg_map_8x8.offset(((2 * r + 1) * mi_cols + (2 * c + 0)) as isize)
                            as i32
                            != AM_SEGMENT_ID_INACTIVE) as i32) as u8;
                    temp = (temp as i32
                        | (*seg_map_8x8.offset(((2 * r + 1) * mi_cols + (2 * c + 1)) as isize)
                            as i32
                            != AM_SEGMENT_ID_INACTIVE) as i32) as u8;
                    let fresh4 = &raw mut *new_map_16x16.offset((r * cols + c) as isize);
                    *fresh4 = (*fresh4 as i32 | temp as i32) as u8;
                    c += 1;
                }
                r += 1;
            }
        }
        return 0;
    }
    return -1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_initialize_enc")]
pub unsafe extern "C-unwind" fn av1_initialize_enc(usage: u32, end_usage: aom_rc_mode) {
    let is_allintra: bool = usage == ALLINTRA as i32 as u32;
    av1_rtcd();
    aom_dsp_rtcd();
    aom_scale_rtcd();
    av1_init_intra_predictors();
    av1_init_me_luts();
    if !is_allintra {
        av1_init_wedge_masks();
    }
    if !is_allintra || end_usage as u32 != AOM_Q as i32 as u32 {
        av1_rc_init_minq_luts();
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_new_framerate")]
pub unsafe extern "C-unwind" fn av1_new_framerate(cpi: *mut AV1_COMP, framerate: f64) {
    (*cpi).framerate = if framerate < 0.1f64 {
        30 as f64
    } else {
        framerate
    };
    av1_rc_update_framerate(
        cpi as *mut AV1_COMP,
        (*cpi).common.width,
        (*cpi).common.height,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_compression_ratio"
)]
pub unsafe extern "C-unwind" fn av1_get_compression_ratio(
    cm: *const AV1_COMMON,
    mut encoded_frame_size: usize,
) -> f64 {
    let upscaled_width: i32 = (*cm).superres_upscaled_width;
    let height: i32 = (*cm).height;
    let luma_pic_size: i64 = upscaled_width as i64 * height as i64;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let profile: BITSTREAM_PROFILE = (*seq_params).profile;
    let pic_size_profile_factor: i32 = if profile as i32 == PROFILE_0 as i32 {
        15
    } else if profile as i32 == PROFILE_1 as i32 {
        30
    } else {
        36
    };
    encoded_frame_size = if encoded_frame_size > 129 as usize {
        encoded_frame_size.wrapping_sub(128 as usize)
    } else {
        1 as usize
    };
    let uncompressed_frame_size: i64 = luma_pic_size * pic_size_profile_factor as i64 >> 3;
    return uncompressed_frame_size as f64 / encoded_frame_size as f64;
}
unsafe extern "C-unwind" fn auto_tile_size_balancing(
    cm: *mut AV1_COMMON,
    num_sbs: i32,
    num_tiles_lg: i32,
    tile_col_row: i32,
) {
    let tiles: *mut CommonTileParams = &raw mut (*cm).tiles;
    let mut i: i32 = 0;
    let mut start_sb: i32 = 0;
    let mut size_sb: i32 = num_sbs >> num_tiles_lg;
    let res_sbs: i32 = num_sbs - (size_sb << num_tiles_lg);
    let num_tiles: i32 = 1 << num_tiles_lg;
    let inc_index: i32 = num_tiles - res_sbs;
    (*tiles).uniform_spacing = 0;
    let max_size_sb: i32 = if tile_col_row != 0 {
        (*tiles).max_width_sb
    } else {
        (*tiles).max_height_sb
    };
    i = 0;
    start_sb = 0;
    while start_sb < num_sbs && i < MAX_TILE_COLS {
        if i == inc_index {
            size_sb += 1;
        }
        if tile_col_row != 0 {
            (*tiles).col_start_sb[i as usize] = start_sb;
        } else {
            (*tiles).row_start_sb[i as usize] = start_sb;
        }
        start_sb += if size_sb < max_size_sb {
            size_sb
        } else {
            max_size_sb
        };
        i += 1;
    }
    if tile_col_row != 0 {
        (*tiles).cols = i;
        (*tiles).col_start_sb[i as usize] = num_sbs;
    } else {
        (*tiles).rows = i;
        (*tiles).row_start_sb[i as usize] = num_sbs;
    };
}
unsafe extern "C-unwind" fn set_tile_info(cm: *mut AV1_COMMON, tile_cfg: *const TileConfig) {
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let tiles: *mut CommonTileParams = &raw mut (*cm).tiles;
    let mut i: i32 = 0;
    let mut start_sb: i32 = 0;
    av1_get_tile_limits(cm as *mut AV1Common);
    let mut sb_cols: i32 = (*mi_params).mi_cols + (1 << (*seq_params).mib_size_log2) - 1
        >> (*seq_params).mib_size_log2;
    if (*tile_cfg).tile_width_count == 0 || (*tile_cfg).tile_height_count == 0 {
        (*tiles).uniform_spacing = 1;
        (*tiles).log2_cols = if (*tile_cfg).tile_columns > (*tiles).min_log2_cols {
            (*tile_cfg).tile_columns
        } else {
            (*tiles).min_log2_cols
        };
        sb_cols = coded_to_superres_mi(sb_cols, (*cm).superres_scale_denominator as i32);
        let mut min_log2_cols: i32 = 0;
        while (*tiles).max_width_sb << min_log2_cols <= sb_cols {
            min_log2_cols += 1;
        }
        (*tiles).log2_cols = if (*tiles).log2_cols > min_log2_cols {
            (*tiles).log2_cols
        } else {
            min_log2_cols
        };
        (*tiles).log2_cols = if (*tiles).log2_cols < (*tiles).max_log2_cols {
            (*tiles).log2_cols
        } else {
            (*tiles).max_log2_cols
        };
    } else if (*tile_cfg).tile_widths[0] < 0 {
        auto_tile_size_balancing(cm, sb_cols, (*tile_cfg).tile_columns, 1);
    } else {
        let mut size_sb: i32 = 0;
        let mut j: i32 = 0;
        (*tiles).uniform_spacing = 0;
        i = 0;
        start_sb = 0;
        while start_sb < sb_cols && i < MAX_TILE_COLS {
            (*tiles).col_start_sb[i as usize] = start_sb;
            let fresh0 = j;
            j = j + 1;
            size_sb = (*tile_cfg).tile_widths[fresh0 as usize];
            if j >= (*tile_cfg).tile_width_count {
                j = 0;
            }
            start_sb += if size_sb < (*tiles).max_width_sb {
                size_sb
            } else {
                (*tiles).max_width_sb
            };
            i += 1;
        }
        (*tiles).cols = i;
        (*tiles).col_start_sb[i as usize] = sb_cols;
    }
    av1_calculate_tile_cols(
        seq_params as *const SequenceHeader,
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
        tiles as *mut CommonTileParams,
    );
    let sb_rows: i32 = (*mi_params).mi_rows + (1 << (*seq_params).mib_size_log2) - 1
        >> (*seq_params).mib_size_log2;
    if (*tiles).uniform_spacing != 0 {
        (*tiles).log2_rows = if (*tile_cfg).tile_rows > (*tiles).min_log2_rows {
            (*tile_cfg).tile_rows
        } else {
            (*tiles).min_log2_rows
        };
        (*tiles).log2_rows = if (*tiles).log2_rows < (*tiles).max_log2_rows {
            (*tiles).log2_rows
        } else {
            (*tiles).max_log2_rows
        };
    } else if (*tile_cfg).tile_heights[0] < 0 {
        auto_tile_size_balancing(cm, sb_rows, (*tile_cfg).tile_rows, 0);
    } else {
        let mut size_sb_0: i32 = 0;
        let mut j_0: i32 = 0;
        i = 0;
        start_sb = 0;
        while start_sb < sb_rows && i < MAX_TILE_ROWS {
            (*tiles).row_start_sb[i as usize] = start_sb;
            let fresh1 = j_0;
            j_0 = j_0 + 1;
            size_sb_0 = (*tile_cfg).tile_heights[fresh1 as usize];
            if j_0 >= (*tile_cfg).tile_height_count {
                j_0 = 0;
            }
            start_sb += if size_sb_0 < (*tiles).max_height_sb {
                size_sb_0
            } else {
                (*tiles).max_height_sb
            };
            i += 1;
        }
        (*tiles).rows = i;
        (*tiles).row_start_sb[i as usize] = sb_rows;
    }
    av1_calculate_tile_rows(
        seq_params as *const SequenceHeader,
        (*mi_params).mi_rows,
        tiles as *mut CommonTileParams,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_update_frame_size")]
pub unsafe extern "C-unwind" fn av1_update_frame_size(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    let mi_params: *mut CommonModeInfoParams = &raw mut (*cm).mi_params;
    ((*mi_params).set_mb_mi).expect("non-null function pointer")(
        mi_params as *mut CommonModeInfoParams,
        (*cm).width,
        (*cm).height,
        (*cpi).sf.part_sf.default_min_partition_size,
    );
    av1_init_macroblockd(cm, xd);
    if (*(*cpi).ppi).seq_params_locked == 0 {
        set_sb_size(
            (*cm).seq_params,
            av1_select_sb_size(
                &raw mut (*cpi).oxcf,
                (*cm).width,
                (*cm).height,
                (*(*cpi).ppi).number_spatial_layers as i32,
            ),
        );
    }
    set_tile_info(cm, &raw mut (*cpi).oxcf.tile_cfg);
}
#[inline]
extern "C-unwind" fn does_level_match(
    width: i32,
    height: i32,
    fps: f64,
    lvl_width: i32,
    lvl_height: i32,
    lvl_fps: f64,
    lvl_dim_mult: i32,
) -> i32 {
    let lvl_luma_pels: i64 = lvl_width as i64 * lvl_height as i64;
    let lvl_display_sample_rate: f64 = lvl_luma_pels as f64 * lvl_fps;
    let luma_pels: i64 = width as i64 * height as i64;
    let display_sample_rate: f64 = luma_pels as f64 * fps;
    return (luma_pels <= lvl_luma_pels
        && display_sample_rate <= lvl_display_sample_rate
        && width <= lvl_width * lvl_dim_mult
        && height <= lvl_height * lvl_dim_mult) as i32;
}
unsafe extern "C-unwind" fn set_bitstream_level_tier(
    ppi: *mut AV1_PRIMARY,
    width: i32,
    height: i32,
    init_framerate: f64,
) {
    let seq_params: *mut SequenceHeader = &raw mut (*ppi).seq_params;
    let level_params: *const AV1LevelParams = &raw mut (*ppi).level_params;
    let mut level: AV1_LEVEL = SEQ_LEVEL_MAX as i32 as AV1_LEVEL;
    if does_level_match(width, height, init_framerate, 512, 288, 30.0f64, 4) != 0 {
        level = SEQ_LEVEL_2_0 as i32 as AV1_LEVEL;
    } else if does_level_match(width, height, init_framerate, 704, 396, 30.0f64, 4) != 0 {
        level = SEQ_LEVEL_2_1 as i32 as AV1_LEVEL;
    } else if does_level_match(width, height, init_framerate, 1088, 612, 30.0f64, 4) != 0 {
        level = SEQ_LEVEL_3_0 as i32 as AV1_LEVEL;
    } else if does_level_match(width, height, init_framerate, 1376, 774, 30.0f64, 4) != 0 {
        level = SEQ_LEVEL_3_1 as i32 as AV1_LEVEL;
    } else if does_level_match(width, height, init_framerate, 2048, 1152, 30.0f64, 3) != 0 {
        level = SEQ_LEVEL_4_0 as i32 as AV1_LEVEL;
    } else if does_level_match(width, height, init_framerate, 2048, 1152, 60.0f64, 3) != 0 {
        level = SEQ_LEVEL_4_1 as i32 as AV1_LEVEL;
    } else if does_level_match(width, height, init_framerate, 4096, 2176, 30.0f64, 2) != 0 {
        level = SEQ_LEVEL_5_0 as i32 as AV1_LEVEL;
    } else if does_level_match(width, height, init_framerate, 4096, 2176, 60.0f64, 2) != 0 {
        level = SEQ_LEVEL_5_1 as i32 as AV1_LEVEL;
    } else if does_level_match(width, height, init_framerate, 4096, 2176, 120.0f64, 2) != 0 {
        level = SEQ_LEVEL_5_2 as i32 as AV1_LEVEL;
    } else if does_level_match(width, height, init_framerate, 8192, 4352, 30.0f64, 2) != 0 {
        level = SEQ_LEVEL_6_0 as i32 as AV1_LEVEL;
    } else if does_level_match(width, height, init_framerate, 8192, 4352, 60.0f64, 2) != 0 {
        level = SEQ_LEVEL_6_1 as i32 as AV1_LEVEL;
    } else if does_level_match(width, height, init_framerate, 8192, 4352, 120.0f64, 2) != 0 {
        level = SEQ_LEVEL_6_2 as i32 as AV1_LEVEL;
    }
    let mut i: i32 = 0;
    while i < MAX_NUM_OPERATING_POINTS {
        if cfg!(debug_assertions) as i32 != 0
            && !(is_valid_seq_level_idx((*level_params).target_seq_level_idx[i as usize]) != 0
                || (*level_params).target_seq_level_idx[i as usize] as i32
                    == SEQ_LEVEL_KEEP_STATS as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"is_valid_seq_level_idx(level_params->target_seq_level_idx[i]) || level_params->target_seq_level_idx[i] == SEQ_LEVEL_KEEP_STATS\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                    as *const core::ffi::c_char,
                538 as u32,
                (::core::mem::transmute::<
                    [u8; 25],
                    [core::ffi::c_char; 25],
                >(*b"set_bitstream_level_tier\0"))
                    .as_ptr(),
            );
        } else {
        };
        (*seq_params).seq_level_idx[i as usize] =
            (if ((*level_params).target_seq_level_idx[i as usize] as i32) < SEQ_LEVELS as i32
                && (*level_params).target_seq_level_idx[i as usize] as i32 > level as i32
            {
                (*level_params).target_seq_level_idx[i as usize] as i32
            } else {
                level as i32
            }) as AV1_LEVEL;
        (*seq_params).op_params[i as usize].bitrate = av1_max_level_bitrate(
            (*seq_params).profile,
            (*seq_params).seq_level_idx[i as usize] as i32,
            (*seq_params).tier[i as usize] as i32,
        );
        if (*seq_params).op_params[i as usize].bitrate == 0 as i64 {
            aom_internal_error(
                &raw mut (*ppi).error as *mut aom_internal_error_info,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"AV1 does not support this combination of profile, level, and tier.\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        (*seq_params).op_params[i as usize].buffer_size =
            (*seq_params).op_params[i as usize].bitrate;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_svc_seq_params"
)]
pub unsafe extern "C-unwind" fn av1_set_svc_seq_params(ppi: *mut AV1_PRIMARY) {
    let seq: *mut SequenceHeader = &raw mut (*ppi).seq_params;
    if (*seq).operating_points_cnt_minus_1 == 0 {
        (*seq).operating_point_idc[0] = 0;
        (*seq).has_nonzero_operating_point_idc = 0 != 0;
    } else {
        let mut i: i32 = 0;
        if cfg!(debug_assertions) as i32 != 0
            && !((*seq).operating_points_cnt_minus_1
                == ((*ppi).number_spatial_layers)
                    .wrapping_mul((*ppi).number_temporal_layers)
                    .wrapping_sub(1 as u32) as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"seq->operating_points_cnt_minus_1 == (int)(ppi->number_spatial_layers * ppi->number_temporal_layers - 1)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                    as *const core::ffi::c_char,
                573 as u32,
                (::core::mem::transmute::<
                    [u8; 23],
                    [core::ffi::c_char; 23],
                >(*b"av1_set_svc_seq_params\0"))
                    .as_ptr(),
            );
        } else {
        };
        let mut sl: u32 = 0 as u32;
        while sl < (*ppi).number_spatial_layers {
            let mut tl: u32 = 0 as u32;
            while tl < (*ppi).number_temporal_layers {
                (*seq).operating_point_idc[i as usize] =
                    (!(!(0 as u32) << ((*ppi).number_spatial_layers).wrapping_sub(sl)) << 8
                        | !(!(0 as u32) << ((*ppi).number_temporal_layers).wrapping_sub(tl)))
                        as i32;
                if cfg!(debug_assertions) as i32 != 0
                    && !((*seq).operating_point_idc[i as usize] != 0)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"seq->operating_point_idc[i] != 0\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        579 as u32,
                        (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                            *b"av1_set_svc_seq_params\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                i += 1;
                tl = tl.wrapping_add(1);
            }
            sl = sl.wrapping_add(1);
        }
        (*seq).has_nonzero_operating_point_idc = 1 != 0;
    };
}
unsafe extern "C-unwind" fn init_seq_coding_tools(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
    disable_frame_id_numbers: i32,
) {
    let seq: *mut SequenceHeader = &raw mut (*ppi).seq_params;
    let frm_dim_cfg: *const FrameDimensionCfg = &(*oxcf).frm_dim_cfg;
    let tool_cfg: *const ToolCfg = &(*oxcf).tool_cfg;
    (*seq).still_picture =
        (!(*tool_cfg).force_video_mode && (*oxcf).input_cfg.limit == 1 as u32) as i32 as u8;
    (*seq).reduced_still_picture_hdr =
        ((*seq).still_picture as i32 != 0 && !(*tool_cfg).full_still_picture_hdr) as i32 as u8;
    (*seq).force_screen_content_tools = 2 as u8;
    (*seq).force_integer_mv = 2 as u8;
    (*seq).order_hint_info.enable_order_hint = (*tool_cfg).enable_order_hint as i32;
    (*seq).frame_id_numbers_present_flag = ((*seq).reduced_still_picture_hdr == 0
        && !(*oxcf).tile_cfg.enable_large_scale_tile
        && (*tool_cfg).error_resilient_mode as i32 != 0
        && disable_frame_id_numbers == 0) as i32 as u8;
    if (*seq).reduced_still_picture_hdr != 0 {
        (*seq).order_hint_info.enable_order_hint = 0;
        (*seq).force_screen_content_tools = 2 as u8;
        (*seq).force_integer_mv = 2 as u8;
    }
    (*seq).order_hint_info.order_hint_bits_minus_1 =
        if (*seq).order_hint_info.enable_order_hint != 0 {
            DEFAULT_EXPLICIT_ORDER_HINT_BITS - 1
        } else {
            -1
        };
    (*seq).max_frame_width = if (*frm_dim_cfg).forced_max_frame_width != 0 {
        (*frm_dim_cfg).forced_max_frame_width
    } else if (*seq).max_frame_width > (*frm_dim_cfg).width {
        (*seq).max_frame_width
    } else {
        (*frm_dim_cfg).width
    };
    (*seq).max_frame_height = if (*frm_dim_cfg).forced_max_frame_height != 0 {
        (*frm_dim_cfg).forced_max_frame_height
    } else if (*seq).max_frame_height > (*frm_dim_cfg).height {
        (*seq).max_frame_height
    } else {
        (*frm_dim_cfg).height
    };
    (*seq).num_bits_width = if (*seq).max_frame_width > 1 {
        get_msb(((*seq).max_frame_width - 1) as u32) + 1
    } else {
        1
    };
    (*seq).num_bits_height = if (*seq).max_frame_height > 1 {
        get_msb(((*seq).max_frame_height - 1) as u32) + 1
    } else {
        1
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*seq).num_bits_width <= 16) {
        crate::platform::ferrisma_assert_fail(
            b"seq->num_bits_width <= 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            626 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"init_seq_coding_tools\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*seq).num_bits_height <= 16) {
        crate::platform::ferrisma_assert_fail(
            b"seq->num_bits_height <= 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            627 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"init_seq_coding_tools\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*seq).frame_id_length = FRAME_ID_LENGTH;
    (*seq).delta_frame_id_length = DELTA_FRAME_ID_LENGTH;
    (*seq).enable_dual_filter = (*tool_cfg).enable_dual_filter as u8;
    (*seq).order_hint_info.enable_dist_wtd_comp = (*oxcf).comp_type_cfg.enable_dist_wtd_comp as i32;
    (*seq).order_hint_info.enable_dist_wtd_comp &= (*seq).order_hint_info.enable_order_hint;
    (*seq).order_hint_info.enable_ref_frame_mvs = (*tool_cfg).ref_frame_mvs_present as i32;
    (*seq).order_hint_info.enable_ref_frame_mvs &= (*seq).order_hint_info.enable_order_hint;
    (*seq).enable_superres = (*oxcf).superres_cfg.enable_superres as u8;
    (*seq).enable_cdef = (if (*tool_cfg).cdef_control as u32 != CDEF_NONE as i32 as u32 {
        1
    } else {
        0
    }) as u8;
    (*seq).enable_restoration = (*tool_cfg).enable_restoration as u8;
    (*seq).enable_warped_motion = (*oxcf).motion_mode_cfg.enable_warped_motion as u8;
    (*seq).enable_interintra_compound = (*tool_cfg).enable_interintra_comp as u8;
    (*seq).enable_masked_compound = (*oxcf).comp_type_cfg.enable_masked_comp as u8;
    (*seq).enable_intra_edge_filter = (*oxcf).intra_mode_cfg.enable_intra_edge_filter as u8;
    (*seq).enable_filter_intra = (*oxcf).intra_mode_cfg.enable_filter_intra as u8;
    set_bitstream_level_tier(
        ppi,
        (*seq).max_frame_width,
        (*seq).max_frame_height,
        (*oxcf).input_cfg.init_framerate,
    );
    av1_set_svc_seq_params(ppi);
}
unsafe extern "C-unwind" fn init_config_sequence(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
) {
    let seq_params: *mut SequenceHeader = &raw mut (*ppi).seq_params;
    let dec_model_cfg: *const DecoderModelCfg = &(*oxcf).dec_model_cfg;
    let color_cfg: *const ColorCfg = &(*oxcf).color_cfg;
    (*ppi).use_svc = 0;
    (*ppi).number_spatial_layers = 1 as u32;
    (*ppi).number_temporal_layers = 1 as u32;
    (*seq_params).profile = (*oxcf).profile;
    (*seq_params).bit_depth = (*oxcf).tool_cfg.bit_depth;
    (*seq_params).use_highbitdepth = (*oxcf).use_highbitdepth as u8;
    (*seq_params).color_primaries = (*color_cfg).color_primaries;
    (*seq_params).transfer_characteristics = (*color_cfg).transfer_characteristics;
    (*seq_params).matrix_coefficients = (*color_cfg).matrix_coefficients;
    (*seq_params).monochrome = (*oxcf).tool_cfg.enable_monochrome as u8;
    (*seq_params).chroma_sample_position = (*color_cfg).chroma_sample_position;
    (*seq_params).color_range = (*color_cfg).color_range as i32;
    (*seq_params).timing_info_present = (*dec_model_cfg).timing_info_present as i32;
    (*seq_params).timing_info.num_units_in_display_tick =
        (*dec_model_cfg).timing_info.num_units_in_display_tick;
    (*seq_params).timing_info.time_scale = (*dec_model_cfg).timing_info.time_scale;
    (*seq_params).timing_info.equal_picture_interval =
        (*dec_model_cfg).timing_info.equal_picture_interval;
    (*seq_params).timing_info.num_ticks_per_picture =
        (*dec_model_cfg).timing_info.num_ticks_per_picture;
    (*seq_params).display_model_info_present_flag =
        (*dec_model_cfg).display_model_info_present_flag as u8;
    (*seq_params).decoder_model_info_present_flag =
        (*dec_model_cfg).decoder_model_info_present_flag as u8;
    if (*dec_model_cfg).decoder_model_info_present_flag {
        (*seq_params).decoder_model_info.num_units_in_decoding_tick =
            (*dec_model_cfg).num_units_in_decoding_tick;
        (*ppi).buffer_removal_time_present = 1 != 0;
        av1_set_aom_dec_model_info(&raw mut (*seq_params).decoder_model_info);
        av1_set_dec_model_op_parameters(&raw mut *((*seq_params).op_params).as_mut_ptr().offset(0));
    } else if (*seq_params).timing_info_present != 0
        && (*seq_params).timing_info.equal_picture_interval != 0
        && (*seq_params).decoder_model_info_present_flag == 0
    {
        av1_set_resource_availability_parameters(
            &raw mut *((*seq_params).op_params).as_mut_ptr().offset(0),
        );
    } else {
        (*seq_params).op_params[0].initial_display_delay = 10;
    }
    if (*seq_params).monochrome != 0 {
        (*seq_params).subsampling_x = 1;
        (*seq_params).subsampling_y = 1;
    } else if (*seq_params).color_primaries as u32 == AOM_CICP_CP_BT_709 as i32 as u32
        && (*seq_params).transfer_characteristics as u32 == AOM_CICP_TC_SRGB as i32 as u32
        && (*seq_params).matrix_coefficients as u32 == AOM_CICP_MC_IDENTITY as i32 as u32
    {
        (*seq_params).subsampling_x = 0;
        (*seq_params).subsampling_y = 0;
    } else if (*seq_params).profile as i32 == 0 {
        (*seq_params).subsampling_x = 1;
        (*seq_params).subsampling_y = 1;
    } else if (*seq_params).profile as i32 == 1 {
        (*seq_params).subsampling_x = 0;
        (*seq_params).subsampling_y = 0;
    } else if (*seq_params).bit_depth as u32 == AOM_BITS_12 as i32 as u32 {
        (*seq_params).subsampling_x = (*oxcf).input_cfg.chroma_subsampling_x as i32;
        (*seq_params).subsampling_y = (*oxcf).input_cfg.chroma_subsampling_y as i32;
    } else {
        (*seq_params).subsampling_x = 1;
        (*seq_params).subsampling_y = 0;
    }
    av1_change_config_seq(ppi, oxcf, 0 as *mut bool);
}
unsafe extern "C-unwind" fn init_config(cpi: *mut AV1_COMP, oxcf: *const AV1EncoderConfig) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let resize_pending_params: *mut ResizePendingParams = &raw mut (*cpi).resize_pending_params;
    (*cpi).oxcf = *oxcf;
    (*cpi).framerate = (*oxcf).input_cfg.init_framerate;
    (*cm).width = (*oxcf).frm_dim_cfg.width;
    (*cm).height = (*oxcf).frm_dim_cfg.height;
    (*cpi).is_dropped_frame = 0 != 0;
    alloc_compressor_data(cpi as *mut AV1_COMP);
    (*cpi).data_alloc_width = if (*oxcf).frm_dim_cfg.forced_max_frame_width != 0 {
        (*oxcf).frm_dim_cfg.forced_max_frame_width
    } else {
        (*cm).width
    };
    (*cpi).data_alloc_height = if (*oxcf).frm_dim_cfg.forced_max_frame_height != 0 {
        (*oxcf).frm_dim_cfg.forced_max_frame_height
    } else {
        (*cm).height
    };
    (*cpi).frame_size_related_setup_done = 0 != 0;
    (*cpi).td.counts = &raw mut (*cpi).counts;
    (*cpi).svc.number_spatial_layers = 1;
    (*cpi).svc.number_temporal_layers = 1;
    (*cm).spatial_layer_id = 0;
    (*cm).temporal_layer_id = 0;
    (*cpi).src_sad_blk_alloc_size = 0;
    (*(*cpi).ppi).rtc_ref.set_ref_frame_config = 0;
    (*(*cpi).ppi).rtc_ref.non_reference_frame = 0;
    (*(*cpi).ppi).rtc_ref.ref_frame_comp[0] = 0;
    (*(*cpi).ppi).rtc_ref.ref_frame_comp[1] = 0;
    (*(*cpi).ppi).rtc_ref.ref_frame_comp[2] = 0;
    av1_change_config(cpi, oxcf, 0 != 0);
    (*cpi).ref_frame_flags = 0;
    (*resize_pending_params).width = 0;
    (*resize_pending_params).height = 0;
    av1_setup_scale_factors_for_frame(&raw mut (*cm).sf_identity, 1, 1, 1, 1);
    init_buffer_indices(
        &raw mut (*cpi).force_intpel_info,
        ((*cm).remapped_ref_idx).as_mut_ptr(),
    );
    av1_noise_estimate_init(&raw mut (*cpi).noise_estimate, (*cm).width, (*cm).height);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_change_config_seq")]
pub unsafe extern "C-unwind" fn av1_change_config_seq(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
    is_sb_size_changed: *mut bool,
) {
    let seq_params: *mut SequenceHeader = &raw mut (*ppi).seq_params;
    let frm_dim_cfg: *const FrameDimensionCfg = &(*oxcf).frm_dim_cfg;
    let dec_model_cfg: *const DecoderModelCfg = &(*oxcf).dec_model_cfg;
    let color_cfg: *const ColorCfg = &(*oxcf).color_cfg;
    if (*seq_params).profile as i32 != (*oxcf).profile as i32 {
        (*seq_params).profile = (*oxcf).profile;
    }
    (*seq_params).bit_depth = (*oxcf).tool_cfg.bit_depth;
    (*seq_params).color_primaries = (*color_cfg).color_primaries;
    (*seq_params).transfer_characteristics = (*color_cfg).transfer_characteristics;
    (*seq_params).matrix_coefficients = (*color_cfg).matrix_coefficients;
    (*seq_params).monochrome = (*oxcf).tool_cfg.enable_monochrome as u8;
    (*seq_params).chroma_sample_position = (*color_cfg).chroma_sample_position;
    (*seq_params).color_range = (*color_cfg).color_range as i32;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*seq_params).profile as i32 <= PROFILE_1 as i32)
            || (*seq_params).bit_depth as u32 <= AOM_BITS_10 as i32 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(seq_params->profile <= PROFILE_1, seq_params->bit_depth <= AOM_BITS_10)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            803 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_change_config_seq\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*seq_params).timing_info_present = (*dec_model_cfg).timing_info_present as i32;
    (*seq_params).timing_info.num_units_in_display_tick =
        (*dec_model_cfg).timing_info.num_units_in_display_tick;
    (*seq_params).timing_info.time_scale = (*dec_model_cfg).timing_info.time_scale;
    (*seq_params).timing_info.equal_picture_interval =
        (*dec_model_cfg).timing_info.equal_picture_interval;
    (*seq_params).timing_info.num_ticks_per_picture =
        (*dec_model_cfg).timing_info.num_ticks_per_picture;
    (*seq_params).display_model_info_present_flag =
        (*dec_model_cfg).display_model_info_present_flag as u8;
    (*seq_params).decoder_model_info_present_flag =
        (*dec_model_cfg).decoder_model_info_present_flag as u8;
    if (*dec_model_cfg).decoder_model_info_present_flag {
        (*seq_params).decoder_model_info.num_units_in_decoding_tick =
            (*dec_model_cfg).num_units_in_decoding_tick;
        (*ppi).buffer_removal_time_present = 1 != 0;
        av1_set_aom_dec_model_info(&raw mut (*seq_params).decoder_model_info);
        av1_set_dec_model_op_parameters(&raw mut *((*seq_params).op_params).as_mut_ptr().offset(0));
    } else if (*seq_params).timing_info_present != 0
        && (*seq_params).timing_info.equal_picture_interval != 0
        && (*seq_params).decoder_model_info_present_flag == 0
    {
        av1_set_resource_availability_parameters(
            &raw mut *((*seq_params).op_params).as_mut_ptr().offset(0),
        );
    } else {
        (*seq_params).op_params[0].initial_display_delay = 10;
    }
    av1_update_film_grain_parameters_seq(ppi, oxcf);
    let sb_size: i32 = (*seq_params).sb_size as i32;
    if (*ppi).seq_params_locked == 0 {
        set_sb_size(
            seq_params,
            av1_select_sb_size(
                oxcf,
                (*frm_dim_cfg).width,
                (*frm_dim_cfg).height,
                (*ppi).number_spatial_layers as i32,
            ),
        );
        let mut i: i32 = 0;
        while i < MAX_NUM_OPERATING_POINTS {
            (*seq_params).tier[i as usize] = ((*oxcf).tier_mask >> i & 1 as u32) as u8;
            i += 1;
        }
    }
    if !is_sb_size_changed.is_null() && sb_size != (*seq_params).sb_size as i32 {
        *is_sb_size_changed = 1 != 0;
    }
    if (*ppi).seq_params_locked == 0 {
        (*seq_params).operating_points_cnt_minus_1 = (if (*ppi).number_spatial_layers > 1 as u32
            || (*ppi).number_temporal_layers > 1 as u32
        {
            ((*ppi).number_spatial_layers)
                .wrapping_mul((*ppi).number_temporal_layers)
                .wrapping_sub(1 as u32)
        } else {
            0 as u32
        }) as i32;
        init_seq_coding_tools(
            ppi as *mut AV1_PRIMARY,
            oxcf,
            ((*ppi).use_svc != 0 || (*ppi).rtc_ref.set_ref_frame_config != 0) as i32,
        );
    }
    (*seq_params).timing_info_present &= ((*seq_params).reduced_still_picture_hdr == 0) as i32;
    highbd_set_var_fns(ppi as *mut AV1_PRIMARY);
    set_primary_rc_buffer_sizes(oxcf, ppi as *mut AV1_PRIMARY);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_change_config")]
pub unsafe extern "C-unwind" fn av1_change_config(
    cpi: *mut AV1_COMP,
    oxcf: *const AV1EncoderConfig,
    is_sb_size_changed: bool,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let seq_params: *mut SequenceHeader = (*cm).seq_params;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let x: *mut MACROBLOCK = &raw mut (*cpi).td.mb;
    let level_params: *mut AV1LevelParams = &raw mut (*(*cpi).ppi).level_params;
    let refresh_frame: *mut RefreshFrameInfo = &raw mut (*cpi).refresh_frame;
    let frm_dim_cfg: *const FrameDimensionCfg = &raw mut (*cpi).oxcf.frm_dim_cfg;
    let rc_cfg: *const RateControlCfg = &(*oxcf).rc_cfg;
    let features: *mut FeatureFlags = &raw mut (*cm).features;
    let is_highbitdepth: i32 = (*seq_params).use_highbitdepth as i32;
    let mut lap_lag_in_frames: i32 = -1;
    if (*(*cpi).ppi).lap_enabled != 0 && (*cpi).compressor_stage as i32 == LAP_STAGE as i32 {
        lap_lag_in_frames = (*cpi).oxcf.gf_cfg.lag_in_frames;
    }
    (*cpi).oxcf = *oxcf;
    av1_update_film_grain_parameters(cpi, oxcf);
    (*cpi).superres_mode =
        (if (*oxcf).superres_cfg.superres_mode as u32 == AOM_SUPERRES_AUTO as i32 as u32 {
            AOM_SUPERRES_NONE as i32 as u32
        } else {
            (*oxcf).superres_cfg.superres_mode as u32
        }) as aom_superres_mode;
    (*x).e_mbd.bd = (*seq_params).bit_depth as i32;
    (*x).e_mbd.global_motion = ((*cm).global_motion).as_mut_ptr();
    memcpy(
        ((*level_params).target_seq_level_idx).as_mut_ptr() as *mut core::ffi::c_void,
        ((*cpi).oxcf.target_seq_level_idx).as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[AV1_LEVEL; 32]>() as usize,
    );
    (*level_params).keep_level_stats = 0 as u32;
    let mut i: i32 = 0;
    while i < MAX_NUM_OPERATING_POINTS {
        if ((*level_params).target_seq_level_idx[i as usize] as i32) < SEQ_LEVELS as i32
            || (*level_params).target_seq_level_idx[i as usize] as i32
                == SEQ_LEVEL_KEEP_STATS as i32
        {
            (*level_params).keep_level_stats =
                ((*level_params).keep_level_stats as u32 | (1 as u32) << i) as u32;
            if ((*level_params).level_info[i as usize]).is_null() {
                if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        923 as u32,
                        (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                            *b"av1_change_config\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*level_params).level_info[i as usize] =
                    aom_calloc(1 as usize, ::core::mem::size_of::<AV1LevelInfo>() as usize)
                        as *mut AV1LevelInfo;
                if ((*level_params).level_info[i as usize]).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate level_params->level_info[i] at %s:%d\0"
                                as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                                as *const core::ffi::c_char,
                            923,
                        );
                    } else {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate level_params->level_info[i]\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
            }
        }
        i += 1;
    }
    if ((*level_params).target_seq_level_idx[0] as i32) < SEQ_LEVELS as i32 {
        config_target_level(
            cpi as *mut AV1_COMP,
            (*level_params).target_seq_level_idx[0],
            (*seq_params).tier[0] as i32,
        );
    }
    if has_no_stats_stage(cpi) != 0 && (*rc_cfg).mode as u32 == AOM_Q as i32 as u32 {
        (*p_rc).baseline_gf_interval = FIXED_GF_INTERVAL;
    } else if is_one_pass_rt_params(cpi) == 0 || (*cm).current_frame.frame_number == 0 as u32 {
        (*p_rc).baseline_gf_interval = (MIN_GF_INTERVAL + MAX_GF_INTERVAL) / 2;
    }
    (*refresh_frame).golden_frame = 0 != 0;
    (*refresh_frame).bwd_ref_frame = 0 != 0;
    (*features).refresh_frame_context =
        (if (*oxcf).tool_cfg.frame_parallel_decoding_mode as i32 != 0 {
            REFRESH_FRAME_CONTEXT_DISABLED as i32
        } else {
            REFRESH_FRAME_CONTEXT_BACKWARD as i32
        }) as REFRESH_FRAME_CONTEXT_MODE;
    if (*oxcf).tile_cfg.enable_large_scale_tile {
        (*features).refresh_frame_context =
            REFRESH_FRAME_CONTEXT_DISABLED as i32 as REFRESH_FRAME_CONTEXT_MODE;
    }
    if ((*x).palette_buffer).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
                958 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"av1_change_config\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*x).palette_buffer = aom_memalign(
            16 as usize,
            ::core::mem::size_of::<PALETTE_BUFFER>() as usize,
        ) as *mut PALETTE_BUFFER;
        if ((*x).palette_buffer).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate x->palette_buffer at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    958,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate x->palette_buffer\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
    }
    if ((*x).tmp_conv_dst).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
                964 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"av1_change_config\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*x).tmp_conv_dst = aom_memalign(
            32 as usize,
            (((1 << 7) * (1 << 7)) as usize)
                .wrapping_mul(::core::mem::size_of::<CONV_BUF_TYPE>() as usize),
        ) as *mut CONV_BUF_TYPE;
        if ((*x).tmp_conv_dst).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate x->tmp_conv_dst at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    964,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate x->tmp_conv_dst\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        (*x).e_mbd.tmp_conv_dst = (*x).tmp_conv_dst;
    }
    if (*cpi).oxcf.kf_cfg.key_freq_max != 0 {
        if ((*x).comp_rd_buffer.pred0).is_null() {
            alloc_compound_type_rd_buffers((*cm).error, &raw mut (*x).comp_rd_buffer);
        }
        let mut i_0: i32 = 0;
        while i_0 < 2 {
            if ((*x).tmp_pred_bufs[i_0 as usize]).is_null() {
                if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        979 as u32,
                        (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                            *b"av1_change_config\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*x).tmp_pred_bufs[i_0 as usize] = aom_memalign(
                    32 as usize,
                    ((2 * 3 * ((1 << 7) * (1 << 7))) as usize)
                        .wrapping_mul(::core::mem::size_of::<u8>() as usize),
                ) as *mut u8;
                if ((*x).tmp_pred_bufs[i_0 as usize]).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate x->tmp_pred_bufs[i] at %s:%d\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                                as *const core::ffi::c_char,
                            979,
                        );
                    } else {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate x->tmp_pred_bufs[i]\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
                (*x).e_mbd.tmp_obmc_bufs[i_0 as usize] = (*x).tmp_pred_bufs[i_0 as usize];
            }
            i_0 += 1;
        }
    }
    if ((*x).upsample_pred).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
                989 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"av1_change_config\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*x).upsample_pred = aom_memalign(
            16 as usize,
            (((1 + is_highbitdepth) * ((1 << 7) + 16 + 16) * (1 << 7)) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        ) as *mut u8;
        if ((*x).upsample_pred).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate x->upsample_pred at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    989,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate x->upsample_pred\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        (*x).e_mbd.tmp_upsample_pred = (*x).upsample_pred;
    }
    av1_reset_segment_features(cm);
    av1_set_high_precision_mv(cpi as *mut AV1_COMP, 1, 0);
    (*p_rc).bits_off_target = if (*p_rc).bits_off_target < (*p_rc).maximum_buffer_size {
        (*p_rc).bits_off_target
    } else {
        (*p_rc).maximum_buffer_size
    };
    (*p_rc).buffer_level = if (*p_rc).buffer_level < (*p_rc).maximum_buffer_size {
        (*p_rc).buffer_level
    } else {
        (*p_rc).maximum_buffer_size
    };
    av1_new_framerate(cpi as *mut AV1_COMP, (*cpi).framerate);
    (*rc).worst_quality = (*rc_cfg).worst_allowed_q;
    (*rc).best_quality = (*rc_cfg).best_allowed_q;
    if is_lossless_requested(&raw mut (*cpi).oxcf.rc_cfg) != 0 {
        let mut i_1: i32 = 0;
        i_1 = 0;
        while i_1 < FRAME_TYPES as i32 {
            (*p_rc).avg_frame_qindex[i_1 as usize] = 0;
            i_1 += 1;
        }
    }
    (*features).interp_filter = (if (*oxcf).tile_cfg.enable_large_scale_tile as i32 != 0 {
        EIGHTTAP_REGULAR as i32
    } else {
        SWITCHABLE as i32
    }) as InterpFilter;
    (*features).switchable_motion_mode = is_switchable_motion_mode_allowed(
        (*features).allow_warped_motion,
        (*oxcf).motion_mode_cfg.enable_obmc,
    );
    if (*frm_dim_cfg).render_width > 0 && (*frm_dim_cfg).render_height > 0 {
        (*cm).render_width = (*frm_dim_cfg).render_width;
        (*cm).render_height = (*frm_dim_cfg).render_height;
    } else {
        (*cm).render_width = (*frm_dim_cfg).width;
        (*cm).render_height = (*frm_dim_cfg).height;
    }
    let last_width: i32 = (*cm).width;
    let last_height: i32 = (*cm).height;
    (*cm).width = (*frm_dim_cfg).width;
    (*cm).height = (*frm_dim_cfg).height;
    if (*cm).width > (*cpi).data_alloc_width
        || (*cm).height > (*cpi).data_alloc_height
        || is_sb_size_changed as i32 != 0
    {
        av1_free_context_buffers(cm as *mut AV1Common);
        av1_free_shared_coeff_buffer(&raw mut (*cpi).td.shared_coeff_buf);
        av1_free_sms_tree(&raw mut (*cpi).td);
        av1_free_pmc((*cpi).td.firstpass_ctx, av1_num_planes(cm));
        (*cpi).td.firstpass_ctx = 0 as *mut PICK_MODE_CONTEXT;
        alloc_compressor_data(cpi as *mut AV1_COMP);
        realloc_segmentation_maps(cpi as *mut AV1_COMP);
        (*cpi).data_alloc_width = if (*oxcf).frm_dim_cfg.forced_max_frame_width != 0 {
            (*oxcf).frm_dim_cfg.forced_max_frame_width
        } else {
            (*cm).width
        };
        (*cpi).data_alloc_height = if (*oxcf).frm_dim_cfg.forced_max_frame_height != 0 {
            (*oxcf).frm_dim_cfg.forced_max_frame_height
        } else {
            (*cm).height
        };
        (*cpi).frame_size_related_setup_done = 0 != 0;
    }
    av1_update_frame_size(cpi as *mut AV1_COMP);
    if (*cm).width != last_width || (*cm).height != last_height {
        if (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
            let mut mi_rows: i32 = (*cpi).common.mi_params.mi_rows;
            let mut mi_cols: i32 = (*cpi).common.mi_params.mi_cols;
            if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
                mi_cols = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_width);
            }
            if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_height != 0 {
                mi_rows = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_height);
            }
            aom_free((*(*cpi).cyclic_refresh).map as *mut core::ffi::c_void);
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1068 as u32,
                    (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                        *b"av1_change_config\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*(*cpi).cyclic_refresh).map = aom_calloc(
                (mi_rows * mi_cols) as usize,
                ::core::mem::size_of::<i8>() as usize,
            ) as *mut i8;
            if ((*(*cpi).cyclic_refresh).map).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->cyclic_refresh->map at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1068,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->cyclic_refresh->map\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            if (*cpi).svc.number_spatial_layers > 1 {
                let mut sl: i32 = 0;
                while sl < (*cpi).svc.number_spatial_layers {
                    let layer: i32 = sl * (*cpi).svc.number_temporal_layers + 0;
                    let lc: *mut LAYER_CONTEXT = &raw mut *((*cpi).svc.layer_context)
                        .offset(layer as isize)
                        as *mut LAYER_CONTEXT;
                    (*lc).sb_index = 0;
                    (*lc).actual_num_seg1_blocks = 0;
                    (*lc).actual_num_seg2_blocks = 0;
                    (*lc).counter_encode_maxq_scene_change = 0;
                    aom_free((*lc).map as *mut core::ffi::c_void);
                    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1080 as u32,
                            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                                *b"av1_change_config\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*lc).map = aom_calloc(
                        (mi_rows * mi_cols) as usize,
                        ::core::mem::size_of::<i8>() as usize,
                    ) as *mut i8;
                    if ((*lc).map).is_null() {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate lc->map at %s:%d\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1080,
                            );
                        } else {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate lc->map\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                    sl += 1;
                }
            }
        }
    }
    (*rc).is_src_frame_alt_ref = 0;
    if (*(*cpi).ppi).rtc_ref.set_ref_frame_config == 0 {
        (*cpi).ext_flags.refresh_frame.update_pending = 0 != 0;
    }
    (*cpi).ext_flags.refresh_frame_context_pending = 0 != 0;
    if (*(*cpi).ppi).use_svc != 0 {
        av1_update_layer_context_change_config(cpi, (*rc_cfg).target_bandwidth);
    }
    check_reset_rc_flag(cpi as *mut AV1_COMP);
    if lap_lag_in_frames != -1 {
        (*cpi).oxcf.gf_cfg.lag_in_frames = lap_lag_in_frames;
    }
    (*cpi).alloc_pyramid = (*oxcf).tool_cfg.enable_global_motion;
}
#[inline]
unsafe extern "C-unwind" fn init_frame_info(frame_info: *mut FRAME_INFO, cm: *const AV1_COMMON) {
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    (*frame_info).frame_width = (*cm).width;
    (*frame_info).frame_height = (*cm).height;
    (*frame_info).mi_cols = (*mi_params).mi_cols;
    (*frame_info).mi_rows = (*mi_params).mi_rows;
    (*frame_info).mb_cols = (*mi_params).mb_cols;
    (*frame_info).mb_rows = (*mi_params).mb_rows;
    (*frame_info).num_mbs = (*mi_params).MBs;
    (*frame_info).bit_depth = (*seq_params).bit_depth;
    (*frame_info).subsampling_x = (*seq_params).subsampling_x;
    (*frame_info).subsampling_y = (*seq_params).subsampling_y;
}
#[inline]
unsafe extern "C-unwind" fn init_frame_index_set(frame_index_set: *mut FRAME_INDEX_SET) {
    (*frame_index_set).show_frame_count = 0;
}
#[inline]
unsafe extern "C-unwind" fn update_counters_for_show_frame(cpi: *mut AV1_COMP) {
    if cfg!(debug_assertions) as i32 != 0 && (*cpi).common.show_frame == 0 {
        crate::platform::ferrisma_assert_fail(
            b"cpi->common.show_frame\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            1131 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"update_counters_for_show_frame\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cpi).frame_index_set.show_frame_count += 1;
    (*cpi).common.current_frame.frame_number =
        ((*cpi).common.current_frame.frame_number).wrapping_add(1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_create_primary_compressor"
)]
pub unsafe extern "C-unwind" fn av1_create_primary_compressor(
    pkt_list_head: *mut aom_codec_pkt_list,
    num_lap_buffers: i32,
    oxcf: *const AV1EncoderConfig,
) -> *mut AV1_PRIMARY {
    let ppi: *mut AV1_PRIMARY =
        aom_memalign(32 as usize, ::core::mem::size_of::<AV1_PRIMARY>() as usize)
            as *mut AV1_PRIMARY;
    if ppi.is_null() {
        return 0 as *mut AV1_PRIMARY;
    }
    memset(
        ppi as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<AV1_PRIMARY>() as usize,
    );
    loop {
        match crate::jump::scope((((*ppi).error.jmp).as_mut_ptr()).cast(), || {
            (*ppi).error.setjmp = 1;
            (*ppi).seq_params_locked = 0;
            (*ppi).lap_enabled = (num_lap_buffers > 0) as i32;
            (*ppi).output_pkt_list = pkt_list_head;
            (*ppi).b_calculate_psnr = CONFIG_INTERNAL_STATS;
            (*ppi).frames_left = (*oxcf).input_cfg.limit as i32;
            (*ppi).num_fp_contexts = 1;
            init_config_sequence(ppi as *mut AV1_PRIMARY, oxcf);
            av1_primary_rc_init(oxcf as *const AV1EncoderConfig, &raw mut (*ppi).p_rc);
            (*ppi).p_rc.enable_scenecut_detection = ENABLE_SCENECUT_MODE_2 as i32;
            if (*ppi).lap_enabled != 0 {
                if num_lap_buffers < MAX_GF_LENGTH_LAP + SCENE_CUT_KEY_TEST_INTERVAL + 1
                    && num_lap_buffers >= MAX_GF_LENGTH_LAP + 3
                {
                    (*ppi).p_rc.enable_scenecut_detection = ENABLE_SCENECUT_MODE_1 as i32;
                } else if num_lap_buffers < MAX_GF_LENGTH_LAP + 3 {
                    (*ppi).p_rc.enable_scenecut_detection = DISABLE_SCENECUT as i32;
                }
            }
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdf = Some(aom_sad4x16_c);
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdaf = None;
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].vf = aom_variance4x16 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svf = Some(aom_sub_pixel_variance4x16_c);
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].svaf = Some(aom_sub_pixel_avg_variance4x16_c);
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx4df = Some(aom_sad4x16x4d_c);
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdx3df = Some(aom_sad4x16x3d_c);
            (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdf = Some(aom_sad16x4_c);
            (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdaf = None;
            (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].vf = aom_variance16x4 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svf = Some(aom_sub_pixel_variance16x4_c);
            (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].svaf = Some(aom_sub_pixel_avg_variance16x4_c);
            (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx4df = Some(aom_sad16x4x4d_c);
            (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].sdx3df = Some(aom_sad16x4x3d_c);
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdf = Some(aom_sad8x32_c);
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdaf = Some(aom_sad8x32_avg_c);
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].vf = aom_variance8x32 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svf = Some(aom_sub_pixel_variance8x32_c);
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].svaf = Some(aom_sub_pixel_avg_variance8x32_c);
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx4df = Some(aom_sad8x32x4d_c);
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdx3df = Some(aom_sad8x32x3d_c);
            (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdf = Some(aom_sad32x8_c);
            (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdaf = Some(aom_sad32x8_avg_c);
            (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].vf = aom_variance32x8 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svf = Some(aom_sub_pixel_variance32x8_c);
            (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].svaf = Some(aom_sub_pixel_avg_variance32x8_c);
            (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx4df = Some(aom_sad32x8x4d_c);
            (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].sdx3df = Some(aom_sad32x8x3d_c);
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdf = Some(aom_sad16x64_c);
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdaf = Some(aom_sad16x64_avg_c);
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].vf = aom_variance16x64 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svf = Some(aom_sub_pixel_variance16x64_c);
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].svaf =
                Some(aom_sub_pixel_avg_variance16x64_c);
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx4df = Some(aom_sad16x64x4d_c);
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdx3df = Some(aom_sad16x64x3d_c);
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdf = Some(aom_sad64x16_c);
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdaf = Some(aom_sad64x16_avg_c);
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].vf = aom_variance64x16 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svf = Some(aom_sub_pixel_variance64x16_c);
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].svaf =
                Some(aom_sub_pixel_avg_variance64x16_c);
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx4df = Some(aom_sad64x16x4d_c);
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdx3df = Some(aom_sad64x16x3d_c);
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdf = Some(aom_sad128x128_c);
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdaf = Some(aom_sad128x128_avg_c);
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].vf =
                aom_variance128x128 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svf =
                Some(aom_sub_pixel_variance128x128_c);
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].svaf =
                Some(aom_sub_pixel_avg_variance128x128_c);
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx4df = Some(aom_sad128x128x4d_c);
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdx3df = Some(aom_sad128x128x3d_c);
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdf = Some(aom_sad128x64_c);
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdaf = Some(aom_sad128x64_avg_c);
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].vf =
                aom_variance128x64 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svf = Some(aom_sub_pixel_variance128x64_c);
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].svaf =
                Some(aom_sub_pixel_avg_variance128x64_c);
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx4df = Some(aom_sad128x64x4d_c);
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdx3df = Some(aom_sad128x64x3d_c);
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdf = Some(aom_sad64x128_c);
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdaf = Some(aom_sad64x128_avg_c);
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].vf =
                aom_variance64x128 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svf = Some(aom_sub_pixel_variance64x128_c);
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].svaf =
                Some(aom_sub_pixel_avg_variance64x128_c);
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx4df = Some(aom_sad64x128x4d_c);
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdx3df = Some(aom_sad64x128x3d_c);
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdf = Some(aom_sad32x16_c);
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdaf = Some(aom_sad32x16_avg_c);
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].vf = aom_variance32x16 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svf = Some(aom_sub_pixel_variance32x16_c);
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].svaf =
                Some(aom_sub_pixel_avg_variance32x16_c);
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx4df = Some(aom_sad32x16x4d_c);
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdx3df = Some(aom_sad32x16x3d_c);
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdf = Some(aom_sad16x32_c);
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdaf = Some(aom_sad16x32_avg_c);
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].vf = aom_variance16x32 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svf = Some(aom_sub_pixel_variance16x32_c);
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].svaf =
                Some(aom_sub_pixel_avg_variance16x32_c);
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx4df = Some(aom_sad16x32x4d_c);
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdx3df = Some(aom_sad16x32x3d_c);
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdf = Some(aom_sad64x32_c);
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdaf = Some(aom_sad64x32_avg_c);
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].vf = aom_variance64x32 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svf = Some(aom_sub_pixel_variance64x32_c);
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].svaf =
                Some(aom_sub_pixel_avg_variance64x32_c);
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx4df = Some(aom_sad64x32x4d_c);
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdx3df = Some(aom_sad64x32x3d_c);
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdf = Some(aom_sad32x64_c);
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdaf = Some(aom_sad32x64_avg_c);
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].vf = aom_variance32x64 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svf = Some(aom_sub_pixel_variance32x64_c);
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].svaf =
                Some(aom_sub_pixel_avg_variance32x64_c);
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx4df = Some(aom_sad32x64x4d_c);
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdx3df = Some(aom_sad32x64x3d_c);
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdf = Some(aom_sad32x32_c);
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdaf = Some(aom_sad32x32_avg_c);
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].vf = aom_variance32x32 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svf = Some(aom_sub_pixel_variance32x32_c);
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].svaf =
                Some(aom_sub_pixel_avg_variance32x32_c);
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx4df = Some(aom_sad32x32x4d_c);
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdx3df = Some(aom_sad32x32x3d_c);
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdf = Some(aom_sad64x64_c);
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdaf = Some(aom_sad64x64_avg_c);
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].vf = aom_variance64x64 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svf = Some(aom_sub_pixel_variance64x64_c);
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].svaf =
                Some(aom_sub_pixel_avg_variance64x64_c);
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx4df = Some(aom_sad64x64x4d_c);
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdx3df = Some(aom_sad64x64x3d_c);
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdf = Some(aom_sad16x16_c);
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdaf = Some(aom_sad16x16_avg_c);
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].vf = aom_variance16x16 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svf = Some(aom_sub_pixel_variance16x16_c);
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].svaf =
                Some(aom_sub_pixel_avg_variance16x16_c);
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx4df = Some(aom_sad16x16x4d_c);
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdx3df = Some(aom_sad16x16x3d_c);
            (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdf = Some(aom_sad16x8_c);
            (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdaf = Some(aom_sad16x8_avg_c);
            (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].vf = aom_variance16x8 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svf = Some(aom_sub_pixel_variance16x8_c);
            (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].svaf = Some(aom_sub_pixel_avg_variance16x8_c);
            (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx4df = Some(aom_sad16x8x4d_c);
            (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].sdx3df = Some(aom_sad16x8x3d_c);
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdf = Some(aom_sad8x16_c);
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdaf = Some(aom_sad8x16_avg_c);
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].vf = aom_variance8x16 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svf = Some(aom_sub_pixel_variance8x16_c);
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].svaf = Some(aom_sub_pixel_avg_variance8x16_c);
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx4df = Some(aom_sad8x16x4d_c);
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdx3df = Some(aom_sad8x16x3d_c);
            (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdf = Some(aom_sad8x8_c);
            (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdaf = Some(aom_sad8x8_avg_c);
            (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].vf = aom_variance8x8 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svf = Some(aom_sub_pixel_variance8x8_c);
            (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].svaf = Some(aom_sub_pixel_avg_variance8x8_c);
            (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx4df = Some(aom_sad8x8x4d_c);
            (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].sdx3df = Some(aom_sad8x8x3d_c);
            (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdf = Some(aom_sad8x4_c);
            (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdaf = None;
            (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].vf = aom_variance8x4 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svf = Some(aom_sub_pixel_variance8x4_c);
            (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].svaf = Some(aom_sub_pixel_avg_variance8x4_c);
            (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx4df = Some(aom_sad8x4x4d_c);
            (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].sdx3df = Some(aom_sad8x4x3d_c);
            (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdf = Some(aom_sad4x8_c);
            (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdaf = None;
            (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].vf = aom_variance4x8 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svf = Some(aom_sub_pixel_variance4x8_c);
            (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].svaf = Some(aom_sub_pixel_avg_variance4x8_c);
            (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx4df = Some(aom_sad4x8x4d_c);
            (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].sdx3df = Some(aom_sad4x8x3d_c);
            (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdf = Some(aom_sad4x4_c);
            (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdaf = None;
            (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].vf = aom_variance4x4 as aom_variance_fn_t;
            (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svf = Some(aom_sub_pixel_variance4x4_c);
            (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].svaf = Some(aom_sub_pixel_avg_variance4x4_c);
            (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx4df = Some(aom_sad4x4x4d_c);
            (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].sdx3df = Some(aom_sad4x4x3d_c);
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osdf = Some(aom_obmc_sad128x128_c);
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].ovf = Some(aom_obmc_variance128x128_c);
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance128x128_c);
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osdf = Some(aom_obmc_sad128x64_c);
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].ovf = Some(aom_obmc_variance128x64_c);
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance128x64_c);
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osdf = Some(aom_obmc_sad64x128_c);
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].ovf = Some(aom_obmc_variance64x128_c);
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance64x128_c);
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osdf = Some(aom_obmc_sad64x64_c);
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].ovf = Some(aom_obmc_variance64x64_c);
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance64x64_c);
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osdf = Some(aom_obmc_sad64x32_c);
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].ovf = Some(aom_obmc_variance64x32_c);
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance64x32_c);
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osdf = Some(aom_obmc_sad32x64_c);
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].ovf = Some(aom_obmc_variance32x64_c);
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance32x64_c);
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osdf = Some(aom_obmc_sad32x32_c);
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].ovf = Some(aom_obmc_variance32x32_c);
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance32x32_c);
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osdf = Some(aom_obmc_sad32x16_c);
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].ovf = Some(aom_obmc_variance32x16_c);
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance32x16_c);
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osdf = Some(aom_obmc_sad16x32_c);
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].ovf = Some(aom_obmc_variance16x32_c);
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance16x32_c);
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osdf = Some(aom_obmc_sad16x16_c);
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].ovf = Some(aom_obmc_variance16x16_c);
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance16x16_c);
            (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osdf = Some(aom_obmc_sad16x8_c);
            (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].ovf = Some(aom_obmc_variance16x8_c);
            (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance16x8_c);
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osdf = Some(aom_obmc_sad8x16_c);
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].ovf = Some(aom_obmc_variance8x16_c);
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance8x16_c);
            (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osdf = Some(aom_obmc_sad8x8_c);
            (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].ovf = Some(aom_obmc_variance8x8_c);
            (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].osvf = Some(aom_obmc_sub_pixel_variance8x8_c);
            (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osdf = Some(aom_obmc_sad4x8_c);
            (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].ovf = Some(aom_obmc_variance4x8_c);
            (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].osvf = Some(aom_obmc_sub_pixel_variance4x8_c);
            (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osdf = Some(aom_obmc_sad8x4_c);
            (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].ovf = Some(aom_obmc_variance8x4_c);
            (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].osvf = Some(aom_obmc_sub_pixel_variance8x4_c);
            (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osdf = Some(aom_obmc_sad4x4_c);
            (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].ovf = Some(aom_obmc_variance4x4_c);
            (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].osvf = Some(aom_obmc_sub_pixel_variance4x4_c);
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osdf = Some(aom_obmc_sad4x16_c);
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].ovf = Some(aom_obmc_variance4x16_c);
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance4x16_c);
            (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osdf = Some(aom_obmc_sad16x4_c);
            (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].ovf = Some(aom_obmc_variance16x4_c);
            (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance16x4_c);
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osdf = Some(aom_obmc_sad8x32_c);
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].ovf = Some(aom_obmc_variance8x32_c);
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance8x32_c);
            (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osdf = Some(aom_obmc_sad32x8_c);
            (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].ovf = Some(aom_obmc_variance32x8_c);
            (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance32x8_c);
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osdf = Some(aom_obmc_sad16x64_c);
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].ovf = Some(aom_obmc_variance16x64_c);
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance16x64_c);
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osdf = Some(aom_obmc_sad64x16_c);
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].ovf = Some(aom_obmc_variance64x16_c);
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].osvf =
                Some(aom_obmc_sub_pixel_variance64x16_c);
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msdf = Some(aom_masked_sad128x128_c);
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance128x128_c);
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msdf = Some(aom_masked_sad128x64_c);
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance128x64_c);
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msdf = Some(aom_masked_sad64x128_c);
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance64x128_c);
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msdf = Some(aom_masked_sad64x64_c);
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance64x64_c);
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msdf = Some(aom_masked_sad64x32_c);
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance64x32_c);
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msdf = Some(aom_masked_sad32x64_c);
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance32x64_c);
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msdf = Some(aom_masked_sad32x32_c);
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance32x32_c);
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msdf = Some(aom_masked_sad32x16_c);
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance32x16_c);
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msdf = Some(aom_masked_sad16x32_c);
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance16x32_c);
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msdf = Some(aom_masked_sad16x16_c);
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance16x16_c);
            (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msdf = Some(aom_masked_sad16x8_c);
            (*ppi).fn_ptr[BLOCK_16X8 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance16x8_c);
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msdf = Some(aom_masked_sad8x16_c);
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance8x16_c);
            (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msdf = Some(aom_masked_sad8x8_c);
            (*ppi).fn_ptr[BLOCK_8X8 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance8x8_c);
            (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msdf = Some(aom_masked_sad4x8_c);
            (*ppi).fn_ptr[BLOCK_4X8 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance4x8_c);
            (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msdf = Some(aom_masked_sad8x4_c);
            (*ppi).fn_ptr[BLOCK_8X4 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance8x4_c);
            (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msdf = Some(aom_masked_sad4x4_c);
            (*ppi).fn_ptr[BLOCK_4X4 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance4x4_c);
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msdf = Some(aom_masked_sad4x16_c);
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance4x16_c);
            (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msdf = Some(aom_masked_sad16x4_c);
            (*ppi).fn_ptr[BLOCK_16X4 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance16x4_c);
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msdf = Some(aom_masked_sad8x32_c);
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance8x32_c);
            (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msdf = Some(aom_masked_sad32x8_c);
            (*ppi).fn_ptr[BLOCK_32X8 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance32x8_c);
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msdf = Some(aom_masked_sad16x64_c);
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance16x64_c);
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msdf = Some(aom_masked_sad64x16_c);
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].msvf =
                Some(aom_masked_sub_pixel_variance64x16_c);
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsf = Some(aom_sad_skip_128x128_c);
            (*ppi).fn_ptr[BLOCK_128X128 as i32 as usize].sdsx4df = Some(aom_sad_skip_128x128x4d_c);
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsf = Some(aom_sad_skip_128x64_c);
            (*ppi).fn_ptr[BLOCK_128X64 as i32 as usize].sdsx4df = Some(aom_sad_skip_128x64x4d_c);
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsf = Some(aom_sad_skip_64x128_c);
            (*ppi).fn_ptr[BLOCK_64X128 as i32 as usize].sdsx4df = Some(aom_sad_skip_64x128x4d_c);
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsf = Some(aom_sad_skip_64x64_c);
            (*ppi).fn_ptr[BLOCK_64X64 as i32 as usize].sdsx4df = Some(aom_sad_skip_64x64x4d_c);
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsf = Some(aom_sad_skip_64x32_c);
            (*ppi).fn_ptr[BLOCK_64X32 as i32 as usize].sdsx4df = Some(aom_sad_skip_64x32x4d_c);
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsf = Some(aom_sad_skip_32x64_c);
            (*ppi).fn_ptr[BLOCK_32X64 as i32 as usize].sdsx4df = Some(aom_sad_skip_32x64x4d_c);
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsf = Some(aom_sad_skip_32x32_c);
            (*ppi).fn_ptr[BLOCK_32X32 as i32 as usize].sdsx4df = Some(aom_sad_skip_32x32x4d_c);
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsf = Some(aom_sad_skip_32x16_c);
            (*ppi).fn_ptr[BLOCK_32X16 as i32 as usize].sdsx4df = Some(aom_sad_skip_32x16x4d_c);
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsf = Some(aom_sad_skip_16x32_c);
            (*ppi).fn_ptr[BLOCK_16X32 as i32 as usize].sdsx4df = Some(aom_sad_skip_16x32x4d_c);
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsf = Some(aom_sad_skip_16x16_c);
            (*ppi).fn_ptr[BLOCK_16X16 as i32 as usize].sdsx4df = Some(aom_sad_skip_16x16x4d_c);
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsf = Some(aom_sad_skip_8x16_c);
            (*ppi).fn_ptr[BLOCK_8X16 as i32 as usize].sdsx4df = Some(aom_sad_skip_8x16x4d_c);
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsf = Some(aom_sad_skip_64x16_c);
            (*ppi).fn_ptr[BLOCK_64X16 as i32 as usize].sdsx4df = Some(aom_sad_skip_64x16x4d_c);
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsf = Some(aom_sad_skip_16x64_c);
            (*ppi).fn_ptr[BLOCK_16X64 as i32 as usize].sdsx4df = Some(aom_sad_skip_16x64x4d_c);
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsf = Some(aom_sad_skip_8x32_c);
            (*ppi).fn_ptr[BLOCK_8X32 as i32 as usize].sdsx4df = Some(aom_sad_skip_8x32x4d_c);
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsf = Some(aom_sad_skip_4x16_c);
            (*ppi).fn_ptr[BLOCK_4X16 as i32 as usize].sdsx4df = Some(aom_sad_skip_4x16x4d_c);
            highbd_set_var_fns(ppi);
            let mut mi_params: CommonModeInfoParams = CommonModeInfoParams {
                mb_rows: 0,
                mb_cols: 0,
                MBs: 0,
                mi_rows: 0,
                mi_cols: 0,
                mi_alloc: 0 as *mut MB_MODE_INFO,
                mi_alloc_size: 0,
                mi_alloc_stride: 0,
                mi_alloc_bsize: BLOCK_4X4,
                mi_grid_base: 0 as *mut *mut MB_MODE_INFO,
                mi_grid_size: 0,
                mi_stride: 0,
                tx_type_map: 0 as *mut TX_TYPE,
                free_mi: None,
                setup_mi: None,
                set_mb_mi: None,
            };
            enc_set_mb_mi(
                &raw mut mi_params,
                (*oxcf).frm_dim_cfg.width,
                (*oxcf).frm_dim_cfg.height,
                BLOCK_4X4,
            );
            let bsize: BLOCK_SIZE = BLOCK_16X16;
            let w: i32 = mi_size_wide[bsize as usize] as i32;
            let h: i32 = mi_size_high[bsize as usize] as i32;
            let num_cols: i32 = (mi_params.mi_cols + w - 1) / w;
            let num_rows: i32 = (mi_params.mi_rows + h - 1) / h;
            if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1426 as u32,
                    (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                        *b"av1_create_primary_compressor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*ppi).tpl_sb_rdmult_scaling_factors = aom_calloc(
                (num_rows * num_cols) as usize,
                ::core::mem::size_of::<f64>() as usize,
            ) as *mut f64;
            if ((*ppi).tpl_sb_rdmult_scaling_factors).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        &raw mut (*ppi).error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate ppi->tpl_sb_rdmult_scaling_factors at %s:%d\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1426,
                    );
                } else {
                    aom_internal_error(
                        &raw mut (*ppi).error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate ppi->tpl_sb_rdmult_scaling_factors\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            (*ppi).error.setjmp = 0;
            return ppi as *mut AV1_PRIMARY;
        }) {
            Some(value) => return value,
            None => {
                (*ppi).error.setjmp = 0;
                av1_remove_primary_compressor(ppi);
                return 0 as *mut AV1_PRIMARY;
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_create_compressor")]
pub unsafe extern "C-unwind" fn av1_create_compressor(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
    pool: *mut BufferPool,
    stage: COMPRESSOR_STAGE,
    lap_lag_in_frames: i32,
) -> *mut AV1_COMP {
    let cpi: *mut AV1_COMP =
        aom_memalign(32 as usize, ::core::mem::size_of::<AV1_COMP>() as usize) as *mut AV1_COMP;
    if cpi.is_null() {
        return 0 as *mut AV1_COMP;
    }
    memset(
        cpi as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<AV1_COMP>() as usize,
    );
    (*cpi).ppi = ppi;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    (*cm).seq_params = &raw mut (*ppi).seq_params;
    (*cm).error = aom_calloc(
        1 as usize,
        ::core::mem::size_of::<aom_internal_error_info>() as usize,
    ) as *mut aom_internal_error_info;
    if ((*cm).error).is_null() {
        aom_free(cpi as *mut core::ffi::c_void);
        return 0 as *mut AV1_COMP;
    }
    loop {
        match crate::jump::scope((((*(*cm).error).jmp).as_mut_ptr()).cast(), || {
            (*(*cm).error).setjmp = 1;
            (*cpi).compressor_stage = stage;
            (*cpi).do_frame_data_update = 1 != 0;
            let mi_params: *mut CommonModeInfoParams = &raw mut (*cm).mi_params;
            (*mi_params).free_mi = Some(enc_free_mi);
            (*mi_params).setup_mi = Some(enc_setup_mi);
            (*mi_params).set_mb_mi = (if (*oxcf).pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
                || (*cpi).compressor_stage as i32 == LAP_STAGE as i32
            {
                Some(
                    stat_stage_set_mb_mi
                        as unsafe extern "C-unwind" fn(
                            *mut CommonModeInfoParams,
                            i32,
                            i32,
                            BLOCK_SIZE,
                        ) -> (),
                )
            } else {
                Some(
                    enc_set_mb_mi
                        as unsafe extern "C-unwind" fn(
                            *mut CommonModeInfoParams,
                            i32,
                            i32,
                            BLOCK_SIZE,
                        ) -> (),
                )
            })
                as Option<
                    unsafe extern "C-unwind" fn(
                        *mut CommonModeInfoParams,
                        i32,
                        i32,
                        BLOCK_SIZE,
                    ) -> (),
                >;
            (*mi_params).mi_alloc_bsize = BLOCK_4X4;
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1528 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_create_compressor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*cm).fc = aom_memalign(
                32 as usize,
                ::core::mem::size_of::<FRAME_CONTEXT>() as usize,
            ) as *mut FRAME_CONTEXT;
            if ((*cm).fc).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cm->fc at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1528,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cm->fc\0" as *const u8 as *const core::ffi::c_char,
                    );
                }
            }
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1531 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_create_compressor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*cm).default_frame_context = aom_memalign(
                32 as usize,
                ::core::mem::size_of::<FRAME_CONTEXT>() as usize,
            ) as *mut FRAME_CONTEXT;
            if ((*cm).default_frame_context).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cm->default_frame_context at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1531,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cm->default_frame_context\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            memset(
                (*cm).fc as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<FRAME_CONTEXT>() as usize,
            );
            memset(
                (*cm).default_frame_context as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<FRAME_CONTEXT>() as usize,
            );
            (*cpi).common.buffer_pool = pool;
            init_config(cpi as *mut AV1_COMP, oxcf);
            if (*cpi).compressor_stage as i32 == LAP_STAGE as i32 {
                (*cpi).oxcf.gf_cfg.lag_in_frames = lap_lag_in_frames;
            }
            av1_rc_init(&raw mut (*cpi).oxcf, &raw mut (*cpi).rc);
            init_frame_info(&raw mut (*cpi).frame_info, cm);
            init_frame_index_set(&raw mut (*cpi).frame_index_set);
            (*cm).current_frame.frame_number = 0 as u32;
            (*cpi).rc.frame_number_encoded = 0 as u32;
            (*cpi).rc.prev_frame_is_dropped = 0;
            (*cpi).rc.max_consec_drop = i32::MAX;
            (*cpi).rc.drop_count_consec = 0;
            (*cm).current_frame_id = -1;
            (*cpi).tile_data = 0 as *mut TileDataEnc;
            (*cpi).last_show_frame_buf = 0 as *mut RefCntBuffer;
            realloc_segmentation_maps(cpi);
            (*cpi).refresh_frame.alt_ref_frame = 0 != 0;
            (*cpi).time_stamps.first_ts_start = i64::MAX as i64;
            if is_stat_consumption_stage(cpi) != 0 {
                let packet_sz: usize = ::core::mem::size_of::<FIRSTPASS_STATS>() as usize;
                let packets: i32 = ((*oxcf).twopass_stats_in.sz).wrapping_div(packet_sz) as i32;
                if (*(*cpi).ppi).lap_enabled == 0 {
                    (*(*(*cpi).ppi).twopass.stats_buf_ctx).stats_in_start =
                        (*oxcf).twopass_stats_in.buf as *mut FIRSTPASS_STATS;
                    (*cpi).twopass_frame.stats_in =
                        (*(*(*cpi).ppi).twopass.stats_buf_ctx).stats_in_start;
                    (*(*(*cpi).ppi).twopass.stats_buf_ctx).stats_in_end =
                        &raw mut *((*(*(*cpi).ppi).twopass.stats_buf_ctx).stats_in_start)
                            .offset((packets - 1) as isize)
                            as *mut FIRSTPASS_STATS;
                    av1_firstpass_info_init(
                        &raw mut (*(*cpi).ppi).twopass.firstpass_info,
                        (*oxcf).twopass_stats_in.buf as *mut FIRSTPASS_STATS,
                        packets - 1,
                    );
                    av1_init_second_pass(cpi as *mut AV1_COMP);
                } else {
                    av1_firstpass_info_init(
                        &raw mut (*(*cpi).ppi).twopass.firstpass_info,
                        0 as *mut FIRSTPASS_STATS,
                        0,
                    );
                    av1_init_single_pass_lap(cpi);
                }
            }
            if (*cpi).oxcf.kf_cfg.key_freq_max != 0 {
                alloc_obmc_buffers(&raw mut (*cpi).td.mb.obmc_buffer, (*cm).error);
            }
            let mut x: i32 = 0;
            while x < 2 {
                if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1609 as u32,
                        (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                            *b"av1_create_compressor\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*cpi).td.mb.intrabc_hash_info.hash_value_buffer[x as usize] = aom_malloc(
                    (4096 as usize).wrapping_mul(::core::mem::size_of::<u32>() as usize),
                )
                    as *mut u32;
                if ((*cpi).td.mb.intrabc_hash_info.hash_value_buffer[x as usize]).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->td.mb.intrabc_hash_info.hash_value_buffer[x] at %s:%d\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1609,
                );
                    } else {
                        aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->td.mb.intrabc_hash_info.hash_value_buffer[x]\0"
                        as *const u8 as *const core::ffi::c_char,
                );
                    }
                }
                x += 1;
            }
            (*cpi).td.mb.intrabc_hash_info.crc_initialized = 0;
            av1_set_speed_features_framesize_independent(cpi as *mut AV1_COMP, (*oxcf).speed);
            av1_set_speed_features_framesize_dependent(cpi as *mut AV1_COMP, (*oxcf).speed);
            let mut max_mi_cols: i32 = (*mi_params).mi_cols;
            let mut max_mi_rows: i32 = (*mi_params).mi_rows;
            if (*oxcf).frm_dim_cfg.forced_max_frame_width != 0 {
                max_mi_cols = size_in_mi((*oxcf).frm_dim_cfg.forced_max_frame_width);
            }
            if (*oxcf).frm_dim_cfg.forced_max_frame_height != 0 {
                max_mi_rows = size_in_mi((*oxcf).frm_dim_cfg.forced_max_frame_height);
            }
            let consec_zero_mv_alloc_size: i32 = max_mi_rows * max_mi_cols >> 2;
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1629 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_create_compressor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*cpi).consec_zero_mv = aom_calloc(
                consec_zero_mv_alloc_size as usize,
                ::core::mem::size_of::<u8>() as usize,
            ) as *mut u8;
            if ((*cpi).consec_zero_mv).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->consec_zero_mv at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1629,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->consec_zero_mv\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            (*cpi).consec_zero_mv_alloc_size = consec_zero_mv_alloc_size;
            (*cpi).mb_weber_stats = 0 as *mut WeberStats;
            (*cpi).mb_delta_q = 0 as *mut i32;
            (*cpi).palette_pixel_num = 0;
            (*cpi).scaled_last_source_available = 0;
            let bsize: BLOCK_SIZE = BLOCK_16X16;
            let w: i32 = mi_size_wide[bsize as usize] as i32;
            let h: i32 = mi_size_high[bsize as usize] as i32;
            let num_cols: i32 = (max_mi_cols + w - 1) / w;
            let num_rows: i32 = (max_mi_rows + h - 1) / h;
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1645 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_create_compressor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*cpi).ssim_rdmult_scaling_factors = aom_calloc(
                (num_rows * num_cols) as usize,
                ::core::mem::size_of::<f64>() as usize,
            ) as *mut f64;
            if ((*cpi).ssim_rdmult_scaling_factors).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->ssim_rdmult_scaling_factors at %s:%d\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1645,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->ssim_rdmult_scaling_factors\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1648 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_create_compressor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*cpi).tpl_rdmult_scaling_factors = aom_calloc(
                (num_rows * num_cols) as usize,
                ::core::mem::size_of::<f64>() as usize,
            ) as *mut f64;
            if ((*cpi).tpl_rdmult_scaling_factors).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->tpl_rdmult_scaling_factors at %s:%d\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1648,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->tpl_rdmult_scaling_factors\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            let prev_deltaq_params: *mut DeltaQuantParams =
                &raw mut (*cpi).enc_quant_dequant_params.prev_deltaq_params;
            (*prev_deltaq_params).y_dc_delta_q = i32::MAX;
            (*prev_deltaq_params).u_dc_delta_q = i32::MAX;
            (*prev_deltaq_params).v_dc_delta_q = i32::MAX;
            (*prev_deltaq_params).u_ac_delta_q = i32::MAX;
            (*prev_deltaq_params).v_ac_delta_q = i32::MAX;
            av1_init_quantizer(
                &raw mut (*cpi).enc_quant_dequant_params,
                &raw mut (*cm).quant_params,
                (*(*cm).seq_params).bit_depth,
                (*cpi).oxcf.algo_cfg.sharpness,
            );
            av1_qm_init(&raw mut (*cm).quant_params, av1_num_planes(cm));
            av1_loop_filter_init(cm as *mut AV1Common);
            (*cm).superres_scale_denominator = SCALE_NUMERATOR as u8;
            (*cm).superres_upscaled_width = (*oxcf).frm_dim_cfg.width;
            (*cm).superres_upscaled_height = (*oxcf).frm_dim_cfg.height;
            av1_loop_restoration_precal();
            (*cpi).second_pass_log_stream = 0 as *mut FILE;
            (*cpi).use_ducky_encode = 0;
            (*(*cm).error).setjmp = 0;
            return cpi as *mut AV1_COMP;
        }) {
            Some(value) => return value,
            None => {
                (*(*cm).error).setjmp = 0;
                av1_remove_compressor(cpi);
                return 0 as *mut AV1_COMP;
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_remove_primary_compressor"
)]
pub unsafe extern "C-unwind" fn av1_remove_primary_compressor(ppi: *mut AV1_PRIMARY) {
    if ppi.is_null() {
        return;
    }
    av1_tf_info_free(&raw mut (*ppi).tf_info);
    let mut i: i32 = 0;
    while i < MAX_NUM_OPERATING_POINTS {
        aom_free((*ppi).level_params.level_info[i as usize] as *mut core::ffi::c_void);
        i += 1;
    }
    av1_lookahead_destroy((*ppi).lookahead);
    aom_free((*ppi).tpl_sb_rdmult_scaling_factors as *mut core::ffi::c_void);
    (*ppi).tpl_sb_rdmult_scaling_factors = 0 as *mut f64;
    let tpl_data: *mut TplParams = &raw mut (*ppi).tpl_data;
    aom_free((*tpl_data).txfm_stats_list as *mut core::ffi::c_void);
    let mut frame: i32 = 0;
    while frame < MAX_LAG_BUFFERS {
        aom_free((*tpl_data).tpl_stats_pool[frame as usize] as *mut core::ffi::c_void);
        aom_free_frame_buffer(
            &raw mut *((*tpl_data).tpl_rec_pool)
                .as_mut_ptr()
                .offset(frame as isize),
        );
        aom_free_frame_buffer(&raw mut (*tpl_data).prev_gop_arf_src);
        aom_free_frame_buffer(&raw mut (*tpl_data).prev_gop_arf_tpl_recon);
        (*tpl_data).prev_gop_arf_disp_order = -1 as i64;
        (*tpl_data).tpl_stats_pool[frame as usize] = 0 as *mut TplDepStats;
        frame += 1;
    }
    av1_tpl_dealloc(&raw mut (*tpl_data).tpl_mt_sync);
    av1_terminate_workers(ppi);
    free_thread_data(ppi);
    aom_free((*ppi).p_mt_info.tile_thr_data as *mut core::ffi::c_void);
    (*ppi).p_mt_info.tile_thr_data = 0 as *mut EncWorkerData;
    aom_free((*ppi).p_mt_info.workers as *mut core::ffi::c_void);
    (*ppi).p_mt_info.workers = 0 as *mut AVxWorker;
    (*ppi).p_mt_info.num_workers = 0;
    aom_free(ppi as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_remove_compressor")]
pub unsafe extern "C-unwind" fn av1_remove_compressor(cpi: *mut AV1_COMP) {
    if cpi.is_null() {
        return;
    }
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if !((*cm).error).is_null() {
        memset(
            ((*(*cm).error).detail).as_mut_ptr() as *mut core::ffi::c_void,
            'A' as i32,
            (::core::mem::size_of::<[core::ffi::c_char; 200]>() as usize).wrapping_sub(1 as usize),
        );
        (*(*cm).error).detail[(::core::mem::size_of::<[core::ffi::c_char; 200]>() as usize)
            .wrapping_sub(1 as usize) as usize] = '\0' as i32 as core::ffi::c_char;
        aom_free((*cm).error as *mut core::ffi::c_void);
    }
    aom_free((*cpi).td.tctx as *mut core::ffi::c_void);
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let enc_row_mt_mutex_: *mut pthread_mutex_t = (*mt_info).enc_row_mt.mutex_;
    let enc_row_mt_cond_: *mut pthread_cond_t = (*mt_info).enc_row_mt.cond_;
    let gm_mt_mutex_: *mut pthread_mutex_t = (*mt_info).gm_sync.mutex_;
    let tpl_error_mutex_: *mut pthread_mutex_t = (*mt_info).tpl_row_mt.mutex_;
    let pack_bs_mt_mutex_: *mut pthread_mutex_t = (*mt_info).pack_bs_sync.mutex_;
    if !enc_row_mt_mutex_.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(enc_row_mt_mutex_));
        aom_free(enc_row_mt_mutex_ as *mut core::ffi::c_void);
    }
    if !enc_row_mt_cond_.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::CondDestroy(enc_row_mt_cond_));
        aom_free(enc_row_mt_cond_ as *mut core::ffi::c_void);
    }
    if !gm_mt_mutex_.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(gm_mt_mutex_));
        aom_free(gm_mt_mutex_ as *mut core::ffi::c_void);
    }
    if !tpl_error_mutex_.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(tpl_error_mutex_));
        aom_free(tpl_error_mutex_ as *mut core::ffi::c_void);
    }
    if !pack_bs_mt_mutex_.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(pack_bs_mt_mutex_));
        aom_free(pack_bs_mt_mutex_ as *mut core::ffi::c_void);
    }
    av1_row_mt_mem_dealloc(cpi);
    if (*mt_info).num_workers > 1 {
        av1_row_mt_sync_mem_dealloc(&raw mut (*(*cpi).ppi).intra_row_mt_sync);
        av1_loop_filter_dealloc(&raw mut (*mt_info).lf_row_sync);
        av1_cdef_mt_dealloc(&raw mut (*mt_info).cdef_sync);
        av1_loop_restoration_dealloc(&raw mut (*mt_info).lr_row_sync);
        av1_tf_mt_dealloc(&raw mut (*mt_info).tf_sync);
    }
    dealloc_compressor_data(cpi);
    av1_ext_part_delete(&raw mut (*cpi).ext_part_controller);
    av1_remove_common(cm as *mut AV1Common);
    aom_free(cpi as *mut core::ffi::c_void);
}
unsafe extern "C-unwind" fn generate_psnr_packet(cpi: *mut AV1_COMP) {
    let mut pkt: aom_codec_cx_pkt = aom_codec_cx_pkt {
        kind: AOM_CODEC_CX_FRAME_PKT,
        data: aom_codec_cx_pkt_data {
            frame: aom_codec_cx_pkt_frame {
                buf: 0 as *mut core::ffi::c_void,
                sz: 0,
                pts: 0,
                duration: 0,
                flags: 0,
                partition_id: 0,
                vis_frame_size: 0,
            },
        },
    };
    let mut i: i32 = 0;
    let mut psnr: PSNR_STATS = PSNR_STATS {
        psnr: [0.; 4],
        sse: [0; 4],
        samples: [0; 4],
        psnr_hbd: [0.; 4],
        sse_hbd: [0; 4],
        samples_hbd: [0; 4],
    };
    let in_bit_depth: u32 = (*cpi).oxcf.input_cfg.input_bit_depth as u32;
    let bit_depth: u32 = (*cpi).td.mb.e_mbd.bd as u32;
    aom_calc_highbd_psnr(
        (*cpi).source,
        &raw mut (*(*cpi).common.cur_frame).buf,
        &raw mut psnr,
        bit_depth as u32,
        in_bit_depth as u32,
    );
    i = 0;
    while i < 4 {
        pkt.data.psnr.samples[i as usize] = psnr.samples[i as usize] as u32;
        pkt.data.psnr.sse[i as usize] = psnr.sse[i as usize];
        pkt.data.psnr.psnr[i as usize] = psnr.psnr[i as usize];
        i += 1;
    }
    if (*(*cpi).source).flags & YV12_FLAG_HIGHBITDEPTH != 0 && in_bit_depth < bit_depth {
        i = 0;
        while i < 4 {
            pkt.data.psnr.samples_hbd[i as usize] = psnr.samples_hbd[i as usize] as u32;
            pkt.data.psnr.sse_hbd[i as usize] = psnr.sse_hbd[i as usize];
            pkt.data.psnr.psnr_hbd[i as usize] = psnr.psnr_hbd[i as usize];
            i += 1;
        }
    }
    pkt.kind = AOM_CODEC_PSNR_PKT;
    aom_codec_pkt_list_add((*(*cpi).ppi).output_pkt_list, &raw mut pkt);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_use_as_reference")]
pub unsafe extern "C-unwind" fn av1_use_as_reference(
    ext_ref_frame_flags: *mut i32,
    ref_frame_flags: i32,
) -> i32 {
    if ref_frame_flags > (1 << INTER_REFS_PER_FRAME as i32) - 1 {
        return -1;
    }
    *ext_ref_frame_flags = ref_frame_flags;
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_copy_reference_enc"
)]
pub unsafe extern "C-unwind" fn av1_copy_reference_enc(
    cpi: *mut AV1_COMP,
    idx: i32,
    sd: *mut YV12_BUFFER_CONFIG,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let cfg: *mut YV12_BUFFER_CONFIG = get_ref_frame(cm, idx);
    if !cfg.is_null() {
        aom_yv12_copy_frame_c(cfg, sd as *mut yv12_buffer_config, num_planes);
        return 0;
    } else {
        return -1;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_reference_enc")]
pub unsafe extern "C-unwind" fn av1_set_reference_enc(
    cpi: *mut AV1_COMP,
    idx: i32,
    sd: *mut YV12_BUFFER_CONFIG,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let cfg: *mut YV12_BUFFER_CONFIG = get_ref_frame(cm, idx);
    if !cfg.is_null() {
        aom_yv12_copy_frame_c(sd, cfg as *mut yv12_buffer_config, num_planes);
        return 0;
    } else {
        return -1;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_mv_search_params"
)]
pub unsafe extern "C-unwind" fn av1_set_mv_search_params(cpi: *mut AV1_COMP) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mv_search_params: *mut MotionVectorSearchParams = &raw mut (*cpi).mv_search_params;
    let max_mv_def: i32 = if (*cm).width > (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    };
    (*mv_search_params).mv_step_param = av1_init_search_range(max_mv_def);
    if (*cpi).sf.mv_sf.auto_mv_step_size != 0 {
        if frame_is_intra_only(cm) != 0 {
            (*mv_search_params).max_mv_magnitude = max_mv_def;
        } else {
            let cur_update_type: FRAME_UPDATE_TYPE =
                (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize];
            let use_auto_mv_step: i32 =
                (((*cm).show_frame != 0 || cur_update_type as i32 == INTNL_ARF_UPDATE as i32)
                    && (*mv_search_params).max_mv_magnitude != -1
                    && (*cpi).sf.mv_sf.auto_mv_step_size >= 2) as i32;
            if use_auto_mv_step != 0 {
                (*mv_search_params).mv_step_param = av1_init_search_range(
                    if max_mv_def < 2 * (*mv_search_params).max_mv_magnitude {
                        max_mv_def
                    } else {
                        2 * (*mv_search_params).max_mv_magnitude
                    },
                );
            }
            if (*cpi).do_frame_data_update {
                (*mv_search_params).max_mv_magnitude = -1;
            }
        }
    }
}
unsafe extern "C-unwind" fn estimate_screen_content(
    cpi: *mut AV1_COMP,
    features: *mut FeatureFlags,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let xd: *const MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    let src: *const u8 = (*(*cpi).unfiltered_source)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer;
    if cfg!(debug_assertions) as i32 != 0 && src.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"src != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            2061 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"estimate_screen_content\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let use_hbd: i32 = (*(*cpi).unfiltered_source).flags & YV12_FLAG_HIGHBITDEPTH;
    let stride: i32 = (*(*cpi).unfiltered_source)
        .c2rust_unnamed_3
        .c2rust_unnamed
        .y_stride;
    let width: i32 = (*(*cpi).unfiltered_source)
        .c2rust_unnamed
        .c2rust_unnamed
        .y_width;
    let height: i32 = (*(*cpi).unfiltered_source)
        .c2rust_unnamed_0
        .c2rust_unnamed
        .y_height;
    let area: i64 = width as i64 * height as i64;
    let bd: i32 = (*(*cm).seq_params).bit_depth as i32;
    let kBlockWidth_0: i32 = 16;
    let kBlockHeight_0: i32 = 16;
    let kBlockArea_0: i32 = kBlockWidth_0 * kBlockHeight_0;
    let kColorThresh: i32 = 4;
    let kVarThresh: u32 = 0 as u32;
    let mut counts_1: i64 = 0 as i64;
    let mut counts_2: i64 = 0 as i64;
    let mut r: i32 = 0;
    while r + kBlockHeight_0 <= height {
        let mut c: i32 = 0;
        while c + kBlockWidth_0 <= width {
            let mut count_buf: [i32; 256] = [0; 256];
            let this_src: *const u8 = src.offset((r * stride) as isize).offset(c as isize);
            let mut n_colors: i32 = 0;
            if use_hbd != 0 {
                av1_count_colors_highbd(
                    this_src,
                    stride,
                    kBlockHeight_0,
                    kBlockWidth_0,
                    bd,
                    0 as *mut i32,
                    count_buf.as_mut_ptr(),
                    &raw mut n_colors,
                    0 as *mut i32,
                );
            } else {
                av1_count_colors(
                    this_src,
                    stride,
                    kBlockHeight_0,
                    kBlockWidth_0,
                    count_buf.as_mut_ptr(),
                    &raw mut n_colors,
                );
            }
            if n_colors > 1 && n_colors <= kColorThresh {
                counts_1 += 1;
                let mut buf: buf_2d = buf_2d {
                    buf: 0 as *mut u8,
                    buf0: 0 as *mut u8,
                    width: 0,
                    height: 0,
                    stride: 0,
                };
                buf.stride = stride;
                buf.buf = this_src as *mut u8;
                let var: u32 = av1_get_perpixel_variance(
                    cpi,
                    xd,
                    &raw mut buf,
                    BLOCK_16X16,
                    AOM_PLANE_Y,
                    use_hbd,
                ) as u32;
                if var > kVarThresh {
                    counts_2 += 1;
                }
            }
            c += kBlockWidth_0;
        }
        r += kBlockHeight_0;
    }
    (*features).allow_screen_content_tools = counts_1 * kBlockArea_0 as i64 * 10 as i64 > area;
    (*features).allow_intrabc = (*features).allow_screen_content_tools as i32 != 0
        && counts_2 * kBlockArea_0 as i64 * 12 as i64 > area;
    (*cpi).use_screen_content_tools = (*features).allow_screen_content_tools as i32;
    (*cpi).is_screen_content_type = ((*features).allow_intrabc as i32 != 0
        || counts_1 * kBlockArea_0 as i64 * 10 as i64 > area * 4 as i64
            && counts_2 * kBlockArea_0 as i64 * 30 as i64 > area)
        as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_find_dominant_value"
)]
pub unsafe extern "C-unwind" fn av1_find_dominant_value(
    src: *const u8,
    stride: i32,
    rows: i32,
    cols: i32,
) -> u8 {
    let mut value_count: [u32; 256] = [
        0 as u32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut dominant_value_count: u32 = 0 as u32;
    let mut dominant_value: u8 = 0 as u8;
    let mut r: i32 = 0;
    while r < rows {
        let mut c: i32 = 0;
        while c < cols {
            let value: u8 = *src.offset((r as isize * stride as isize + c as isize) as isize);
            value_count[value as usize] = (value_count[value as usize]).wrapping_add(1);
            if value_count[value as usize] > dominant_value_count {
                dominant_value = value;
                dominant_value_count = value_count[value as usize];
            }
            c += 1;
        }
        r += 1;
    }
    return dominant_value;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_dilate_block")]
pub unsafe extern "C-unwind" fn av1_dilate_block(
    src: *const u8,
    src_stride: i32,
    dilated: *mut u8,
    dilated_stride: i32,
    rows: i32,
    cols: i32,
) {
    let dominant_value: u8 = av1_find_dominant_value(src, src_stride, rows, cols);
    let mut r: i32 = 0;
    while r < rows {
        let mut c: i32 = 0;
        while c < cols {
            let value: u8 = *src.offset((r as isize * src_stride as isize + c as isize) as isize);
            *dilated.offset((r as isize * dilated_stride as isize + c as isize) as isize) = value;
            c += 1;
        }
        r += 1;
    }
    let mut r_0: i32 = 0;
    while r_0 < rows {
        let mut c_0: i32 = 0;
        while c_0 < cols {
            let value_0: u8 =
                *src.offset((r_0 as isize * src_stride as isize + c_0 as isize) as isize);
            if value_0 as i32 == dominant_value as i32 {
                if r_0 != 0 {
                    *dilated.offset(
                        ((r_0 - 1) as isize * dilated_stride as isize + c_0 as isize) as isize,
                    ) = value_0;
                }
                if r_0 != rows - 1 {
                    *dilated.offset(
                        ((r_0 + 1) as isize * dilated_stride as isize + c_0 as isize) as isize,
                    ) = value_0;
                }
                if c_0 != 0 {
                    *dilated.offset(
                        (r_0 as isize * dilated_stride as isize + (c_0 - 1) as isize) as isize,
                    ) = value_0;
                }
                if c_0 != cols - 1 {
                    *dilated.offset(
                        (r_0 as isize * dilated_stride as isize + (c_0 + 1) as isize) as isize,
                    ) = value_0;
                }
                if r_0 != 0 && c_0 != 0 {
                    *dilated.offset(
                        ((r_0 - 1) as isize * dilated_stride as isize + (c_0 - 1) as isize)
                            as isize,
                    ) = value_0;
                }
                if r_0 != 0 && c_0 != cols - 1 {
                    *dilated.offset(
                        ((r_0 - 1) as isize * dilated_stride as isize + (c_0 + 1) as isize)
                            as isize,
                    ) = value_0;
                }
                if r_0 != rows - 1 && c_0 != 0 {
                    *dilated.offset(
                        ((r_0 + 1) as isize * dilated_stride as isize + (c_0 - 1) as isize)
                            as isize,
                    ) = value_0;
                }
                if r_0 != rows - 1 && c_0 != cols - 1 {
                    *dilated.offset(
                        ((r_0 + 1) as isize * dilated_stride as isize + (c_0 + 1) as isize)
                            as isize,
                    ) = value_0;
                }
            }
            c_0 += 1;
        }
        r_0 += 1;
    }
}
unsafe extern "C-unwind" fn estimate_screen_content_antialiasing_aware(
    cpi: *mut AV1_COMP,
    features: *mut FeatureFlags,
) {
    let fast_detection: bool = (*cpi).sf.hl_sf.screen_detection_mode2_fast_detection != 0;
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let xd: *const MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    let src: *const u8 = (*(*cpi).unfiltered_source)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer;
    if cfg!(debug_assertions) as i32 != 0 && src.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"src != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            2250 as u32,
            (::core::mem::transmute::<[u8; 43], [core::ffi::c_char; 43]>(
                *b"estimate_screen_content_antialiasing_aware\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let use_hbd: i32 = (*(*cpi).unfiltered_source).flags & YV12_FLAG_HIGHBITDEPTH;
    let stride: i32 = (*(*cpi).unfiltered_source)
        .c2rust_unnamed_3
        .c2rust_unnamed
        .y_stride;
    let width: i32 = (*(*cpi).unfiltered_source)
        .c2rust_unnamed
        .c2rust_unnamed
        .y_width;
    let height: i32 = (*(*cpi).unfiltered_source)
        .c2rust_unnamed_0
        .c2rust_unnamed
        .y_height;
    let area: i64 = width as i64 * height as i64;
    let bd: i32 = (*(*cm).seq_params).bit_depth as i32;
    let mut downconv_blk: [u8; 256] = [0; 256];
    let mut dilated_blk: [u8; 256] = [0; 256];
    let kSimpleColorThresh: i32 = 4;
    let kComplexInitialColorThresh: i32 = 40;
    let kComplexFinalColorThresh: i32 = 6;
    let kVarThresh: i32 = 5;
    let mut count_palette: i64 = 0 as i64;
    let mut count_intrabc: i64 = 0 as i64;
    let mut count_photo: i64 = 0 as i64;
    let multiplier: i32 = if fast_detection as i32 != 0 { 2 } else { 1 };
    let mut r: i32 = 0;
    while r + kBlockHeight as i32 <= height {
        let initial_col: i32 = if fast_detection as i32 != 0 && r / kBlockHeight as i32 % 2 != 0 {
            kBlockWidth as i32 as i32
        } else {
            0
        };
        let mut c: i32 = initial_col;
        while c + kBlockWidth as i32 <= width {
            let blk_src: *const u8 = src
                .offset((r as isize * stride as isize) as isize)
                .offset(c as isize);
            let mut blk: *const u8 = blk_src;
            let mut blk_stride: i32 = stride;
            if use_hbd != 0 {
                let blk_src_hbd: *const u16 = ((blk_src as usize) << 1) as *mut u16;
                let mut blk_r: i32 = 0;
                while blk_r < kBlockHeight as i32 {
                    let mut blk_c: i32 = 0;
                    while blk_c < kBlockWidth as i32 {
                        let downconv_val: i32 = *blk_src_hbd
                            .offset((blk_r as isize * stride as isize + blk_c as isize) as isize)
                            as i32
                            >> bd - 8;
                        if cfg!(debug_assertions) as i32 != 0 && !(downconv_val < 1 << 8) {
                            crate::platform::ferrisma_assert_fail(
                                b"downconv_val < (1 << 8)\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                2330 as u32,
                                (::core::mem::transmute::<[u8; 43], [core::ffi::c_char; 43]>(
                                    *b"estimate_screen_content_antialiasing_aware\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        downconv_blk[(blk_r as isize * kBlockWidth as i32 as isize + blk_c as isize)
                            as usize] = downconv_val as u8;
                        blk_c += 1;
                    }
                    blk_r += 1;
                }
                blk = downconv_blk.as_mut_ptr();
                blk_stride = kBlockWidth as i32;
            }
            let mut number_of_colors: i32 = 0;
            let mut under_threshold: bool = av1_count_colors_with_threshold(
                blk,
                blk_stride,
                kBlockHeight as i32,
                kBlockWidth as i32,
                kComplexInitialColorThresh,
                &raw mut number_of_colors,
            );
            if number_of_colors > 1 && under_threshold as i32 != 0 {
                let mut buf: buf_2d = buf_2d {
                    buf: 0 as *mut u8,
                    buf0: 0 as *mut u8,
                    width: 0,
                    height: 0,
                    stride: 0,
                };
                buf.stride = stride;
                buf.buf = blk_src as *mut u8;
                if number_of_colors <= kSimpleColorThresh {
                    count_palette += 1;
                    let var: i32 = av1_get_perpixel_variance(
                        cpi,
                        xd,
                        &raw mut buf,
                        BLOCK_16X16,
                        AOM_PLANE_Y,
                        use_hbd,
                    ) as i32;
                    if var > kVarThresh {
                        count_intrabc += 1;
                    }
                } else {
                    av1_dilate_block(
                        blk,
                        blk_stride,
                        dilated_blk.as_mut_ptr(),
                        kBlockWidth as i32,
                        kBlockHeight as i32,
                        kBlockWidth as i32,
                    );
                    under_threshold = av1_count_colors_with_threshold(
                        dilated_blk.as_mut_ptr(),
                        kBlockWidth as i32,
                        kBlockHeight as i32,
                        kBlockWidth as i32,
                        kComplexFinalColorThresh,
                        &raw mut number_of_colors,
                    );
                    if under_threshold {
                        let var_0: i32 = av1_get_perpixel_variance(
                            cpi,
                            xd,
                            &raw mut buf,
                            BLOCK_16X16,
                            AOM_PLANE_Y,
                            use_hbd,
                        ) as i32;
                        if var_0 > kVarThresh {
                            count_palette += 1;
                            count_intrabc += 1;
                        }
                    }
                }
            } else if number_of_colors > kComplexInitialColorThresh {
                count_photo += 1;
            }
            c += kBlockWidth as i32 * multiplier;
        }
        r += kBlockHeight as i32;
    }
    if fast_detection {
        count_photo *= multiplier as i64;
        count_palette *= multiplier as i64;
        count_intrabc *= multiplier as i64;
    }
    (*features).allow_screen_content_tools =
        (count_palette - count_photo / 16 as i64) * kBlockArea as i32 as i64 * 10 as i64 > area;
    (*features).allow_intrabc = (*features).allow_screen_content_tools as i32 != 0
        && (count_intrabc - count_photo / 16 as i64) * kBlockArea as i32 as i64 * 12 as i64 > area;
    (*cpi).use_screen_content_tools = (*features).allow_screen_content_tools as i32;
    (*cpi).is_screen_content_type = ((*features).allow_intrabc as i32 != 0
        || count_palette * kBlockArea as i32 as i64 * 15 as i64 > area * 4 as i64
            && count_intrabc * kBlockArea as i32 as i64 * 30 as i64 > area)
        as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_screen_content_options"
)]
pub unsafe extern "C-unwind" fn av1_set_screen_content_options(
    cpi: *mut AV1_COMP,
    features: *mut FeatureFlags,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    if (*(*cm).seq_params).force_screen_content_tools as i32 != 2 {
        (*features).allow_intrabc = (*(*cm).seq_params).force_screen_content_tools != 0;
        (*features).allow_screen_content_tools = (*features).allow_intrabc;
        return;
    }
    if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32 {
        (*features).allow_screen_content_tools = 1 != 0;
        (*features).allow_intrabc =
            if (*cpi).oxcf.mode as i32 == REALTIME as i32 && (*cpi).sf.rt_sf.rt_use_intrabc == 0 {
                0
            } else {
                1
            } != 0;
        (*cpi).is_screen_content_type = 1;
        (*cpi).use_screen_content_tools = 1;
        return;
    }
    if (*cpi).oxcf.mode as i32 == REALTIME as i32 {
        (*features).allow_intrabc = 0 != 0;
        (*features).allow_screen_content_tools = (*features).allow_intrabc;
        return;
    }
    if (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0 && (*cpi).sf.rt_sf.hybrid_intra_pickmode == 0 {
        (*features).allow_intrabc = 0 != 0;
        (*features).allow_screen_content_tools = (*features).allow_intrabc;
        return;
    }
    if (*cpi).oxcf.algo_cfg.screen_detection_mode as u32
        == AOM_SCREEN_DETECTION_ANTIALIASING_AWARE as i32 as u32
    {
        estimate_screen_content_antialiasing_aware(cpi, features);
    } else {
        estimate_screen_content(cpi, features);
    };
}
unsafe extern "C-unwind" fn init_motion_estimation(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mv_search_params: *mut MotionVectorSearchParams = &raw mut (*cpi).mv_search_params;
    let aligned_width: i32 = (*cm).width + 7 & !(7);
    let y_stride: i32 = aom_calc_y_stride(aligned_width, (*cpi).oxcf.border_in_pixels) as i32;
    let lookahead_y_stride: i32 = if !((*cpi).unscaled_source).is_null() {
        (*(*cpi).unscaled_source)
            .c2rust_unnamed_3
            .c2rust_unnamed
            .y_stride
    } else {
        (*((*(*(*cpi).ppi).lookahead).buf).offset(0))
            .img
            .c2rust_unnamed_3
            .c2rust_unnamed
            .y_stride
    };
    let y_stride_src: i32 = if (*cpi).oxcf.frm_dim_cfg.width != (*cm).width
        || (*cpi).oxcf.frm_dim_cfg.height != (*cm).height
        || av1_superres_scaled(cm) != 0
    {
        y_stride
    } else {
        lookahead_y_stride
    };
    let fpf_y_stride: i32 = if !((*cm).cur_frame).is_null() {
        (*(*cm).cur_frame)
            .buf
            .c2rust_unnamed_3
            .c2rust_unnamed
            .y_stride
    } else {
        y_stride
    };
    let should_update: i32 = ((*mv_search_params).search_site_cfg[SS_CFG_SRC as i32 as usize]
        [DIAMOND as i32 as usize]
        .stride
        == 0
        || (*mv_search_params).search_site_cfg[SS_CFG_LOOKAHEAD as i32 as usize]
            [DIAMOND as i32 as usize]
            .stride
            == 0
        || (*mv_search_params).search_site_cfg[SS_CFG_FPF as i32 as usize][DIAMOND as i32 as usize]
            .stride
            == 0
        || y_stride
            != (*mv_search_params).search_site_cfg[SS_CFG_SRC as i32 as usize]
                [DIAMOND as i32 as usize]
                .stride
        || y_stride_src
            != (*mv_search_params).search_site_cfg[SS_CFG_LOOKAHEAD as i32 as usize]
                [DIAMOND as i32 as usize]
                .stride
        || fpf_y_stride
            != (*mv_search_params).search_site_cfg[SS_CFG_FPF as i32 as usize]
                [DIAMOND as i32 as usize]
                .stride) as i32;
    if should_update == 0 {
        return;
    }
    let mut i: SEARCH_METHODS = DIAMOND as i32 as SEARCH_METHODS;
    while (i as i32) < NUM_DISTINCT_SEARCH_METHODS as i32 {
        let level: i32 = if i as i32 == NSTEP_8PT as i32 || i as i32 == CLAMPED_DIAMOND as i32 {
            1
        } else {
            0
        };
        (av1_init_motion_compensation[i as usize]).expect("non-null function pointer")(
            &raw mut *(*((*mv_search_params).search_site_cfg)
                .as_mut_ptr()
                .offset(SS_CFG_SRC as i32 as isize))
            .as_mut_ptr()
            .offset(i as isize),
            y_stride,
            level,
        );
        (av1_init_motion_compensation[i as usize]).expect("non-null function pointer")(
            &raw mut *(*((*mv_search_params).search_site_cfg)
                .as_mut_ptr()
                .offset(SS_CFG_LOOKAHEAD as i32 as isize))
            .as_mut_ptr()
            .offset(i as isize),
            y_stride_src,
            level,
        );
        i = i.wrapping_add(1);
    }
    av1_init_motion_fpf(
        &raw mut *(*((*mv_search_params).search_site_cfg)
            .as_mut_ptr()
            .offset(SS_CFG_FPF as i32 as isize))
        .as_mut_ptr()
        .offset(DIAMOND as i32 as isize),
        fpf_y_stride,
    );
    let mut i_0: SEARCH_METHODS = NSTEP as i32 as SEARCH_METHODS;
    while (i_0 as i32) < NUM_DISTINCT_SEARCH_METHODS as i32 {
        memcpy(
            &raw mut *(*((*mv_search_params).search_site_cfg)
                .as_mut_ptr()
                .offset(SS_CFG_FPF as i32 as isize))
            .as_mut_ptr()
            .offset(i_0 as isize) as *mut search_site_config as *mut core::ffi::c_void,
            &raw mut *(*((*mv_search_params).search_site_cfg)
                .as_mut_ptr()
                .offset(SS_CFG_FPF as i32 as isize))
            .as_mut_ptr()
            .offset(DIAMOND as i32 as isize) as *mut search_site_config
                as *const core::ffi::c_void,
            ::core::mem::size_of::<search_site_config>() as usize,
        );
        i_0 = i_0.wrapping_add(1);
    }
}
unsafe extern "C-unwind" fn init_ref_frame_bufs(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut i: i32 = 0;
    if !((*cm).cur_frame).is_null() {
        (*(*cm).cur_frame).ref_count -= 1;
        (*cm).cur_frame = 0 as *mut RefCntBuffer;
    }
    i = 0;
    while i < REF_FRAMES as i32 {
        if !((*cm).ref_frame_map[i as usize]).is_null() {
            (*(*cm).ref_frame_map[i as usize]).ref_count -= 1;
            (*cm).ref_frame_map[i as usize] = 0 as *mut RefCntBuffer;
        }
        i += 1;
    }
    #[cfg(debug_assertions)]
    {
        let pool: *mut BufferPool = (*cm).buffer_pool;
        i = 0;
        while i < (*pool).num_frame_bufs as i32 {
            if cfg!(debug_assertions) as i32 != 0
                && !((*((*pool).frame_bufs).offset(i as isize)).ref_count == 0)
            {
                crate::platform::ferrisma_assert_fail(
                    b"pool->frame_bufs[i].ref_count == 0\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2570 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"init_ref_frame_bufs\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            i += 1;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_check_initial_width"
)]
pub unsafe extern "C-unwind" fn av1_check_initial_width(
    cpi: *mut AV1_COMP,
    use_highbitdepth: i32,
    subsampling_x: i32,
    subsampling_y: i32,
) -> aom_codec_err_t {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let seq_params: *mut SequenceHeader = (*cm).seq_params;
    if !(*cpi).frame_size_related_setup_done
        || (*seq_params).use_highbitdepth as i32 != use_highbitdepth
        || (*seq_params).subsampling_x != subsampling_x
        || (*seq_params).subsampling_y != subsampling_y
    {
        (*seq_params).subsampling_x = subsampling_x;
        (*seq_params).subsampling_y = subsampling_y;
        (*seq_params).use_highbitdepth = use_highbitdepth as u8;
        av1_set_speed_features_framesize_independent(cpi as *mut AV1_COMP, (*cpi).oxcf.speed);
        av1_set_speed_features_framesize_dependent(cpi as *mut AV1_COMP, (*cpi).oxcf.speed);
        if is_stat_generation_stage(cpi) == 0 {
            if !av1_tf_info_alloc(&raw mut (*(*cpi).ppi).tf_info, cpi) {
                return AOM_CODEC_MEM_ERROR;
            }
        }
        init_ref_frame_bufs(cpi);
        init_motion_estimation(cpi);
        (*cpi).initial_mbs = (*cm).mi_params.MBs;
        (*cpi).frame_size_related_setup_done = 1 != 0;
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn set_size_literal(cpi: *mut AV1_COMP, width: i32, height: i32) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let err: aom_codec_err_t = av1_check_initial_width(
        cpi,
        (*(*cm).seq_params).use_highbitdepth as i32,
        (*(*cm).seq_params).subsampling_x,
        (*(*cm).seq_params).subsampling_y,
    );
    if err as u32 != AOM_CODEC_OK as i32 as u32 {
        aom_internal_error(
            (*cm).error,
            err,
            b"av1_check_initial_width() failed\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if width <= 0 || height <= 0 {
        return 1;
    }
    (*cm).width = width;
    (*cm).height = height;
    if (*cm).width > (*cpi).data_alloc_width || (*cm).height > (*cpi).data_alloc_height {
        av1_free_context_buffers(cm as *mut AV1Common);
        av1_free_shared_coeff_buffer(&raw mut (*cpi).td.shared_coeff_buf);
        av1_free_sms_tree(&raw mut (*cpi).td);
        av1_free_pmc((*cpi).td.firstpass_ctx, av1_num_planes(cm));
        (*cpi).td.firstpass_ctx = 0 as *mut PICK_MODE_CONTEXT;
        alloc_compressor_data(cpi);
        realloc_segmentation_maps(cpi);
        (*cpi).data_alloc_width = if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
            (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width
        } else {
            (*cm).width
        };
        (*cpi).data_alloc_height = if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_height != 0 {
            (*cpi).oxcf.frm_dim_cfg.forced_max_frame_height
        } else {
            (*cm).height
        };
        (*cpi).frame_size_related_setup_done = 0 != 0;
    }
    alloc_mb_mode_info_buffers(cpi);
    av1_update_frame_size(cpi);
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_frame_size")]
pub unsafe extern "C-unwind" fn av1_set_frame_size(cpi: *mut AV1_COMP, width: i32, height: i32) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    let mut ref_frame: i32 = 0;
    if width != (*cm).width || height != (*cm).height {
        set_size_literal(cpi, width, height);
        (*cm).features.all_lossless =
            (*cm).features.coded_lossless as i32 != 0 && av1_superres_scaled(cm) == 0;
        av1_noise_estimate_init(&raw mut (*cpi).noise_estimate, (*cm).width, (*cm).height);
    }
    if is_stat_consumption_stage(cpi) != 0 {
        av1_set_target_rate(cpi as *mut AV1_COMP, (*cm).width, (*cm).height);
    }
    alloc_frame_mvs(cm, (*cm).cur_frame);
    let above_contexts: *mut CommonContexts = &raw mut (*cm).above_contexts;
    if (*above_contexts).num_planes < av1_num_planes(cm)
        || (*above_contexts).num_mi_cols < (*cm).mi_params.mi_cols
        || (*above_contexts).num_tile_rows < (*cm).tiles.rows
    {
        av1_free_above_context_buffers(above_contexts as *mut CommonContexts);
        if av1_alloc_above_context_buffers(
            above_contexts as *mut CommonContexts,
            (*cm).tiles.rows,
            (*cm).mi_params.mi_cols,
            av1_num_planes(cm),
        ) != 0
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate context buffers\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    let oxcf: *mut AV1EncoderConfig = &raw mut (*cpi).oxcf;
    (*oxcf).border_in_pixels = av1_get_enc_border_size(
        av1_is_resize_needed(oxcf),
        (*oxcf).kf_cfg.key_freq_max == 0,
        (*(*cm).seq_params).sb_size,
    );
    if aom_realloc_frame_buffer(
        &raw mut (*(*cm).cur_frame).buf,
        (*cm).width,
        (*cm).height,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        (*seq_params).use_highbitdepth as i32,
        (*cpi).oxcf.border_in_pixels,
        (*cm).features.byte_alignment,
        0 as *mut aom_codec_frame_buffer_t,
        None,
        core::ptr::null_mut::<core::ffi::c_void>(),
        (*cpi).alloc_pyramid,
        0,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate frame buffer\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if is_stat_generation_stage(cpi) == 0 {
        av1_init_cdef_worker(cpi);
    }
    if is_restoration_used(cm) != 0 {
        let mut i: i32 = 0;
        while i < num_planes {
            (*cm).rst_info[i as usize].frame_restoration_type = RESTORE_NONE;
            i += 1;
        }
        let is_sgr_enabled: bool = !(*cpi).sf.lpf_sf.disable_sgr_filter;
        av1_alloc_restoration_buffers(cm as *mut AV1Common, is_sgr_enabled);
        if (*(*cpi).ppi).p_mt_info.num_workers > 1 {
            av1_init_lr_mt_buffers(cpi);
        }
    }
    init_motion_estimation(cpi);
    let mut has_valid_ref_frame: i32 = 0;
    ref_frame = LAST_FRAME as i32;
    while ref_frame <= ALTREF_FRAME as i32 {
        let buf: *mut RefCntBuffer =
            get_ref_frame_buf(cm, ref_frame as MV_REFERENCE_FRAME) as *mut RefCntBuffer;
        if !buf.is_null() {
            let sf: *mut scale_factors = get_ref_scale_factors(cm, ref_frame as MV_REFERENCE_FRAME);
            av1_setup_scale_factors_for_frame(
                sf,
                (*buf).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                (*buf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                (*cm).width,
                (*cm).height,
            );
            has_valid_ref_frame |= av1_is_valid_scale(sf);
            if av1_is_scaled(sf) != 0 {
                aom_extend_frame_borders_c(&raw mut (*buf).buf, num_planes);
            }
        }
        ref_frame += 1;
    }
    let dropped_frame: bool = has_no_stats_stage(cpi) != 0
        && (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32
        && (*cpi).svc.spatial_layer_id > 0
        && (*cpi).oxcf.rc_cfg.target_bandwidth == 0 as i64;
    if frame_is_intra_only(cm) == 0 && has_valid_ref_frame == 0 && !dropped_frame {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_CORRUPT_FRAME,
            b"Can't find at least one reference frame with valid size\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    av1_setup_scale_factors_for_frame(
        &raw mut (*cm).sf_identity,
        (*cm).width,
        (*cm).height,
        (*cm).width,
        (*cm).height,
    );
    set_ref_ptrs(
        cm,
        xd,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
    );
}
#[inline]
unsafe extern "C-unwind" fn extend_borders_mt(
    cpi: *const AV1_COMP,
    stage: MULTI_THREADED_MODULES,
    plane: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    if (*cpi).mt_info.num_mod_workers[stage as usize] < 2 {
        return 0;
    }
    match stage as u32 {
        5 => return 0,
        7 => {
            return (is_cdef_used(cm) != 0
                && (*(*cpi).ppi).rtc_ref.non_reference_frame == 0
                && is_restoration_used(cm) == 0
                && av1_superres_scaled(cm) == 0) as i32;
        }
        8 => {
            return (is_restoration_used(cm) != 0
                && (*cm).rst_info[plane as usize].frame_restoration_type as u32
                    != RESTORE_NONE as i32 as u32) as i32;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2788 as u32,
                    (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                        *b"extend_borders_mt\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    return 0;
}
unsafe extern "C-unwind" fn cdef_restoration_frame(
    cpi: *mut AV1_COMP,
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    use_restoration: i32,
    use_cdef: i32,
    skip_apply_postproc_filters: u32,
) {
    if use_restoration != 0 {
        av1_loop_restoration_save_boundary_lines(
            &raw mut (*(*cm).cur_frame).buf,
            cm as *mut AV1Common,
            0,
        );
    }
    if use_cdef != 0 {
        let num_workers: i32 = (*cpi).mt_info.num_mod_workers[MOD_CDEF as i32 as usize];
        av1_cdef_search(cpi as *mut AV1_COMP);
        if skip_apply_postproc_filters & SKIP_APPLY_CDEF as i32 as u32 == 0 as u32 {
            if cfg!(debug_assertions) as i32 != 0 && (*(*cpi).ppi).rtc_ref.non_reference_frame != 0
            {
                crate::platform::ferrisma_assert_fail(
                    b"!cpi->ppi->rtc_ref.non_reference_frame\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2818 as u32,
                    (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                        *b"cdef_restoration_frame\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if num_workers > 1 {
                let do_extend_border: i32 = extend_borders_mt(cpi, MOD_CDEF, 0) as i32;
                av1_cdef_frame_mt(
                    cm,
                    xd,
                    (*cpi).mt_info.cdef_worker,
                    (*cpi).mt_info.workers,
                    &raw mut (*cpi).mt_info.cdef_sync,
                    num_workers,
                    Some(av1_cdef_init_fb_row_mt),
                    do_extend_border,
                );
            } else {
                av1_cdef_frame(
                    &raw mut (*(*cm).cur_frame).buf,
                    cm,
                    xd,
                    Some(av1_cdef_init_fb_row),
                );
            }
        }
    }
    let use_superres: i32 = av1_superres_scaled(cm) as i32;
    if use_superres != 0 {
        if skip_apply_postproc_filters & SKIP_APPLY_SUPERRES as i32 as u32 == 0 as u32 {
            av1_superres_post_encode(cpi);
        }
    }
    if use_restoration != 0 {
        let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
        let num_workers_0: i32 = (*mt_info).num_mod_workers[MOD_LR as i32 as usize];
        av1_loop_restoration_save_boundary_lines(
            &raw mut (*(*cm).cur_frame).buf,
            cm as *mut AV1Common,
            1,
        );
        av1_pick_filter_restoration((*cpi).source, cpi);
        if skip_apply_postproc_filters & SKIP_APPLY_RESTORATION as i32 as u32 == 0 as u32
            && ((*cm).rst_info[0].frame_restoration_type as u32 != RESTORE_NONE as i32 as u32
                || (*cm).rst_info[1].frame_restoration_type as u32 != RESTORE_NONE as i32 as u32
                || (*cm).rst_info[2].frame_restoration_type as u32 != RESTORE_NONE as i32 as u32)
        {
            if num_workers_0 > 1 {
                let do_extend_border_0: i32 = 1;
                av1_loop_restoration_filter_frame_mt(
                    &raw mut (*(*cm).cur_frame).buf,
                    cm as *mut AV1Common,
                    0,
                    (*mt_info).workers,
                    num_workers_0,
                    &raw mut (*mt_info).lr_row_sync,
                    &raw mut (*cpi).lr_ctxt as *mut AV1LrStruct as *mut core::ffi::c_void,
                    do_extend_border_0,
                );
            } else {
                av1_loop_restoration_filter_frame(
                    &raw mut (*(*cm).cur_frame).buf,
                    cm as *mut AV1Common,
                    0,
                    &raw mut (*cpi).lr_ctxt as *mut AV1LrStruct as *mut core::ffi::c_void,
                );
            }
        }
    }
}
unsafe extern "C-unwind" fn extend_frame_borders(cpi: *mut AV1_COMP) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mut plane: i32 = 0;
    while plane < av1_num_planes(cm) {
        let extend_border_done: bool = extend_borders_mt(cpi, MOD_CDEF, plane) != 0
            || extend_borders_mt(cpi, MOD_LR, plane) != 0;
        if !extend_border_done {
            let ybf: *const YV12_BUFFER_CONFIG = &raw mut (*(*cm).cur_frame).buf;
            aom_extend_frame_borders_plane_row_c(
                ybf as *const yv12_buffer_config,
                plane,
                0,
                (*ybf).c2rust_unnamed_2.crop_heights[(plane > 0) as i32 as usize],
            );
        }
        plane += 1;
    }
}
unsafe extern "C-unwind" fn loopfilter_frame(cpi: *mut AV1_COMP, cm: *mut AV1_COMMON) {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let num_workers: i32 = (*mt_info).num_mod_workers[MOD_LPF as i32 as usize];
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    (*cpi).td.mb.rdmult = (*cpi).rd.RDMULT;
    if cfg!(debug_assertions) as i32 != 0
        && !(is_lossless_requested(&raw mut (*cpi).oxcf.rc_cfg) == 0
            || (*cm).features.coded_lossless as i32 != 0 && (*cm).features.all_lossless as i32 != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(is_lossless_requested(&cpi->oxcf.rc_cfg), cm->features.coded_lossless && cm->features.all_lossless)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                as *const core::ffi::c_char,
            2902 as u32,
            (::core::mem::transmute::<
                [u8; 17],
                [core::ffi::c_char; 17],
            >(*b"loopfilter_frame\0"))
                .as_ptr(),
        );
    } else {
    };
    let use_loopfilter: i32 =
        (is_loopfilter_used(cm) != 0 && (*cpi).mt_info.pipeline_lpf_mt_with_enc == 0) as i32;
    let use_cdef: i32 = is_cdef_used(cm) as i32;
    let use_superres: i32 = av1_superres_scaled(cm) as i32;
    let use_restoration: i32 = is_restoration_used(cm) as i32;
    let skip_apply_postproc_filters: u32 = derive_skip_apply_postproc_filters(
        cpi,
        use_loopfilter,
        use_cdef,
        use_superres,
        use_restoration,
    ) as u32;
    if use_loopfilter != 0 {
        av1_pick_filter_level(
            (*cpi).source,
            cpi as *mut AV1_COMP,
            (*cpi).sf.lpf_sf.lpf_pick,
        );
        let lf: *mut loopfilter = &raw mut (*cm).lf;
        if ((*lf).filter_level[0] != 0 || (*lf).filter_level[1] != 0)
            && skip_apply_postproc_filters & SKIP_APPLY_LOOPFILTER as i32 as u32 == 0 as u32
        {
            if cfg!(debug_assertions) as i32 != 0 && (*(*cpi).ppi).rtc_ref.non_reference_frame != 0
            {
                crate::platform::ferrisma_assert_fail(
                    b"!cpi->ppi->rtc_ref.non_reference_frame\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2922 as u32,
                    (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                        *b"loopfilter_frame\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let lpf_opt_level: i32 = get_lpf_opt_level(&raw mut (*cpi).sf);
            av1_loop_filter_frame_mt(
                &raw mut (*(*cm).cur_frame).buf,
                cm as *mut AV1Common,
                xd as *mut macroblockd,
                0,
                num_planes,
                0,
                (*mt_info).workers,
                num_workers,
                &raw mut (*mt_info).lf_row_sync,
                lpf_opt_level,
            );
        }
    }
    cdef_restoration_frame(
        cpi,
        cm,
        xd,
        use_restoration,
        use_cdef,
        skip_apply_postproc_filters,
    );
}
unsafe extern "C-unwind" fn update_motion_stat(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let avg_cnt_zeromv: i32 =
        100 * (*cpi).rc.cnt_zeromv / ((*mi_params).mi_rows * (*mi_params).mi_cols);
    if (*(*cpi).ppi).use_svc == 0
        || (*(*cpi).ppi).use_svc != 0
            && (*((*cpi).svc.layer_context).offset((*cpi).svc.temporal_layer_id as isize))
                .is_key_frame
                == 0
            && (*cpi).svc.spatial_layer_id == (*cpi).svc.number_spatial_layers - 1
    {
        (*rc).avg_frame_low_motion = if (*rc).avg_frame_low_motion == 0 {
            avg_cnt_zeromv
        } else {
            (3 * (*rc).avg_frame_low_motion + avg_cnt_zeromv) / 4
        };
        if (*(*cpi).ppi).use_svc != 0 && (*svc).spatial_layer_id == (*svc).number_spatial_layers - 1
        {
            let mut i: i32 = 0;
            while i < (*svc).number_spatial_layers - 1 {
                let layer: i32 = i * (*svc).number_temporal_layers + (*svc).temporal_layer_id;
                let lc: *mut LAYER_CONTEXT =
                    &raw mut *((*svc).layer_context).offset(layer as isize) as *mut LAYER_CONTEXT;
                let lrc: *mut RATE_CONTROL = &raw mut (*lc).rc;
                (*lrc).avg_frame_low_motion = (*rc).avg_frame_low_motion;
                i += 1;
            }
        }
    }
}
unsafe extern "C-unwind" fn encode_without_recode(cpi: *mut AV1_COMP) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let q_cfg: *const QuantizationCfg = &raw mut (*cpi).oxcf.q_cfg;
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let resize_pending: i32 = is_frame_resize_pending(cpi) as i32;
    let mut top_index: i32 = 0;
    let mut bottom_index: i32 = 0;
    let mut q: i32 = 0;
    let unscaled: *mut YV12_BUFFER_CONFIG = (*cpi).unscaled_source;
    let mut filter_scaler: InterpFilter = (if (*(*cpi).ppi).use_svc != 0 {
        (*svc).downsample_filter_type[(*svc).spatial_layer_id as usize] as i32
    } else {
        EIGHTTAP_SMOOTH as i32
    }) as InterpFilter;
    let mut phase_scaler: i32 = if (*(*cpi).ppi).use_svc != 0 {
        (*svc).downsample_filter_phase[(*svc).spatial_layer_id as usize]
    } else {
        0
    };
    if (*cpi).rc.postencode_drop != 0 && allow_postencode_drop_rtc(cpi) != 0 {
        av1_save_all_coding_context(cpi);
    }
    set_size_independent_vars(cpi);
    av1_setup_frame_size(cpi);
    (*cm).prev_frame = get_primary_ref_frame_buf(cm);
    av1_set_size_dependent_vars(cpi, &raw mut q, &raw mut bottom_index, &raw mut top_index);
    av1_set_mv_search_params(cpi);
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    if ((*cpi).svc.source_last_TL0.buffer_alloc_sz == 0 as usize
        || (*cpi)
            .svc
            .source_last_TL0
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
            != (*cpi).oxcf.frm_dim_cfg.width
        || (*cpi)
            .svc
            .source_last_TL0
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height
            != (*cpi).oxcf.frm_dim_cfg.height
        || (*cpi).svc.source_last_TL0.subsampling_x != (*seq_params).subsampling_x
        || (*cpi).svc.source_last_TL0.subsampling_y != (*seq_params).subsampling_y
        || (*cpi).svc.source_last_TL0.flags != (*(*cpi).source).flags)
        && ((*(*cpi).ppi).use_svc != 0 || (*cpi).oxcf.rc_cfg.drop_frames_water_mark > 0)
    {
        if aom_alloc_frame_buffer(
            &raw mut (*cpi).svc.source_last_TL0,
            (*cpi).oxcf.frm_dim_cfg.width,
            (*cpi).oxcf.frm_dim_cfg.height,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
            (*seq_params).use_highbitdepth as i32,
            (*cpi).oxcf.border_in_pixels,
            (*cm).features.byte_alignment,
            0 != 0,
            0,
        ) != 0
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate buffer for source_last_TL0\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if (*(*cpi).ppi).use_svc == 0 {
        phase_scaler = 8;
        if (*cm).width << 1 == (*unscaled).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
            && (*cm).height << 1 == (*unscaled).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
        {
            filter_scaler = BILINEAR;
            if (*cm).width * (*cm).height <= 320 * 180 {
                filter_scaler = EIGHTTAP_SMOOTH;
            }
        } else if (*cm).width << 2 == (*unscaled).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
            && (*cm).height << 2 == (*unscaled).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
        {
            filter_scaler = EIGHTTAP_SMOOTH;
        } else if (*cm).width << 2 == 3 * (*unscaled).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
            && (*cm).height << 2 == 3 * (*unscaled).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
        {
            filter_scaler = EIGHTTAP_REGULAR;
        }
    }
    allocate_gradient_info_for_hog(cpi);
    allocate_src_var_of_4x4_sub_block_buf(cpi);
    let sf: *const SPEED_FEATURES = &raw mut (*cpi).sf;
    if (*sf).part_sf.partition_search_type as i32 == VAR_BASED_PARTITION as i32 {
        variance_partition_alloc(cpi);
    }
    if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*sf).inter_sf.extra_prune_warped != 0 && (*cpi).refresh_frame.golden_frame as i32 != 0
    {
        copy_frame_prob_info(cpi);
    }
    (*cpi).source = av1_realloc_and_scale_if_required(
        cm,
        unscaled,
        &raw mut (*cpi).scaled_source,
        filter_scaler,
        phase_scaler,
        1 != 0,
        0 != 0,
        (*cpi).oxcf.border_in_pixels,
        (*cpi).alloc_pyramid,
    );
    if frame_is_intra_only(cm) != 0 || resize_pending != 0 {
        let current_size: i32 = (*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols >> 2;
        if !((*cpi).consec_zero_mv).is_null() && (*cpi).consec_zero_mv_alloc_size < current_size {
            aom_free((*cpi).consec_zero_mv as *mut core::ffi::c_void);
            (*cpi).consec_zero_mv_alloc_size = 0;
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3081 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"encode_without_recode\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*cpi).consec_zero_mv = aom_malloc(
                (current_size as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
            ) as *mut u8;
            if ((*cpi).consec_zero_mv).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->consec_zero_mv at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        3081,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->consec_zero_mv\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            (*cpi).consec_zero_mv_alloc_size = current_size;
        }
        if cfg!(debug_assertions) as i32 != 0 && ((*cpi).consec_zero_mv).is_null() {
            crate::platform::ferrisma_assert_fail(
                b"cpi->consec_zero_mv != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
                3084 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"encode_without_recode\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        memset(
            (*cpi).consec_zero_mv as *mut core::ffi::c_void,
            0,
            (current_size as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
    }
    if (*cpi).scaled_last_source_available != 0 {
        (*cpi).last_source = &raw mut (*cpi).scaled_last_source;
        (*cpi).scaled_last_source_available = 0;
    } else if !((*cpi).unscaled_last_source).is_null() {
        (*cpi).last_source = av1_realloc_and_scale_if_required(
            cm,
            (*cpi).unscaled_last_source,
            &raw mut (*cpi).scaled_last_source,
            filter_scaler,
            phase_scaler,
            1 != 0,
            0 != 0,
            (*cpi).oxcf.border_in_pixels,
            (*cpi).alloc_pyramid,
        );
    }
    if (*cpi).sf.rt_sf.use_temporal_noise_estimate != 0 {
        av1_update_noise_estimate(cpi as *mut AV1_COMP);
    }
    if (*svc).number_spatial_layers == 1 {
        if !(*cpi).oxcf.superres_cfg.enable_superres {
            if (*cpi).ref_frame_flags & av1_ref_frame_flag_list[GOLDEN_FRAME as i32 as usize] as i32
                != 0
            {
                let ref_0: *const YV12_BUFFER_CONFIG =
                    get_ref_frame_yv12_buf(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME)
                        as *const YV12_BUFFER_CONFIG;
                if ref_0.is_null()
                    || (*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width != (*cm).width
                    || (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height != (*cm).height
                {
                    (*cpi).ref_frame_flags ^= AOM_GOLD_FLAG as i32;
                }
            }
        }
        if (*cpi).ref_frame_flags & av1_ref_frame_flag_list[ALTREF_FRAME as i32 as usize] as i32
            != 0
        {
            let ref_1: *const YV12_BUFFER_CONFIG =
                get_ref_frame_yv12_buf(cm, ALTREF_FRAME as i32 as MV_REFERENCE_FRAME)
                    as *const YV12_BUFFER_CONFIG;
            if ref_1.is_null()
                || (*ref_1).c2rust_unnamed_1.c2rust_unnamed.y_crop_width != (*cm).width
                || (*ref_1).c2rust_unnamed_2.c2rust_unnamed.y_crop_height != (*cm).height
            {
                (*cpi).ref_frame_flags ^= AOM_ALT_FLAG as i32;
            }
        }
    }
    let scale_references: i32 = 0;
    if scale_references != 0
        || (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] == 0
    {
        if frame_is_intra_only(cm) == 0 {
            av1_scale_references(cpi, filter_scaler, phase_scaler, 1);
        }
    }
    av1_set_quantizer(
        cm as *mut AV1Common,
        (*q_cfg).qm_minlevel,
        (*q_cfg).qm_maxlevel,
        q,
        (*q_cfg).enable_chroma_deltaq as i32,
        (*q_cfg).enable_hdr_deltaq as i32,
        (*cpi).oxcf.mode as i32 == ALLINTRA as i32,
        (*cpi).oxcf.tune_cfg.tuning,
    );
    av1_set_speed_features_qindex_dependent(cpi as *mut AV1_COMP, (*cpi).oxcf.speed);
    av1_init_quantizer(
        &raw mut (*cpi).enc_quant_dequant_params,
        &raw mut (*cm).quant_params,
        (*(*cm).seq_params).bit_depth,
        (*cpi).oxcf.algo_cfg.sharpness,
    );
    av1_set_variance_partition_thresholds(cpi, q, 0);
    av1_setup_frame(cpi);
    if (*cpi).sf.rt_sf.overshoot_detection_cbr as i32 == FAST_DETECTION_MAXQ as i32
        && (*cpi).rc.high_source_sad != 0
    {
        if av1_encodedframe_overshoot_cbr(cpi as *mut AV1_COMP, &raw mut q) != 0 {
            av1_set_quantizer(
                cm as *mut AV1Common,
                (*q_cfg).qm_minlevel,
                (*q_cfg).qm_maxlevel,
                q,
                (*q_cfg).enable_chroma_deltaq as i32,
                (*q_cfg).enable_hdr_deltaq as i32,
                (*cpi).oxcf.mode as i32 == ALLINTRA as i32,
                (*cpi).oxcf.tune_cfg.tuning,
            );
            av1_set_speed_features_qindex_dependent(cpi as *mut AV1_COMP, (*cpi).oxcf.speed);
            av1_init_quantizer(
                &raw mut (*cpi).enc_quant_dequant_params,
                &raw mut (*cm).quant_params,
                (*(*cm).seq_params).bit_depth,
                (*cpi).oxcf.algo_cfg.sharpness,
            );
            av1_set_variance_partition_thresholds(cpi, q, 0);
            if frame_is_intra_only(cm) != 0
                || (*cm).features.error_resilient_mode as i32 != 0
                || (*cm).features.primary_ref_frame == PRIMARY_REF_NONE
            {
                av1_setup_frame(cpi);
            }
        }
    }
    av1_apply_active_map(cpi);
    if (*cpi).roi.enabled != 0 {
        av1_apply_roi_map(cpi);
    } else if (*q_cfg).aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
        av1_cyclic_refresh_setup(cpi as *mut AV1_COMP);
    }
    if (*cm).seg.enabled != 0 {
        if (*cm).seg.update_data == 0 && !((*cm).prev_frame).is_null() {
            segfeatures_copy(&raw mut (*cm).seg, &raw mut (*(*cm).prev_frame).seg);
            (*cm).seg.enabled = (*(*cm).prev_frame).seg.enabled;
        } else {
            av1_calculate_segdata(&raw mut (*cm).seg);
        }
    } else {
        memset(
            &raw mut (*cm).seg as *mut segmentation as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<segmentation>() as usize,
        );
    }
    segfeatures_copy(&raw mut (*(*cm).cur_frame).seg, &raw mut (*cm).seg);
    (*(*cm).cur_frame).seg.enabled = (*cm).seg.enabled;
    if is_psnr_calc_enabled(cpi) != 0 && (*cpi).sf.rt_sf.use_rtc_tf != 0 {
        if (*cpi).orig_source.buffer_alloc_sz == 0 as usize
            || (*cpi)
                .orig_source
                .c2rust_unnamed_1
                .c2rust_unnamed
                .y_crop_width
                != (*(*cpi).source)
                    .c2rust_unnamed_1
                    .c2rust_unnamed
                    .y_crop_width
            || (*cpi)
                .orig_source
                .c2rust_unnamed_2
                .c2rust_unnamed
                .y_crop_height
                != (*(*cpi).source)
                    .c2rust_unnamed_2
                    .c2rust_unnamed
                    .y_crop_height
            || (*cpi).orig_source.subsampling_x != (*(*cpi).source).subsampling_x
            || (*cpi).orig_source.subsampling_y != (*(*cpi).source).subsampling_y
            || (*cpi).orig_source.flags != (*(*cpi).source).flags
        {
            let use_highbitdepth: i32 =
                ((*(*cpi).source).flags & YV12_FLAG_HIGHBITDEPTH != 0) as i32;
            if aom_alloc_frame_buffer(
                &raw mut (*cpi).orig_source,
                (*(*cpi).source)
                    .c2rust_unnamed_1
                    .c2rust_unnamed
                    .y_crop_width,
                (*(*cpi).source)
                    .c2rust_unnamed_2
                    .c2rust_unnamed
                    .y_crop_height,
                (*(*cpi).source).subsampling_x,
                (*(*cpi).source).subsampling_y,
                use_highbitdepth,
                (*cpi).oxcf.border_in_pixels,
                (*cm).features.byte_alignment,
                0 != 0,
                0,
            ) != 0
            {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->orig_source buffer\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        aom_yv12_copy_y_c((*cpi).source, &raw mut (*cpi).orig_source, 1);
        aom_yv12_copy_u_c((*cpi).source, &raw mut (*cpi).orig_source, 1);
        aom_yv12_copy_v_c((*cpi).source, &raw mut (*cpi).orig_source, 1);
    }
    if frame_is_intra_only(cm) == 0 {
        av1_pick_and_set_high_precision_mv(cpi, q);
    }
    if (*svc).temporal_layer_id == 0 {
        (*cpi).rc.num_col_blscroll_last_tl0 = 0;
        (*cpi).rc.num_row_blscroll_last_tl0 = 0;
    }
    av1_encode_frame(cpi as *mut AV1_COMP);
    if (*cpi).rc.rtc_external_ratectrl == 0 && frame_is_intra_only(cm) == 0 {
        update_motion_stat(cpi);
    }
    if frame_is_intra_only(cm) == 0
        && (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32
        && (*cpi).oxcf.mode as i32 == REALTIME as i32
        && (*svc).number_spatial_layers == 1
        && (*svc).number_temporal_layers == 1
        && (*cpi).rc.rtc_external_ratectrl == 0
        && (*(*cpi).ppi).rtc_ref.set_ref_frame_config == 0
        && (*sf).rt_sf.gf_refresh_based_on_qp != 0
    {
        av1_adjust_gf_refresh_qp_one_pass_rt(cpi as *mut AV1_COMP);
    }
    if (*cm).current_frame.frame_number > 1 as u32
        && (*(*cpi).ppi).use_svc == 0
        && !((*cpi)
            .scaled_source
            .c2rust_unnamed_4
            .c2rust_unnamed
            .y_buffer)
            .is_null()
        && !((*cpi)
            .scaled_last_source
            .c2rust_unnamed_4
            .c2rust_unnamed
            .y_buffer)
            .is_null()
        && (*cpi)
            .scaled_source
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
            == (*cpi)
                .scaled_last_source
                .c2rust_unnamed_1
                .c2rust_unnamed
                .y_crop_width
        && (*cpi)
            .scaled_source
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height
            == (*cpi)
                .scaled_last_source
                .c2rust_unnamed_2
                .c2rust_unnamed
                .y_crop_height
        && ((*cm).width
            != (*(*cpi).unscaled_source)
                .c2rust_unnamed_1
                .c2rust_unnamed
                .y_crop_width
            || (*cm).height
                != (*(*cpi).unscaled_source)
                    .c2rust_unnamed_2
                    .c2rust_unnamed
                    .y_crop_height)
    {
        (*cpi).scaled_last_source_available = 1;
        aom_yv12_copy_y_c(
            &raw mut (*cpi).scaled_source,
            &raw mut (*cpi).scaled_last_source,
            1,
        );
        aom_yv12_copy_u_c(
            &raw mut (*cpi).scaled_source,
            &raw mut (*cpi).scaled_last_source,
            1,
        );
        aom_yv12_copy_v_c(
            &raw mut (*cpi).scaled_source,
            &raw mut (*cpi).scaled_last_source,
            1,
        );
    }
    return AOM_CODEC_OK as i32;
}
unsafe extern "C-unwind" fn encode_with_recode_loop(
    cpi: *mut AV1_COMP,
    size: *mut usize,
    dest: *mut u8,
    dest_size: usize,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let gm_info: *mut GlobalMotionInfo = &raw mut (*cpi).gm_info;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let q_cfg: *const QuantizationCfg = &(*oxcf).q_cfg;
    let allow_recode: i32 = ((*cpi).sf.hl_sf.recode_loop as i32 != DISALLOW_RECODE as i32) as i32;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*oxcf).rc_cfg.min_cr > 0 as u32) || allow_recode != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(oxcf->rc_cfg.min_cr > 0, allow_recode)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            3305 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"encode_with_recode_loop\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    set_size_independent_vars(cpi);
    if is_stat_consumption_stage_twopass(cpi) != 0
        && (*cpi).sf.interp_sf.adaptive_interp_filter_search != 0
    {
        (*cpi).interp_search_flags.interp_filter_search_mask =
            av1_setup_interp_filter_search_mask(cpi);
    }
    av1_setup_frame_size(cpi);
    if av1_superres_in_recode_allowed(cpi) != 0
        && (*cpi).superres_mode as u32 != AOM_SUPERRES_NONE as i32 as u32
        && (*cm).superres_scale_denominator as i32 == SCALE_NUMERATOR
    {
        return -1;
    }
    let mut top_index: i32 = 0;
    let mut bottom_index: i32 = 0;
    let mut q: i32 = 0;
    let mut q_low: i32 = 0;
    let mut q_high: i32 = 0;
    av1_set_size_dependent_vars(cpi, &raw mut q, &raw mut bottom_index, &raw mut top_index);
    q_low = bottom_index;
    q_high = top_index;
    av1_set_mv_search_params(cpi);
    allocate_gradient_info_for_hog(cpi);
    allocate_src_var_of_4x4_sub_block_buf(cpi);
    if (*cpi).sf.part_sf.partition_search_type as i32 == VAR_BASED_PARTITION as i32 {
        variance_partition_alloc(cpi);
    }
    if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 {
        copy_frame_prob_info(cpi);
    }
    if (*cpi).sf.hl_sf.disable_extra_sc_testing == 0 && (*cpi).use_ducky_encode == 0 {
        av1_determine_sc_tools_with_encoding(cpi, q);
    }
    (*cpi).num_frame_recode = 0;
    let mut loop_0: i32 = 0;
    let mut loop_count: i32 = 0;
    let mut overshoot_seen: i32 = 0;
    let mut undershoot_seen: i32 = 0;
    let mut low_cr_seen: i32 = 0;
    let mut last_loop_allow_hp: i32 = 0;
    loop {
        loop_0 = 0;
        let mut do_mv_stats_collection: i32 = 1;
        if loop_count > 0 && !((*cpi).source).is_null() && (*gm_info).search_done as i32 != 0 {
            if (*(*cpi).source)
                .c2rust_unnamed_1
                .c2rust_unnamed
                .y_crop_width
                != (*cm).width
                || (*(*cpi).source)
                    .c2rust_unnamed_2
                    .c2rust_unnamed
                    .y_crop_height
                    != (*cm).height
            {
                (*gm_info).search_done = 0 != 0;
            }
        }
        (*cpi).source = av1_realloc_and_scale_if_required(
            cm,
            (*cpi).unscaled_source,
            &raw mut (*cpi).scaled_source,
            EIGHTTAP_REGULAR,
            0,
            0 != 0,
            0 != 0,
            (*cpi).oxcf.border_in_pixels,
            (*cpi).alloc_pyramid,
        );
        if !((*cpi).unscaled_last_source).is_null() {
            (*cpi).last_source = av1_realloc_and_scale_if_required(
                cm,
                (*cpi).unscaled_last_source,
                &raw mut (*cpi).scaled_last_source,
                EIGHTTAP_REGULAR,
                0,
                0 != 0,
                0 != 0,
                (*cpi).oxcf.border_in_pixels,
                (*cpi).alloc_pyramid,
            );
        }
        let scale_references: i32 = 0;
        if scale_references != 0
            || (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] == 0
        {
            if frame_is_intra_only(cm) == 0 {
                if loop_count > 0 {
                    release_scaled_references(cpi);
                }
                av1_scale_references(cpi, EIGHTTAP_REGULAR, 0, 0);
            }
        }
        if (*cpi).use_ducky_encode != 0 {
            let frame_info: *const DuckyEncodeFrameInfo =
                &raw mut (*cpi).ducky_encode_info.frame_info;
            if (*frame_info).qp_mode as i32 == DUCKY_ENCODE_FRAME_MODE_QINDEX as i32 {
                q = (*frame_info).q_index;
                (*cm).delta_q_info.delta_q_present_flag = (*frame_info).delta_q_enabled;
            }
        }
        if av1_encode_for_extrc(&raw mut (*cpi).ext_ratectrl) {
            let mut codec_status: aom_codec_err_t = AOM_CODEC_OK;
            let mut encode_frame_decision: aom_rc_encodeframe_decision_t =
                aom_rc_encodeframe_decision {
                    q_index: 0,
                    rdmult: 0,
                    use_delta_q: 0 as *mut i32,
                    sb_params_list: 0 as *mut aom_sb_params,
                };
            let sb_rows: i32 = (*cm).mi_params.mi_rows + (1 << (*(*cm).seq_params).mib_size_log2)
                - 1
                >> (*(*cm).seq_params).mib_size_log2;
            let sb_cols: i32 = (*cm).mi_params.mi_cols + (1 << (*(*cm).seq_params).mib_size_log2)
                - 1
                >> (*(*cm).seq_params).mib_size_log2;
            if ((*cpi).ext_ratectrl.sb_params_list).is_null() {
                if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        3495 as u32,
                        (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                            *b"encode_with_recode_loop\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*cpi).ext_ratectrl.sb_params_list = aom_calloc(
                    (sb_rows * sb_cols) as usize,
                    ::core::mem::size_of::<aom_sb_params>() as usize,
                ) as *mut aom_sb_params;
                if ((*cpi).ext_ratectrl.sb_params_list).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate cpi->ext_ratectrl.sb_params_list at %s:%d\0"
                                as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                                as *const core::ffi::c_char,
                            3495,
                        );
                    } else {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate cpi->ext_ratectrl.sb_params_list\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
            }
            encode_frame_decision.sb_params_list = (*cpi).ext_ratectrl.sb_params_list;
            encode_frame_decision.use_delta_q = &raw mut (*cpi).ext_ratectrl.use_delta_q;
            codec_status = av1_extrc_get_encodeframe_decision(
                &raw mut (*cpi).ext_ratectrl,
                (*cpi).gf_frame_index as i32,
                &raw mut encode_frame_decision,
            );
            if codec_status as u32 != AOM_CODEC_OK as i32 as u32 {
                aom_internal_error(
                    (*cm).error,
                    codec_status,
                    b"av1_extrc_get_encodeframe_decision() failed\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
            if encode_frame_decision.q_index != AOM_DEFAULT_Q {
                q = encode_frame_decision.q_index;
            }
        }
        av1_set_quantizer(
            cm as *mut AV1Common,
            (*q_cfg).qm_minlevel,
            (*q_cfg).qm_maxlevel,
            q,
            (*q_cfg).enable_chroma_deltaq as i32,
            (*q_cfg).enable_hdr_deltaq as i32,
            (*oxcf).mode as i32 == ALLINTRA as i32,
            (*oxcf).tune_cfg.tuning,
        );
        av1_set_speed_features_qindex_dependent(cpi as *mut AV1_COMP, (*oxcf).speed);
        av1_init_quantizer(
            &raw mut (*cpi).enc_quant_dequant_params,
            &raw mut (*cm).quant_params,
            (*(*cm).seq_params).bit_depth,
            (*cpi).oxcf.algo_cfg.sharpness,
        );
        av1_set_variance_partition_thresholds(cpi, q, 0);
        if loop_count == 0 {
            av1_setup_frame(cpi);
        } else if (get_primary_ref_frame_buf(cm)).is_null() {
            av1_default_coef_probs(cm as *mut AV1Common);
            av1_setup_frame_contexts(cm as *mut AV1Common);
        }
        if (*q_cfg).aq_mode as i32 == VARIANCE_AQ as i32 {
            av1_vaq_frame_setup(cpi);
        } else if (*q_cfg).aq_mode as i32 == COMPLEXITY_AQ as i32 {
            av1_setup_in_frame_q_adj(cpi as *mut AV1_COMP);
        }
        if (*cm).seg.enabled != 0 {
            if (*cm).seg.update_data == 0 && !((*cm).prev_frame).is_null() {
                segfeatures_copy(&raw mut (*cm).seg, &raw mut (*(*cm).prev_frame).seg);
                (*cm).seg.enabled = (*(*cm).prev_frame).seg.enabled;
            } else {
                av1_calculate_segdata(&raw mut (*cm).seg);
            }
        } else {
            memset(
                &raw mut (*cm).seg as *mut segmentation as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<segmentation>() as usize,
            );
        }
        segfeatures_copy(&raw mut (*(*cm).cur_frame).seg, &raw mut (*cm).seg);
        (*(*cm).cur_frame).seg.enabled = (*cm).seg.enabled;
        if frame_is_intra_only(cm) == 0 {
            av1_pick_and_set_high_precision_mv(cpi, q);
            if loop_count > 0 && (*cm).features.allow_high_precision_mv as i32 != last_loop_allow_hp
            {
                (*gm_info).search_done = 0 != 0;
            }
            last_loop_allow_hp = (*cm).features.allow_high_precision_mv as i32;
        }
        av1_encode_frame(cpi as *mut AV1_COMP);
        if !(*cpi).do_frame_data_update {
            do_mv_stats_collection = 0;
        }
        if (*cpi).mv_stats.valid != 0 && do_mv_stats_collection != 0 {
            memset(
                &raw mut (*cpi).mv_stats as *mut MV_STATS as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<MV_STATS>() as usize,
            );
        }
        if (*cpi).sf.hl_sf.high_precision_mv_usage as i32 == LAST_MV_DATA as i32
            && av1_frame_allows_smart_mv(cpi) != 0
            && do_mv_stats_collection != 0
        {
            av1_collect_mv_stats(cpi, q);
        }
        let do_dummy_pack: i32 = ((*cpi).sf.hl_sf.recode_loop as i32 >= ALLOW_RECODE_KFARFGF as i32
            && (*oxcf).rc_cfg.mode as u32 != AOM_Q as i32 as u32
            || (*oxcf).rc_cfg.min_cr > 0 as u32) as i32;
        if do_dummy_pack != 0 {
            av1_finalize_encoded_frame(cpi);
            let mut largest_tile_id: i32 = 0;
            (*rc).coefficient_size = 0;
            if av1_pack_bitstream(
                cpi as *mut AV1_COMP,
                dest,
                dest_size,
                size,
                &raw mut largest_tile_id,
            ) != AOM_CODEC_OK as i32
            {
                return AOM_CODEC_ERROR as i32;
            }
            (*rc).projected_frame_size = (*size as i32) << 3;
        }
        if allow_recode != 0 {
            recode_loop_update_q(
                cpi,
                &raw mut loop_0,
                &raw mut q,
                &raw mut q_low,
                &raw mut q_high,
                top_index,
                bottom_index,
                &raw mut undershoot_seen,
                &raw mut overshoot_seen,
                &raw mut low_cr_seen,
                loop_count,
            );
        }
        if (*cpi).use_ducky_encode != 0 {
            loop_0 = 0;
        }
        if av1_encode_for_extrc(&raw mut (*cpi).ext_ratectrl) {
            loop_0 = 0;
        }
        if loop_0 != 0 {
            loop_count += 1;
            (*cpi).num_frame_recode = if (*cpi).num_frame_recode < NUM_RECODES_PER_FRAME - 1 {
                (*cpi).num_frame_recode + 1
            } else {
                NUM_RECODES_PER_FRAME - 1
            };
        }
        if !(loop_0 != 0) {
            break;
        }
    }
    return AOM_CODEC_OK as i32;
}
unsafe extern "C-unwind" fn set_grain_syn_params(cm: *mut AV1_COMMON) {
    let film_grain_params: *mut aom_film_grain_t = &raw mut (*cm).film_grain_params;
    (*film_grain_params).apply_grain = 1;
    (*film_grain_params).update_parameters = 1;
    (*film_grain_params).random_seed = (rand() & 0xffff) as u16;
    (*film_grain_params).num_y_points = 1;
    (*film_grain_params).scaling_points_y[0][0] = 128;
    (*film_grain_params).scaling_points_y[0][1] = 100;
    if (*(*cm).seq_params).monochrome == 0 {
        (*film_grain_params).num_cb_points = 1;
        (*film_grain_params).scaling_points_cb[0][0] = 128;
        (*film_grain_params).scaling_points_cb[0][1] = 100;
        (*film_grain_params).num_cr_points = 1;
        (*film_grain_params).scaling_points_cr[0][0] = 128;
        (*film_grain_params).scaling_points_cr[0][1] = 100;
    } else {
        (*film_grain_params).num_cb_points = 0;
        (*film_grain_params).num_cr_points = 0;
    }
    (*film_grain_params).chroma_scaling_from_luma = 0;
    (*film_grain_params).scaling_shift = 1;
    (*film_grain_params).ar_coeff_lag = 0;
    (*film_grain_params).ar_coeff_shift = 1;
    (*film_grain_params).overlap_flag = 1;
    (*film_grain_params).grain_scale_shift = 0;
}
unsafe extern "C-unwind" fn encode_with_recode_loop_and_filter(
    cpi: *mut AV1_COMP,
    size: *mut usize,
    dest: *mut u8,
    dest_size: usize,
    sse: *mut i64,
    rate: *mut i64,
    largest_tile_id: *mut i32,
) -> i32 {
    let mut i: i32 = 0;
    while i < NUM_RECODES_PER_FRAME {
        (*cpi).do_update_frame_probs_txtype[i as usize] = 0;
        (*cpi).do_update_frame_probs_obmc[i as usize] = 0;
        (*cpi).do_update_frame_probs_warp[i as usize] = 0;
        (*cpi).do_update_frame_probs_interpfilter[i as usize] = 0;
        i += 1;
    }
    (*cpi).do_update_vbr_bits_off_target_fast = 0;
    let mut err: i32 = 0;
    if (*cpi).sf.hl_sf.recode_loop as i32 == DISALLOW_RECODE as i32 {
        err = encode_without_recode(cpi);
    } else {
        err = encode_with_recode_loop(cpi, size, dest, dest_size);
    }
    if err != AOM_CODEC_OK as i32 {
        if err == -1 {
            err = AOM_CODEC_OK as i32;
            if !sse.is_null() {
                *sse = i64::MAX as i64;
            }
            if !rate.is_null() {
                *rate = i64::MAX as i64;
            }
            *largest_tile_id = 0;
        }
        return err;
    }
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let seq_params: *mut SequenceHeader = (*cm).seq_params;
    if (*(*cpi).ppi).p_rc.next_key_frame_forced != 0 && (*cpi).rc.frames_to_key == 1 {
        if (*seq_params).use_highbitdepth != 0 {
            (*cpi).ambient_err =
                aom_highbd_get_y_sse((*cpi).source, &raw mut (*(*cm).cur_frame).buf);
        } else {
            (*cpi).ambient_err = aom_get_y_sse((*cpi).source, &raw mut (*(*cm).cur_frame).buf);
        }
    }
    (*(*cm).cur_frame).buf.color_primaries = (*seq_params).color_primaries;
    (*(*cm).cur_frame).buf.transfer_characteristics = (*seq_params).transfer_characteristics;
    (*(*cm).cur_frame).buf.matrix_coefficients = (*seq_params).matrix_coefficients;
    (*(*cm).cur_frame).buf.monochrome = (*seq_params).monochrome;
    (*(*cm).cur_frame).buf.chroma_sample_position = (*seq_params).chroma_sample_position;
    (*(*cm).cur_frame).buf.color_range = (*seq_params).color_range as aom_color_range_t;
    (*(*cm).cur_frame).buf.render_width = (*cm).render_width;
    (*(*cm).cur_frame).buf.render_height = (*cm).render_height;
    if (*cpi).mt_info.pipeline_lpf_mt_with_enc == 0 {
        set_postproc_filter_default_params(&raw mut (*cpi).common);
    }
    if !(*cm).features.allow_intrabc {
        loopfilter_frame(cpi, cm);
    }
    if (*cpi).oxcf.mode as i32 != ALLINTRA as i32 && (*(*cpi).ppi).rtc_ref.non_reference_frame == 0
    {
        extend_frame_borders(cpi);
    }
    if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_FILM as i32 as u32 {
        set_grain_syn_params(cm);
    }
    av1_finalize_encoded_frame(cpi);
    (*cpi).rc.coefficient_size = 0;
    if av1_pack_bitstream(cpi as *mut AV1_COMP, dest, dest_size, size, largest_tile_id)
        != AOM_CODEC_OK as i32
    {
        return AOM_CODEC_ERROR as i32;
    }
    if (*cpi).rc.postencode_drop != 0
        && allow_postencode_drop_rtc(cpi) != 0
        && av1_postencode_drop_cbr(cpi as *mut AV1_COMP, size) != 0
    {
        return AOM_CODEC_OK as i32;
    }
    if !sse.is_null() {
        *sse = if (*seq_params).use_highbitdepth as i32 != 0 {
            aom_highbd_get_y_sse((*cpi).source, &raw mut (*(*cm).cur_frame).buf)
        } else {
            aom_get_y_sse((*cpi).source, &raw mut (*(*cm).cur_frame).buf)
        };
    }
    if !rate.is_null() {
        let bits: i64 = (*size << 3) as i64;
        *rate = bits << 5;
    }
    if (*cpi).use_ducky_encode != 0 {
        let mut psnr: PSNR_STATS = PSNR_STATS {
            psnr: [0.; 4],
            sse: [0; 4],
            samples: [0; 4],
            psnr_hbd: [0.; 4],
            sse_hbd: [0; 4],
            samples_hbd: [0; 4],
        };
        aom_calc_psnr(
            (*cpi).source,
            &raw mut (*(*cpi).common.cur_frame).buf,
            &raw mut psnr,
        );
        let frame_result: *mut DuckyEncodeFrameResult =
            &raw mut (*cpi).ducky_encode_info.frame_result;
        (*frame_result).global_order_idx = (*(*cm).cur_frame).display_order_hint as i32;
        (*frame_result).q_index = (*cm).quant_params.base_qindex;
        (*frame_result).rdmult = (*cpi).rd.RDMULT;
        (*frame_result).rate = *size as i32 * 8;
        (*frame_result).dist = psnr.sse[0] as i64;
        (*frame_result).psnr = psnr.psnr[0];
    }
    return AOM_CODEC_OK as i32;
}
unsafe extern "C-unwind" fn encode_with_and_without_superres(
    cpi: *mut AV1_COMP,
    size: *mut usize,
    dest: *mut u8,
    dest_size: usize,
    largest_tile_id: *mut i32,
) -> i32 {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).seq_params).enable_superres == 0 {
        crate::platform::ferrisma_assert_fail(
            b"cm->seq_params->enable_superres\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            3885 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"encode_with_and_without_superres\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && av1_superres_in_recode_allowed(cpi) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"av1_superres_in_recode_allowed(cpi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            3886 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"encode_with_and_without_superres\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut err: aom_codec_err_t = AOM_CODEC_OK;
    av1_save_all_coding_context(cpi);
    let mut sse1: i64 = i64::MAX as i64;
    let mut rate1: i64 = i64::MAX as i64;
    let mut largest_tile_id1: i32 = 0;
    let mut sse2: i64 = i64::MAX as i64;
    let mut rate2: i64 = i64::MAX as i64;
    let mut largest_tile_id2: i32 = 0;
    let mut proj_rdcost1: f64 = f64::MAX;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[(*cpi).gf_frame_index as usize];
    let bit_depth: aom_bit_depth_t = (*(*cm).seq_params).bit_depth;
    if (*cpi).sf.hl_sf.superres_auto_search_type as i32 == SUPERRES_AUTO_ALL as i32 {
        let superres_cfg: *mut SuperResCfg = &raw mut (*cpi).oxcf.superres_cfg;
        let mut superres_sses: [i64; 8] = [0; 8];
        let mut superres_rates: [i64; 8] = [0; 8];
        let mut superres_largest_tile_ids: [i32; 8] = [0; 8];
        if update_type as i32 != OVERLAY_UPDATE as i32
            && update_type as i32 != INTNL_OVERLAY_UPDATE as i32
        {
            let mut denom: i32 = SCALE_NUMERATOR + 1;
            while denom <= 2 * SCALE_NUMERATOR {
                (*superres_cfg).superres_scale_denominator = denom as u8;
                (*superres_cfg).superres_kf_scale_denominator = denom as u8;
                let this_index: i32 = denom - (SCALE_NUMERATOR + 1);
                (*cpi).superres_mode = AOM_SUPERRES_AUTO;
                err = encode_with_recode_loop_and_filter(
                    cpi,
                    size,
                    dest,
                    dest_size,
                    &raw mut *superres_sses.as_mut_ptr().offset(this_index as isize),
                    &raw mut *superres_rates.as_mut_ptr().offset(this_index as isize),
                    &raw mut *superres_largest_tile_ids
                        .as_mut_ptr()
                        .offset(this_index as isize),
                ) as aom_codec_err_t;
                (*cpi).superres_mode = AOM_SUPERRES_NONE;
                if err as u32 != AOM_CODEC_OK as i32 as u32 {
                    return err as i32;
                }
                restore_all_coding_context(cpi);
                denom += 1;
            }
            (*superres_cfg).superres_scale_denominator = SCALE_NUMERATOR as u8;
            (*superres_cfg).superres_kf_scale_denominator = SCALE_NUMERATOR as u8;
        } else {
            let mut denom_0: i32 = SCALE_NUMERATOR + 1;
            while denom_0 <= 2 * SCALE_NUMERATOR {
                let this_index_0: i32 = denom_0 - (SCALE_NUMERATOR + 1);
                superres_sses[this_index_0 as usize] = i64::MAX as i64;
                superres_rates[this_index_0 as usize] = i64::MAX as i64;
                superres_largest_tile_ids[this_index_0 as usize] = 0;
                denom_0 += 1;
            }
        }
        if cfg!(debug_assertions) as i32 != 0
            && !((*cpi).superres_mode as u32 == AOM_SUPERRES_NONE as i32 as u32)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->superres_mode == AOM_SUPERRES_NONE\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
                3938 as u32,
                (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                    *b"encode_with_and_without_superres\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        err = encode_with_recode_loop_and_filter(
            cpi,
            size,
            dest,
            dest_size,
            &raw mut sse2,
            &raw mut rate2,
            &raw mut largest_tile_id2,
        ) as aom_codec_err_t;
        if err as u32 != AOM_CODEC_OK as i32 as u32 {
            return err as i32;
        }
        let rdmult: i64 = av1_compute_rd_mult_based_on_qindex(
            bit_depth,
            update_type,
            (*cm).quant_params.base_qindex,
            (*cpi).oxcf.tune_cfg.tuning,
            (*cpi).oxcf.mode,
        ) as i64;
        let mut best_denom: i32 = -1;
        let mut denom_1: i32 = SCALE_NUMERATOR + 1;
        while denom_1 <= 2 * SCALE_NUMERATOR {
            let this_index_1: i32 = denom_1 - (SCALE_NUMERATOR + 1);
            let this_sse: i64 = superres_sses[this_index_1 as usize];
            let this_rate: i64 = superres_rates[this_index_1 as usize];
            let this_largest_tile_id: i32 = superres_largest_tile_ids[this_index_1 as usize];
            let this_rdcost: f64 = this_rate as f64 * rdmult as f64
                / (1 << AV1_PROB_COST_SHIFT) as f64
                + (this_sse >> (2 as u32).wrapping_mul((bit_depth as u32).wrapping_sub(8 as u32)))
                    as f64
                    * (1 << RDDIV_BITS) as f64;
            if this_rdcost < proj_rdcost1 {
                sse1 = this_sse;
                rate1 = this_rate;
                largest_tile_id1 = this_largest_tile_id;
                proj_rdcost1 = this_rdcost;
                best_denom = denom_1;
            }
            denom_1 += 1;
        }
        let proj_rdcost2: f64 = rate2 as f64 * rdmult as f64 / (1 << AV1_PROB_COST_SHIFT) as f64
            + (sse2 >> (2 as u32).wrapping_mul((bit_depth as u32).wrapping_sub(8 as u32))) as f64
                * (1 << RDDIV_BITS) as f64;
        if proj_rdcost1 < proj_rdcost2 {
            restore_all_coding_context(cpi);
            (*superres_cfg).superres_scale_denominator = best_denom as u8;
            (*superres_cfg).superres_kf_scale_denominator = best_denom as u8;
            let mut sse3: i64 = i64::MAX as i64;
            let mut rate3: i64 = i64::MAX as i64;
            (*cpi).superres_mode = AOM_SUPERRES_AUTO;
            err = encode_with_recode_loop_and_filter(
                cpi,
                size,
                dest,
                dest_size,
                &raw mut sse3,
                &raw mut rate3,
                largest_tile_id,
            ) as aom_codec_err_t;
            (*cpi).superres_mode = AOM_SUPERRES_NONE;
            if cfg!(debug_assertions) as i32 != 0 && !(sse1 == sse3) {
                crate::platform::ferrisma_assert_fail(
                    b"sse1 == sse3\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3984 as u32,
                    (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                        *b"encode_with_and_without_superres\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !(rate1 == rate3) {
                crate::platform::ferrisma_assert_fail(
                    b"rate1 == rate3\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3985 as u32,
                    (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                        *b"encode_with_and_without_superres\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !(largest_tile_id1 == *largest_tile_id) {
                crate::platform::ferrisma_assert_fail(
                    b"largest_tile_id1 == *largest_tile_id\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3986 as u32,
                    (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                        *b"encode_with_and_without_superres\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*superres_cfg).superres_scale_denominator = SCALE_NUMERATOR as u8;
            (*superres_cfg).superres_kf_scale_denominator = SCALE_NUMERATOR as u8;
        } else {
            *largest_tile_id = largest_tile_id2;
        }
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !((*cpi).sf.hl_sf.superres_auto_search_type as i32 == SUPERRES_AUTO_DUAL as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->sf.hl_sf.superres_auto_search_type == SUPERRES_AUTO_DUAL\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
                3994 as u32,
                (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                    *b"encode_with_and_without_superres\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cpi).superres_mode = AOM_SUPERRES_AUTO;
        err = encode_with_recode_loop_and_filter(
            cpi,
            size,
            dest,
            dest_size,
            &raw mut sse1,
            &raw mut rate1,
            &raw mut largest_tile_id1,
        ) as aom_codec_err_t;
        (*cpi).superres_mode = AOM_SUPERRES_NONE;
        if err as u32 != AOM_CODEC_OK as i32 as u32 {
            return err as i32;
        }
        restore_all_coding_context(cpi);
        if cfg!(debug_assertions) as i32 != 0
            && !((*cpi).superres_mode as u32 == AOM_SUPERRES_NONE as i32 as u32)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->superres_mode == AOM_SUPERRES_NONE\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
                4003 as u32,
                (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                    *b"encode_with_and_without_superres\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        err = encode_with_recode_loop_and_filter(
            cpi,
            size,
            dest,
            dest_size,
            &raw mut sse2,
            &raw mut rate2,
            &raw mut largest_tile_id2,
        ) as aom_codec_err_t;
        if err as u32 != AOM_CODEC_OK as i32 as u32 {
            return err as i32;
        }
        let rdmult_0: i64 = av1_compute_rd_mult_based_on_qindex(
            bit_depth,
            update_type,
            (*cm).quant_params.base_qindex,
            (*cpi).oxcf.tune_cfg.tuning,
            (*cpi).oxcf.mode,
        ) as i64;
        proj_rdcost1 = rate1 as f64 * rdmult_0 as f64 / (1 << AV1_PROB_COST_SHIFT) as f64
            + (sse1 >> (2 as u32).wrapping_mul((bit_depth as u32).wrapping_sub(8 as u32))) as f64
                * (1 << RDDIV_BITS) as f64;
        let proj_rdcost2_0: f64 = rate2 as f64 * rdmult_0 as f64
            / (1 << AV1_PROB_COST_SHIFT) as f64
            + (sse2 >> (2 as u32).wrapping_mul((bit_depth as u32).wrapping_sub(8 as u32))) as f64
                * (1 << RDDIV_BITS) as f64;
        if proj_rdcost1 < proj_rdcost2_0 {
            restore_all_coding_context(cpi);
            let mut sse3_0: i64 = i64::MAX as i64;
            let mut rate3_0: i64 = i64::MAX as i64;
            (*cpi).superres_mode = AOM_SUPERRES_AUTO;
            err = encode_with_recode_loop_and_filter(
                cpi,
                size,
                dest,
                dest_size,
                &raw mut sse3_0,
                &raw mut rate3_0,
                largest_tile_id,
            ) as aom_codec_err_t;
            (*cpi).superres_mode = AOM_SUPERRES_NONE;
            if cfg!(debug_assertions) as i32 != 0 && !(sse1 == sse3_0) {
                crate::platform::ferrisma_assert_fail(
                    b"sse1 == sse3\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    4029 as u32,
                    (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                        *b"encode_with_and_without_superres\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !(rate1 == rate3_0) {
                crate::platform::ferrisma_assert_fail(
                    b"rate1 == rate3\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    4030 as u32,
                    (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                        *b"encode_with_and_without_superres\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !(largest_tile_id1 == *largest_tile_id) {
                crate::platform::ferrisma_assert_fail(
                    b"largest_tile_id1 == *largest_tile_id\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                        as *const core::ffi::c_char,
                    4031 as u32,
                    (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                        *b"encode_with_and_without_superres\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        } else {
            *largest_tile_id = largest_tile_id2;
        }
    }
    return err as i32;
}
#[inline]
unsafe extern "C-unwind" fn selective_disable_cdf_rtc(cpi: *const AV1_COMP) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    if (*cpi).svc.number_spatial_layers == 1 && (*cpi).svc.number_temporal_layers == 1 {
        if frame_is_intra_only(cm) != 0
            || is_frame_resize_pending(cpi) != 0
            || (*rc).high_source_sad != 0
            || (*rc).frames_since_key < 30
            || (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
                && (*(*cpi).cyclic_refresh).counter_encode_maxq_scene_change < 30
            || (*cpi).frames_since_last_update > 8 && (*cpi).rc.frame_source_sad > 0 as u64
        {
            return 0;
        } else {
            return 1;
        }
    } else if (*cpi).svc.number_temporal_layers > 1 {
        return ((*cpi).svc.temporal_layer_id == (*cpi).svc.number_temporal_layers - 1) as i32;
    }
    return 1;
}
unsafe extern "C-unwind" fn subtract_stats(
    section: *mut FIRSTPASS_STATS,
    frame: *const FIRSTPASS_STATS,
) {
    (*section).frame -= (*frame).frame;
    (*section).weight -= (*frame).weight;
    (*section).intra_error -= (*frame).intra_error;
    (*section).frame_avg_wavelet_energy -= (*frame).frame_avg_wavelet_energy;
    (*section).coded_error -= (*frame).coded_error;
    (*section).sr_coded_error -= (*frame).sr_coded_error;
    (*section).lt_coded_error -= (*frame).lt_coded_error;
    (*section).pcnt_inter -= (*frame).pcnt_inter;
    (*section).pcnt_motion -= (*frame).pcnt_motion;
    (*section).pcnt_second_ref -= (*frame).pcnt_second_ref;
    (*section).pcnt_neutral -= (*frame).pcnt_neutral;
    (*section).intra_skip_pct -= (*frame).intra_skip_pct;
    (*section).inactive_zone_rows -= (*frame).inactive_zone_rows;
    (*section).inactive_zone_cols -= (*frame).inactive_zone_cols;
    (*section).MVr -= (*frame).MVr;
    (*section).mvr_abs -= (*frame).mvr_abs;
    (*section).MVc -= (*frame).MVc;
    (*section).mvc_abs -= (*frame).mvc_abs;
    (*section).MVrv -= (*frame).MVrv;
    (*section).MVcv -= (*frame).MVcv;
    (*section).mv_in_out_count -= (*frame).mv_in_out_count;
    (*section).new_mv_count -= (*frame).new_mv_count;
    (*section).count -= (*frame).count;
    (*section).duration -= (*frame).duration;
}
unsafe extern "C-unwind" fn calculate_frame_avg_haar_energy(cpi: *mut AV1_COMP) {
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let total_stats: *const FIRSTPASS_STATS = (*(*twopass).stats_buf_ctx).total_stats;
    if is_one_pass_rt_params(cpi) != 0
        || (*cpi).oxcf.q_cfg.deltaq_mode as i32 != DELTA_Q_PERCEPTUAL as i32
        || is_fp_wavelet_energy_invalid(total_stats) == 0
    {
        return;
    }
    let num_mbs: i32 = if (*cpi).oxcf.resize_cfg.resize_mode as i32 != RESIZE_NONE as i32 {
        (*cpi).initial_mbs
    } else {
        (*cpi).common.mi_params.MBs
    };
    let unfiltered_source: *const YV12_BUFFER_CONFIG = (*cpi).unfiltered_source;
    let src: *const u8 = (*unfiltered_source)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer;
    let hbd: i32 = (*unfiltered_source).flags & YV12_FLAG_HIGHBITDEPTH;
    let stride: i32 = (*unfiltered_source)
        .c2rust_unnamed_3
        .c2rust_unnamed
        .y_stride;
    let fp_block_size: BLOCK_SIZE = get_fp_block_size((*cpi).is_screen_content_type) as BLOCK_SIZE;
    let fp_block_size_width: i32 = block_size_wide[fp_block_size as usize] as i32;
    let fp_block_size_height: i32 = block_size_high[fp_block_size as usize] as i32;
    let num_unit_cols: i32 = get_num_blocks(
        (*unfiltered_source)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width,
        fp_block_size_width,
    ) as i32;
    let num_unit_rows: i32 = get_num_blocks(
        (*unfiltered_source)
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height,
        fp_block_size_height,
    ) as i32;
    let num_8x8_cols: i32 = num_unit_cols * (fp_block_size_width / 8);
    let num_8x8_rows: i32 = num_unit_rows * (fp_block_size_height / 8);
    let frame_avg_wavelet_energy: i64 =
        av1_haar_ac_sad_mxn_uint8_input(src, stride, hbd, num_8x8_rows, num_8x8_cols);
    (*cpi).twopass_frame.frame_avg_haar_energy =
        log1p(frame_avg_wavelet_energy as f64 / num_mbs as f64);
}
unsafe extern "C-unwind" fn encode_frame_to_data_rate(
    cpi: *mut AV1_COMP,
    size: *mut usize,
    dest: *mut u8,
    dest_size: usize,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let seq_params: *mut SequenceHeader = (*cm).seq_params;
    let current_frame: *mut CurrentFrame = &raw mut (*cm).current_frame;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let seg: *mut segmentation = &raw mut (*cm).seg;
    let features: *mut FeatureFlags = &raw mut (*cm).features;
    let tile_cfg: *const TileConfig = &(*oxcf).tile_cfg;
    if cfg!(debug_assertions) as i32 != 0 && ((*cpi).source).is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cpi->source != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            4156 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"encode_frame_to_data_rate\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cpi).td.mb.e_mbd.cur_buf = (*cpi).source;
    calculate_frame_avg_haar_energy(cpi);
    (*(*cm).cur_frame).frame_type = (*current_frame).frame_type;
    (*cm).tiles.large_scale = (*tile_cfg).enable_large_scale_tile as u32;
    (*cm).tiles.single_tile_decoding = (*tile_cfg).enable_single_tile_decoding as u32;
    (*features).allow_ref_frame_mvs =
        ((*features).allow_ref_frame_mvs as i32 & frame_might_allow_ref_frame_mvs(cm)) != 0;
    (*features).allow_ref_frame_mvs =
        ((*features).allow_ref_frame_mvs as i32 & ((*cm).tiles.large_scale == 0) as i32) != 0;
    (*features).allow_warped_motion = (*oxcf).motion_mode_cfg.allow_warped_motion as i32 != 0
        && frame_might_allow_warped_motion(cm) != 0;
    (*cpi).last_frame_type = (*current_frame).frame_type;
    if frame_is_intra_only(cm) != 0 {
        (*cpi).frames_since_last_update = 0;
    }
    if frame_is_sframe(cm) != 0 {
        let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
        (*gf_group).update_type[(*gf_group).size as usize] = GF_UPDATE as i32 as FRAME_UPDATE_TYPE;
    }
    if encode_show_existing_frame(cm) != 0 {
        av1_finalize_encoded_frame(cpi);
        let mut largest_tile_id: i32 = 0;
        (*cpi).rc.coefficient_size = 0;
        if av1_pack_bitstream(
            cpi as *mut AV1_COMP,
            dest,
            dest_size,
            size,
            &raw mut largest_tile_id,
        ) != AOM_CODEC_OK as i32
        {
            return AOM_CODEC_ERROR as i32;
        }
        if (*seq_params).frame_id_numbers_present_flag as i32 != 0
            && (*current_frame).frame_type as i32 == KEY_FRAME as i32
        {
            let display_frame_id: i32 = (*cm).ref_frame_id[(*cpi).existing_fb_idx_to_show as usize];
            let mut i: i32 = 0;
            while i < REF_FRAMES as i32 {
                (*cm).ref_frame_id[i as usize] = display_frame_id;
                i += 1;
            }
        }
        if (*cm).show_frame != 0 {
            (*cpi).last_show_frame_buf = (*cm).cur_frame;
        }
        av1_set_target_rate(cpi as *mut AV1_COMP, (*cm).width, (*cm).height);
        if is_psnr_calc_enabled(cpi) != 0 {
            (*cpi).source = realloc_and_scale_source(
                cpi,
                (*(*cm).cur_frame)
                    .buf
                    .c2rust_unnamed_1
                    .c2rust_unnamed
                    .y_crop_width,
                (*(*cm).cur_frame)
                    .buf
                    .c2rust_unnamed_2
                    .c2rust_unnamed
                    .y_crop_height,
            );
        }
        if (*cpi).use_ducky_encode != 0 {
            let mut psnr: PSNR_STATS = PSNR_STATS {
                psnr: [0.; 4],
                sse: [0; 4],
                samples: [0; 4],
                psnr_hbd: [0.; 4],
                sse_hbd: [0; 4],
                samples_hbd: [0; 4],
            };
            aom_calc_psnr(
                (*cpi).source,
                &raw mut (*(*cpi).common.cur_frame).buf,
                &raw mut psnr,
            );
            let frame_result: *mut DuckyEncodeFrameResult =
                &raw mut (*cpi).ducky_encode_info.frame_result;
            (*frame_result).global_order_idx = (*(*cm).cur_frame).display_order_hint as i32;
            (*frame_result).q_index = (*cm).quant_params.base_qindex;
            (*frame_result).rdmult = (*cpi).rd.RDMULT;
            (*frame_result).rate = *size as i32 * 8;
            (*frame_result).dist = psnr.sse[0] as i64;
            (*frame_result).psnr = psnr.psnr[0];
        }
        update_counters_for_show_frame(cpi);
        return AOM_CODEC_OK as i32;
    }
    if is_stat_generation_stage(cpi) == 0
        && (*cpi).common.features.allow_screen_content_tools as i32 != 0
        && frame_is_intra_only(cm) == 0
        && (*cpi).sf.rt_sf.use_nonrd_pick_mode == 0
    {
        if (*(*cpi).common.seq_params).force_integer_mv as i32 == 2 {
            if !((*cpi).unscaled_last_source).is_null() {
                (*features).cur_frame_force_integer_mv = av1_is_integer_mv(
                    (*cpi).source,
                    (*cpi).unscaled_last_source,
                    &raw mut (*cpi).force_intpel_info,
                ) != 0;
            } else {
                (*cpi).common.features.cur_frame_force_integer_mv = 0 != 0;
            }
        } else {
            (*cpi).common.features.cur_frame_force_integer_mv =
                (*(*cpi).common.seq_params).force_integer_mv != 0;
        }
    } else {
        (*cpi).common.features.cur_frame_force_integer_mv = 0 != 0;
    }
    (*cpi).td.mb.e_mbd.cur_frame_force_integer_mv =
        (*cpi).common.features.cur_frame_force_integer_mv as i32;
    (*cm).lf.mode_ref_delta_update = 0 as u8;
    if frame_is_intra_only(cm) != 0 || frame_is_sframe(cm) != 0 {
        av1_reset_segment_features(cm);
        if (*seg).enabled != 0 {
            (*seg).update_map = 1 as u8;
            (*seg).update_data = 1 as u8;
        }
    }
    if (*tile_cfg).mtu == 0 as u32 {
        (*cpi).num_tg = (*tile_cfg).num_tile_groups as i32;
    } else {
        (*cpi).num_tg = DEFAULT_MAX_NUM_TG;
    }
    if has_no_stats_stage(cpi) != 0 && (*oxcf).rc_cfg.mode as u32 == AOM_CBR as i32 as u32 {
        if (*cpi).svc.spatial_layer_id > 0 && (*cpi).oxcf.rc_cfg.target_bandwidth == 0 as i64
            || av1_rc_drop_frame(cpi as *mut AV1_COMP) != 0
        {
            (*cpi).is_dropped_frame = 1 != 0;
        }
        if (*cpi).is_dropped_frame {
            av1_setup_frame_size(cpi);
            av1_set_mv_search_params(cpi);
            av1_rc_postencode_update_drop_frame(cpi as *mut AV1_COMP);
            release_scaled_references(cpi);
            (*(*cpi).ppi).gf_group.is_frame_dropped[(*cpi).gf_frame_index as usize] = 1 != 0;
            if (*cm).show_frame != 0 {
                update_counters_for_show_frame(cpi);
            }
            return AOM_CODEC_OK as i32;
        }
    }
    if (*oxcf).tune_cfg.tuning as u32 == AOM_TUNE_SSIM as i32 as u32
        || (*oxcf).tune_cfg.tuning as u32 == AOM_TUNE_IQ as i32 as u32
        || (*oxcf).tune_cfg.tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32
    {
        av1_set_mb_ssim_rdmult_scaling(cpi);
    }
    if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_PERCEPTUAL_AI as i32
        && (*cpi).sf.rt_sf.use_nonrd_pick_mode == 0
    {
        av1_init_mb_wiener_var_buffer(cpi);
        av1_set_mb_wiener_variance(cpi);
    }
    if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_USER_RATING_BASED as i32 {
        av1_init_mb_ur_var_buffer(cpi);
        av1_set_mb_ur_variance(cpi);
    }
    if (*seq_params).frame_id_numbers_present_flag != 0 {
        if (*cm).current_frame_id == -1 {
            let mut lsb: i32 = 0;
            let mut msb: i32 = 0;
            if (*(*cpi).source).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
                lsb = *((((*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer as usize) << 1)
                    as *mut u16)
                    .offset(0) as i32
                    & 0xff;
                msb = *((((*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer as usize) << 1)
                    as *mut u16)
                    .offset(1) as i32
                    & 0xff;
            } else {
                lsb = *((*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer).offset(0) as i32
                    & 0xff;
                msb = *((*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer).offset(1) as i32
                    & 0xff;
            }
            (*cm).current_frame_id = ((msb << 8) + lsb) % (1 << (*seq_params).frame_id_length);
            if (*oxcf).kf_cfg.sframe_dist != 0 {
                (*cm).current_frame_id = 0x37;
            }
        } else {
            (*cm).current_frame_id =
                ((*cm).current_frame_id + 1 + (1 << (*seq_params).frame_id_length))
                    % (1 << (*seq_params).frame_id_length);
        }
    }
    match (*oxcf).algo_cfg.cdf_update_mode as i32 {
        0 => {
            (*features).disable_cdf_update = 1 != 0;
        }
        1 => {
            if (*cpi).sf.rt_sf.disable_cdf_update_non_reference_frame as i32 != 0
                && (*(*cpi).ppi).rtc_ref.non_reference_frame != 0
                && (*cpi).rc.frames_since_key > 2
            {
                (*features).disable_cdf_update = 1 != 0;
            } else if (*cpi).sf.rt_sf.selective_cdf_update != 0 {
                (*features).disable_cdf_update = selective_disable_cdf_rtc(cpi) != 0;
            } else {
                (*features).disable_cdf_update = 0 != 0;
            }
        }
        2 => {
            if (*oxcf).mode as i32 == GOOD as i32 || (*oxcf).mode as i32 == ALLINTRA as i32 {
                (*features).disable_cdf_update =
                    if frame_is_intra_only(cm) != 0 || (*cm).show_frame == 0 {
                        0
                    } else {
                        1
                    } != 0;
            } else {
                (*features).disable_cdf_update = selective_disable_cdf_rtc(cpi) != 0;
            }
        }
        _ => {}
    }
    if !(*cpi).do_frame_data_update
        && (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize] as i32
            == INTNL_ARF_UPDATE as i32
    {
        if cfg!(debug_assertions) as i32 != 0
            && !((*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] == 1)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->ppi->gf_group.frame_parallel_level[cpi->gf_frame_index] == 1\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
                4441 as u32,
                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                    *b"encode_frame_to_data_rate\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*features).disable_cdf_update = 1 != 0;
    }
    if (*cpi).oxcf.tool_cfg.enable_global_motion as i32 != 0 && frame_is_intra_only(cm) == 0 {
        aom_invalidate_pyramid((*(*cpi).source).y_pyramid as *mut ImagePyramid);
        av1_invalidate_corner_list((*(*cpi).source).corners as *mut CornerList);
    }
    let mut largest_tile_id_0: i32 = 0;
    if av1_superres_in_recode_allowed(cpi) != 0 {
        if encode_with_and_without_superres(cpi, size, dest, dest_size, &raw mut largest_tile_id_0)
            != AOM_CODEC_OK as i32
        {
            return AOM_CODEC_ERROR as i32;
        }
    } else {
        let orig_superres_mode: aom_superres_mode = (*cpi).superres_mode;
        (*cpi).superres_mode = (*cpi).oxcf.superres_cfg.superres_mode;
        if encode_with_recode_loop_and_filter(
            cpi,
            size,
            dest,
            dest_size,
            0 as *mut i64,
            0 as *mut i64,
            &raw mut largest_tile_id_0,
        ) != AOM_CODEC_OK as i32
        {
            return AOM_CODEC_ERROR as i32;
        }
        (*cpi).superres_mode = orig_superres_mode;
    }
    if (*seq_params).frame_id_numbers_present_flag != 0 {
        let mut i_0: i32 = 0;
        while i_0 < REF_FRAMES as i32 {
            if (*current_frame).refresh_frame_flags >> i_0 & 1 != 0 {
                (*cm).ref_frame_id[i_0 as usize] = (*cm).current_frame_id;
            }
            i_0 += 1;
        }
    }
    if (*cpi).svc.spatial_layer_id == (*cpi).svc.number_spatial_layers - 1 {
        (*cpi).svc.num_encoded_top_layer += 1;
    }
    if (*cm).seg.enabled != 0 {
        if (*cm).seg.update_map as i32 == 0 && !((*cm).last_frame_seg_map).is_null() {
            memcpy(
                (*(*cm).cur_frame).seg_map as *mut core::ffi::c_void,
                (*cm).last_frame_seg_map as *const core::ffi::c_void,
                (((*(*cm).cur_frame).mi_cols * (*(*cm).cur_frame).mi_rows) as usize)
                    .wrapping_mul(::core::mem::size_of::<u8>() as usize),
            );
        }
    }
    let release_scaled_refs: i32 = 0;
    if release_scaled_refs != 0
        || (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] == 0
    {
        if frame_is_intra_only(cm) == 0 {
            release_scaled_references(cpi);
        }
    }
    if (*cm).show_frame != 0 {
        (*cpi).last_show_frame_buf = (*cm).cur_frame;
    }
    if (*features).refresh_frame_context as i32 == REFRESH_FRAME_CONTEXT_BACKWARD as i32 {
        *(*cm).fc = (*((*cpi).tile_data).offset(largest_tile_id_0 as isize)).tctx;
        av1_reset_cdf_symbol_counters((*cm).fc as *mut frame_contexts);
    }
    if (*cm).tiles.large_scale == 0 {
        (*(*cm).cur_frame).frame_context = *(*cm).fc;
    }
    if (*tile_cfg).enable_ext_tile_debug {
        if (*cm).tiles.large_scale != 0 && is_stat_consumption_stage(cpi) != 0 {
            let mut fn_0: [core::ffi::c_char; 20] =
                ::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"./fc\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0",
                );
            fn_0[4] = ((*current_frame).frame_number)
                .wrapping_div(100 as u32)
                .wrapping_add('0' as i32 as u32) as core::ffi::c_char;
            fn_0[5] = ((*current_frame).frame_number)
                .wrapping_rem(100 as u32)
                .wrapping_div(10 as u32)
                .wrapping_add('0' as i32 as u32) as core::ffi::c_char;
            fn_0[6] = ((*current_frame).frame_number)
                .wrapping_rem(10 as u32)
                .wrapping_add('0' as i32 as u32) as core::ffi::c_char;
            fn_0[7] = '\0' as i32 as core::ffi::c_char;
            av1_print_frame_contexts((*cm).fc, fn_0.as_mut_ptr());
        }
    }
    (*cpi).last_frame_type = (*current_frame).frame_type;
    if (*cm).features.disable_cdf_update {
        (*cpi).frames_since_last_update += 1;
    } else {
        (*cpi).frames_since_last_update = 1;
    }
    if (*cpi).svc.spatial_layer_id == (*cpi).svc.number_spatial_layers - 1 {
        (*cpi).svc.prev_number_spatial_layers = (*cpi).svc.number_spatial_layers;
    }
    (*cpi).svc.prev_number_temporal_layers = (*cpi).svc.number_temporal_layers;
    (*cm).seg.update_map = 0 as u8;
    (*cm).seg.update_data = 0 as u8;
    (*cm).lf.mode_ref_delta_update = 0 as u8;
    if (*cm).show_frame != 0 {
        update_counters_for_show_frame(cpi);
    }
    return AOM_CODEC_OK as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_encode")]
pub unsafe extern "C-unwind" fn av1_encode(
    cpi: *mut AV1_COMP,
    dest: *mut u8,
    dest_size: usize,
    frame_input: *const EncodeFrameInput,
    frame_params: *const EncodeFrameParams,
    frame_size: *mut usize,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let current_frame: *mut CurrentFrame = &raw mut (*cm).current_frame;
    (*cpi).unscaled_source = (*frame_input).source;
    (*cpi).source = (*frame_input).source;
    (*cpi).unscaled_last_source = (*frame_input).last_source;
    (*current_frame).refresh_frame_flags = (*frame_params).refresh_frame_flags;
    (*cm).features.error_resilient_mode = (*frame_params).error_resilient_mode != 0;
    (*cm).features.primary_ref_frame = (*frame_params).primary_ref_frame;
    (*cm).current_frame.frame_type = (*frame_params).frame_type;
    (*cm).show_frame = (*frame_params).show_frame;
    (*cpi).ref_frame_flags = (*frame_params).ref_frame_flags;
    (*cpi).speed = (*frame_params).speed;
    (*cm).show_existing_frame = (*frame_params).show_existing_frame;
    (*cpi).existing_fb_idx_to_show = (*frame_params).existing_fb_idx_to_show;
    if (*cpi).oxcf.mode as i32 == GOOD as i32
        && (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_OBJECTIVE as i32
        && (*cpi).oxcf.algo_cfg.enable_tpl_model as i32 != 0
        && (*cpi).oxcf.q_cfg.aq_mode as i32 == NO_AQ as i32
        && (*cpi).common.seg.enabled == 0
        && (*cpi).roi.enabled == 0
        && (*cpi).oxcf.sb_qp_sweep == 0
        && (*cpi).use_ducky_encode == 0
        && (*cpi).oxcf.algo_cfg.sharpness != 3
    {
        (*cpi).do_border_pad = 1 != 0;
    } else {
        (*cpi).do_border_pad = 0 != 0;
    }
    memcpy(
        ((*cm).remapped_ref_idx).as_mut_ptr() as *mut core::ffi::c_void,
        ((*frame_params).remapped_ref_idx).as_ptr() as *const core::ffi::c_void,
        (REF_FRAMES as i32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    memcpy(
        &raw mut (*cpi).refresh_frame as *mut RefreshFrameInfo as *mut core::ffi::c_void,
        &(*frame_params).refresh_frame as *const RefreshFrameInfo as *const core::ffi::c_void,
        ::core::mem::size_of::<RefreshFrameInfo>() as usize,
    );
    if (*current_frame).frame_type as i32 == KEY_FRAME as i32
        && (*(*cpi).ppi).gf_group.refbuf_state[(*cpi).gf_frame_index as usize] as i32
            == REFBUF_RESET as i32
    {
        (*current_frame).frame_number = 0 as u32;
    }
    (*current_frame).order_hint =
        ((*current_frame).frame_number).wrapping_add((*frame_params).order_offset as u32);
    (*current_frame).display_order_hint = (*current_frame).order_hint;
    (*current_frame).order_hint = ((*current_frame).order_hint).wrapping_rem(
        (1 << (*(*cm).seq_params).order_hint_info.order_hint_bits_minus_1 + 1) as u32,
    );
    (*current_frame).pyramid_level = get_true_pyr_level(
        (*(*cpi).ppi).gf_group.layer_depth[(*cpi).gf_frame_index as usize],
        (*current_frame).display_order_hint as i32,
        (*(*cpi).ppi).gf_group.max_layer_depth,
    ) as u32;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    if (*cpi).oxcf.algo_cfg.enable_tpl_model as i32 != 0
        && av1_tpl_stats_ready(
            &raw mut (*(*cpi).ppi).tpl_data,
            (*cpi).gf_frame_index as i32,
        ) != 0
        && (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 != OVERLAY_UPDATE as i32
        && (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
            != INTNL_OVERLAY_UPDATE as i32
    {
        let mut is_last: i32 = 1;
        let mut i: i32 = 0;
        while i < (*gf_group).size {
            if (*gf_group).display_idx[i as usize]
                > (*gf_group).display_idx[(*cpi).gf_frame_index as usize]
            {
                is_last = 0;
                break;
            } else {
                i += 1;
            }
        }
        if is_last != 0 {
            let alloc_y_plane_only: i32 = if (*cpi).sf.tpl_sf.use_y_only_rate_distortion != 0 {
                1
            } else {
                0
            };
            (*(*cpi).ppi).tpl_data.prev_gop_arf_disp_order = -1 as i64;
            let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
            let mut available: i32 = 1;
            let mut ret: i32 = aom_realloc_frame_buffer(
                &raw mut (*(*cpi).ppi).tpl_data.prev_gop_arf_src,
                (*oxcf).frm_dim_cfg.width,
                (*oxcf).frm_dim_cfg.height,
                (*(*cm).seq_params).subsampling_x,
                (*(*cm).seq_params).subsampling_y,
                (*(*cm).seq_params).use_highbitdepth as i32,
                (*cpi).oxcf.border_in_pixels,
                (*cm).features.byte_alignment,
                0 as *mut aom_codec_frame_buffer_t,
                None,
                core::ptr::null_mut::<core::ffi::c_void>(),
                (*cpi).alloc_pyramid,
                alloc_y_plane_only,
            );
            if ret != 0 {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate tpl prev_gop_arf_src buf.\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
            if (*(*cpi).source).c2rust_unnamed.c2rust_unnamed.y_width
                == (*(*cpi).ppi)
                    .tpl_data
                    .prev_gop_arf_src
                    .c2rust_unnamed
                    .c2rust_unnamed
                    .y_width
                && (*(*cpi).source).c2rust_unnamed_0.c2rust_unnamed.y_height
                    == (*(*cpi).ppi)
                        .tpl_data
                        .prev_gop_arf_src
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .y_height
            {
                aom_yv12_copy_frame_c(
                    (*cpi).source,
                    &raw mut (*(*cpi).ppi).tpl_data.prev_gop_arf_src,
                    if alloc_y_plane_only != 0 {
                        1
                    } else {
                        av1_num_planes(cm)
                    },
                );
            } else {
                available = 0;
            }
            ret = aom_realloc_frame_buffer(
                &raw mut (*(*cpi).ppi).tpl_data.prev_gop_arf_tpl_recon,
                (*oxcf).frm_dim_cfg.width,
                (*oxcf).frm_dim_cfg.height,
                (*(*cm).seq_params).subsampling_x,
                (*(*cm).seq_params).subsampling_y,
                (*(*cm).seq_params).use_highbitdepth as i32,
                (*cpi).oxcf.border_in_pixels,
                (*cm).features.byte_alignment,
                0 as *mut aom_codec_frame_buffer_t,
                None,
                core::ptr::null_mut::<core::ffi::c_void>(),
                (*cpi).alloc_pyramid,
                alloc_y_plane_only,
            );
            if ret != 0 {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate tpl prev_gop_arf_tpl_recon buf.\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
            let prev_gop_arf_tpl_recon_buf: *mut YV12_BUFFER_CONFIG =
                if !((*(*cpi).ppi).tpl_data.tpl_frame).is_null() {
                    (*((*(*cpi).ppi).tpl_data.tpl_frame).offset((*cpi).gf_frame_index as isize))
                        .rec_picture
                } else {
                    0 as *mut YV12_BUFFER_CONFIG
                };
            if !prev_gop_arf_tpl_recon_buf.is_null()
                && (*prev_gop_arf_tpl_recon_buf)
                    .c2rust_unnamed
                    .c2rust_unnamed
                    .y_width
                    == (*(*cpi).ppi)
                        .tpl_data
                        .prev_gop_arf_tpl_recon
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .y_width
                && (*prev_gop_arf_tpl_recon_buf)
                    .c2rust_unnamed_0
                    .c2rust_unnamed
                    .y_height
                    == (*(*cpi).ppi)
                        .tpl_data
                        .prev_gop_arf_tpl_recon
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .y_height
            {
                aom_yv12_copy_frame_c(
                    prev_gop_arf_tpl_recon_buf,
                    &raw mut (*(*cpi).ppi).tpl_data.prev_gop_arf_tpl_recon,
                    if alloc_y_plane_only != 0 {
                        1
                    } else {
                        av1_num_planes(cm)
                    },
                );
            } else {
                available = 0;
            }
            if available != 0 {
                (*(*cpi).ppi).tpl_data.prev_gop_arf_disp_order =
                    (*current_frame).display_order_hint as i64;
            }
        }
    }
    if is_stat_generation_stage(cpi) != 0 {
        if (*cpi).oxcf.q_cfg.use_fixed_qp_offsets != 0 {
            av1_noop_first_pass_frame(cpi as *mut AV1_COMP, (*frame_input).ts_duration);
        } else {
            av1_first_pass(cpi as *mut AV1_COMP, (*frame_input).ts_duration);
        }
    } else if (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        || (*cpi).oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32
    {
        if encode_frame_to_data_rate(cpi, frame_size, dest, dest_size) != AOM_CODEC_OK as i32 {
            return AOM_CODEC_ERROR as i32;
        }
    } else {
        return AOM_CODEC_ERROR as i32;
    }
    if (*cpi).ext_ratectrl.ready != 0
        && ((*cpi).ext_ratectrl.funcs.update_encodeframe_result).is_some()
    {
        let codec_status: aom_codec_err_t = av1_extrc_update_encodeframe_result(
            &raw mut (*cpi).ext_ratectrl,
            (*frame_size << 3) as i64,
            (*cm).quant_params.base_qindex,
        );
        if codec_status as u32 != AOM_CODEC_OK as i32 as u32 {
            aom_internal_error(
                (*cm).error,
                codec_status,
                b"av1_extrc_update_encodeframe_result() failed\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    return AOM_CODEC_OK as i32;
}
unsafe extern "C-unwind" fn apply_denoise_2d(
    cpi: *mut AV1_COMP,
    sd: *const YV12_BUFFER_CONFIG,
    block_size: i32,
    noise_level: f32,
    time_stamp: i64,
    end_time: i64,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if ((*cpi).denoise_and_model).is_null() {
        (*cpi).denoise_and_model = aom_denoise_and_model_alloc(
            (*(*cm).seq_params).bit_depth as i32,
            block_size,
            noise_level,
        );
        if ((*cpi).denoise_and_model).is_null() {
            aom_set_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Error allocating denoise and model\0" as *const u8 as *const core::ffi::c_char,
            );
            return -1;
        }
    }
    if ((*cpi).film_grain_table).is_null() {
        (*cpi).film_grain_table =
            aom_malloc(::core::mem::size_of::<aom_film_grain_table_t>() as usize)
                as *mut aom_film_grain_table_t;
        if ((*cpi).film_grain_table).is_null() {
            aom_set_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Error allocating grain table\0" as *const u8 as *const core::ffi::c_char,
            );
            return -1;
        }
        memset(
            (*cpi).film_grain_table as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<aom_film_grain_table_t>() as usize,
        );
    }
    if aom_denoise_and_model_run(
        (*cpi).denoise_and_model,
        sd,
        &raw mut (*cm).film_grain_params,
        (*cpi).oxcf.enable_dnl_denoising,
    ) != 0
    {
        if (*cm).film_grain_params.apply_grain != 0 {
            aom_film_grain_table_append(
                (*cpi).film_grain_table,
                time_stamp,
                end_time,
                &raw mut (*cm).film_grain_params,
            );
        }
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_receive_raw_frame")]
pub unsafe extern "C-unwind" fn av1_receive_raw_frame(
    cpi: *mut AV1_COMP,
    frame_flags: aom_enc_frame_flags_t,
    sd: *const YV12_BUFFER_CONFIG,
    time_stamp: i64,
    end_time: i64,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let mut res: i32 = 0;
    let subsampling_x: i32 = (*sd).subsampling_x;
    let subsampling_y: i32 = (*sd).subsampling_y;
    let use_highbitdepth: i32 = ((*sd).flags & YV12_FLAG_HIGHBITDEPTH != 0) as i32;
    if (*seq_params).profile as i32 == PROFILE_0 as i32
        && (*seq_params).monochrome == 0
        && (subsampling_x != 1 || subsampling_y != 1)
    {
        aom_set_error(
            (*cm).error,
            AOM_CODEC_INVALID_PARAM,
            b"Non-4:2:0 color format requires profile 1 or 2\0" as *const u8
                as *const core::ffi::c_char,
        );
        return -1;
    }
    if (*seq_params).profile as i32 == PROFILE_1 as i32
        && !(subsampling_x == 0 && subsampling_y == 0)
    {
        aom_set_error(
            (*cm).error,
            AOM_CODEC_INVALID_PARAM,
            b"Profile 1 requires 4:4:4 color format\0" as *const u8 as *const core::ffi::c_char,
        );
        return -1;
    }
    if (*seq_params).profile as i32 == PROFILE_2 as i32
        && (*seq_params).bit_depth as u32 <= AOM_BITS_10 as i32 as u32
        && !(subsampling_x == 1 && subsampling_y == 0)
    {
        aom_set_error(
            (*cm).error,
            AOM_CODEC_INVALID_PARAM,
            b"Profile 2 bit-depth <= 10 requires 4:2:2 color format\0" as *const u8
                as *const core::ffi::c_char,
        );
        return -1;
    }
    if (*cpi).oxcf.noise_level > 0 as f32
        && !((*cpi).oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
            && (*cpi).oxcf.enable_dnl_denoising == 0)
    {
        if (*cpi).oxcf.mode as i32 == ALLINTRA as i32 {
            let mut y_noise_level: f64 = 0.0f64;
            av1_estimate_noise_level(
                sd,
                &raw mut y_noise_level,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
                (*(*cm).seq_params).bit_depth as i32,
                16,
            );
            (*cpi).oxcf.noise_level = (y_noise_level - 0.1f64) as f32;
            (*cpi).oxcf.noise_level = (if 0.0f64 > (*cpi).oxcf.noise_level as f64 {
                0.0f64
            } else {
                (*cpi).oxcf.noise_level as f64
            }) as f32;
            if (*cpi).oxcf.noise_level as f64 > 0.0f64 {
                (*cpi).oxcf.noise_level += 0.5f64 as f32;
            }
            (*cpi).oxcf.noise_level = (if 5.0f64 < (*cpi).oxcf.noise_level as f64 {
                5.0f64
            } else {
                (*cpi).oxcf.noise_level as f64
            }) as f32;
        }
        if apply_denoise_2d(
            cpi,
            sd,
            (*cpi).oxcf.noise_block_size,
            (*cpi).oxcf.noise_level,
            time_stamp,
            end_time,
        ) < 0
        {
            res = -1;
        }
    }
    if av1_lookahead_push(
        (*(*cpi).ppi).lookahead,
        sd,
        time_stamp,
        end_time,
        use_highbitdepth,
        (*cpi).alloc_pyramid,
        frame_flags,
    ) != 0
    {
        aom_set_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"av1_lookahead_push() failed\0" as *const u8 as *const core::ffi::c_char,
        );
        res = -1;
    }
    return res;
}
#[inline]
unsafe extern "C-unwind" fn update_keyframe_counters(cpi: *mut AV1_COMP) {
    if (*cpi).common.show_frame != 0 && (*cpi).rc.frames_to_key != 0 {
        let firstpass_info: *mut FIRSTPASS_INFO = &raw mut (*(*cpi).ppi).twopass.firstpass_info;
        if (*firstpass_info).past_stats_count > FIRSTPASS_INFO_STATS_PAST_MIN {
            av1_firstpass_info_move_cur_index_and_pop(firstpass_info);
        } else {
            av1_firstpass_info_move_cur_index(firstpass_info);
        }
        if (*cpi).svc.spatial_layer_id == (*cpi).svc.number_spatial_layers - 1 {
            (*cpi).rc.frames_since_key += 1;
            (*cpi).rc.frames_to_key -= 1;
            (*cpi).rc.frames_to_fwd_kf -= 1;
            (*cpi).rc.frames_since_scene_change += 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn update_frames_till_gf_update(cpi: *mut AV1_COMP) {
    if (*cpi).common.show_frame != 0
        || is_frame_droppable(
            &raw mut (*(*cpi).ppi).rtc_ref,
            &raw mut (*cpi).ext_flags.refresh_frame,
        ) != 0
    {
        if (*cpi).rc.frames_till_gf_update_due > 0 {
            (*cpi).rc.frames_till_gf_update_due -= 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn update_gf_group_index(cpi: *mut AV1_COMP) {
    (*cpi).gf_frame_index = ((*cpi).gf_frame_index).wrapping_add(1);
    if (*cpi).gf_frame_index as i32 == MAX_STATIC_GF_GROUP_LENGTH {
        (*cpi).gf_frame_index = 0 as u8;
    }
}
unsafe extern "C-unwind" fn update_fb_of_context_type(
    cpi: *const AV1_COMP,
    fb_of_context_type: *mut i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let current_frame_ref_type: i32 = get_current_frame_ref_type(cpi) as i32;
    if frame_is_intra_only(cm) != 0
        || (*cm).features.error_resilient_mode as i32 != 0
        || (*cpi).ext_flags.use_primary_ref_none as i32 != 0
    {
        let mut i: i32 = 0;
        while i < REF_FRAMES as i32 {
            *fb_of_context_type.offset(i as isize) = -1;
            i += 1;
        }
        *fb_of_context_type.offset(current_frame_ref_type as isize) = if (*cm).show_frame != 0 {
            get_ref_frame_map_idx(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME)
        } else {
            get_ref_frame_map_idx(cm, ALTREF_FRAME as i32 as MV_REFERENCE_FRAME)
        };
    }
    if encode_show_existing_frame(cm) == 0 {
        if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 {
            *fb_of_context_type.offset(current_frame_ref_type as isize) = 0;
        } else {
            let mut i_0: i32 = 0;
            while i_0 < REF_FRAMES as i32 {
                if (*cm).current_frame.refresh_frame_flags & 1 << i_0 != 0 {
                    *fb_of_context_type.offset(current_frame_ref_type as isize) = i_0;
                    break;
                } else {
                    i_0 += 1;
                }
            }
        }
    }
}
unsafe extern "C-unwind" fn update_rc_counts(cpi: *mut AV1_COMP) {
    update_keyframe_counters(cpi);
    update_frames_till_gf_update(cpi);
    update_gf_group_index(cpi);
}
unsafe extern "C-unwind" fn update_end_of_frame_stats(cpi: *mut AV1_COMP) {
    if (*cpi).do_frame_data_update {
        if (*cpi).common.show_existing_frame == 0 {
            let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
            let lf: *mut loopfilter = &raw mut (*cm).lf;
            (*(*cpi).ppi).filter_level[0] = (*lf).backup_filter_level[0];
            (*(*cpi).ppi).filter_level[1] = (*lf).backup_filter_level[1];
            (*(*cpi).ppi).filter_level_u = (*lf).backup_filter_level_u;
            (*(*cpi).ppi).filter_level_v = (*lf).backup_filter_level_v;
        }
    }
    (*(*cpi).ppi).mv_stats = (*cpi).mv_stats;
}
#[inline]
unsafe extern "C-unwind" fn update_gm_stats(cpi: *mut AV1_COMP) {
    let update_type: FRAME_UPDATE_TYPE =
        (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize];
    let mut i: i32 = 0;
    let mut is_gm_present: i32 = 0;
    i = 0;
    while i < REF_FRAMES as i32 {
        if (*cpi).common.global_motion[i as usize].wmtype as i32 != IDENTITY as i32 {
            is_gm_present = 1;
            break;
        } else {
            i += 1;
        }
    }
    let update_actual_stats: i32 = 1;
    if update_actual_stats != 0 {
        if (*(*cpi).ppi).valid_gm_model_found[update_type as usize] == i32::MAX {
            (*(*cpi).ppi).valid_gm_model_found[update_type as usize] = is_gm_present;
        } else {
            (*(*cpi).ppi).valid_gm_model_found[update_type as usize] |= is_gm_present;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_post_encode_updates"
)]
pub unsafe extern "C-unwind" fn av1_post_encode_updates(
    cpi: *mut AV1_COMP,
    cpi_data: *const AV1_COMP_DATA,
) {
    let ppi: *mut AV1_PRIMARY = (*cpi).ppi;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if (*ppi).b_freeze_internal_state != 0 {
        if (*ppi).b_calculate_psnr != 0 && (*cpi_data).frame_size > 0 as usize {
            if (*cm).show_existing_frame != 0
                || is_stat_generation_stage(cpi) == 0 && (*cm).show_frame != 0
            {
                generate_psnr_packet(cpi);
            }
        }
        if (*cpi_data).pop_lookahead == 1 {
            av1_lookahead_pop(
                (*(*cpi).ppi).lookahead,
                (*cpi_data).flush,
                (*cpi).compressor_stage,
            );
        }
        return;
    }
    update_gm_stats(cpi);
    if !((*cpi).twopass_frame.this_frame).is_null()
        && !((*(*ppi).twopass.stats_buf_ctx).total_left_stats).is_null()
    {
        subtract_stats(
            (*(*ppi).twopass.stats_buf_ctx).total_left_stats,
            (*cpi).twopass_frame.this_frame,
        );
    }
    if is_stat_generation_stage(cpi) == 0 && !(*cpi).is_dropped_frame {
        if (*ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] == 2
            && (*ppi).gf_group.frame_parallel_level[((*cpi).gf_frame_index as i32 - 1) as usize]
                == 1
            && (*ppi).gf_group.update_type[((*cpi).gf_frame_index as i32 - 1) as usize] as i32
                == INTNL_ARF_UPDATE as i32
        {
            memcpy(
                ((*cm).ref_frame_map).as_mut_ptr() as *mut core::ffi::c_void,
                ((*ppi).ref_frame_map_copy).as_mut_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[*mut RefCntBuffer; 8]>() as usize,
            );
        }
        refresh_reference_frames(cpi);
        if (*ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] == 1
            && (*ppi).gf_group.update_type[(*cpi).gf_frame_index as usize] as i32
                == INTNL_ARF_UPDATE as i32
        {
            memcpy(
                ((*ppi).ref_frame_map_copy).as_mut_ptr() as *mut core::ffi::c_void,
                ((*cm).ref_frame_map).as_mut_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[*mut RefCntBuffer; 8]>() as usize,
            );
        }
        av1_rc_postencode_update(cpi as *mut AV1_COMP, (*cpi_data).frame_size as u64);
    }
    if (*cpi_data).pop_lookahead == 1 {
        av1_lookahead_pop(
            (*(*cpi).ppi).lookahead,
            (*cpi_data).flush,
            (*cpi).compressor_stage,
        );
    }
    if (*cpi).common.show_frame != 0 {
        (*(*cpi).ppi).ts_start_last_show_frame = (*cpi_data).ts_frame_start;
        (*(*cpi).ppi).ts_end_last_show_frame = (*cpi_data).ts_frame_end;
    }
    if (*ppi).level_params.keep_level_stats != 0 && is_stat_generation_stage(cpi) == 0 {
        if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
            && (*ppi).gf_group.refbuf_state[(*cpi).gf_frame_index as usize] as i32
                == REFBUF_RESET as i32
        {
            av1_init_level_info(cpi as *mut AV1_COMP);
        }
        av1_update_level_info(
            cpi as *mut AV1_COMP,
            (*cpi_data).frame_size,
            (*cpi_data).ts_frame_start,
            (*cpi_data).ts_frame_end,
        );
    }
    if is_stat_generation_stage(cpi) == 0 {
        if has_no_stats_stage(cpi) == 0 {
            av1_twopass_postencode_update(cpi as *mut AV1_COMP);
        }
        update_fb_of_context_type(cpi, ((*ppi).fb_of_context_type).as_mut_ptr());
        update_rc_counts(cpi);
        update_end_of_frame_stats(cpi);
    }
    if (*ppi).rtc_ref.set_ref_frame_config != 0 && !(*cpi).is_dropped_frame {
        av1_svc_update_buffer_slot_refreshed(cpi as *mut AV1_COMP);
        av1_svc_set_reference_was_previous(cpi as *mut AV1_COMP);
    }
    if (*ppi).use_svc != 0 {
        av1_save_layer_context(cpi as *mut AV1_COMP);
    }
    if (*ppi).b_calculate_psnr != 0 && (*cpi_data).frame_size > 0 as usize {
        if (*cm).show_existing_frame != 0
            || is_stat_generation_stage(cpi) == 0 && (*cm).show_frame != 0
        {
            generate_psnr_packet(cpi);
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_compressed_data"
)]
pub unsafe extern "C-unwind" fn av1_get_compressed_data(
    cpi: *mut AV1_COMP,
    cpi_data: *mut AV1_COMP_DATA,
) -> i32 {
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    loop {
        match crate::jump::scope((((*(*cm).error).jmp).as_mut_ptr()).cast(), || {
            (*(*cm).error).setjmp = 1;
            if (*(*cpi).ppi).use_svc != 0 {
                av1_one_pass_cbr_svc_start_layer(cpi as *mut AV1_COMP);
            }
            (*cpi).is_dropped_frame = 0 != 0;
            (*cm).showable_frame = 0;
            (*cpi_data).frame_size = 0 as usize;
            av1_set_high_precision_mv(cpi, 1, 0);
            (*cm).features.refresh_frame_context =
                (if (*oxcf).tool_cfg.frame_parallel_decoding_mode as i32 != 0 {
                    REFRESH_FRAME_CONTEXT_DISABLED as i32
                } else {
                    REFRESH_FRAME_CONTEXT_BACKWARD as i32
                }) as REFRESH_FRAME_CONTEXT_MODE;
            if (*oxcf).tile_cfg.enable_large_scale_tile {
                (*cm).features.refresh_frame_context =
                    REFRESH_FRAME_CONTEXT_DISABLED as i32 as REFRESH_FRAME_CONTEXT_MODE;
            }
            if (assign_cur_frame_new_fb(cm)).is_null() {
                aom_internal_error(
                    (*cpi).common.error,
                    AOM_CODEC_ERROR,
                    b"Failed to allocate new cur_frame\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            let result: i32 = av1_encode_strategy(
                cpi,
                &raw mut (*cpi_data).frame_size,
                (*cpi_data).cx_data as *mut u8,
                (*cpi_data).cx_data_sz,
                &raw mut (*cpi_data).lib_flags,
                &raw mut (*cpi_data).ts_frame_start,
                &raw mut (*cpi_data).ts_frame_end,
                (*cpi_data).timestamp_ratio,
                &raw mut (*cpi_data).pop_lookahead,
                (*cpi_data).flush,
            ) as i32;
            (*cpi).rc.use_external_qp_one_pass = 0;
            if result == -1 {
                (*(*cm).error).setjmp = 0;
                return -1;
            }
            if result != AOM_CODEC_OK as i32 {
                aom_internal_error(
                    (*cpi).common.error,
                    AOM_CODEC_ERROR,
                    b"Failed to encode frame\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            (*(*cm).error).setjmp = 0;
            return AOM_CODEC_OK as i32;
        }) {
            Some(value) => return value,
            None => {
                (*(*cm).error).setjmp = 0;
                return (*(*cm).error).error_code as i32;
            }
        }
    }
}
unsafe extern "C-unwind" fn scale_references_fpmt(
    cpi: *mut AV1_COMP,
    ref_buffers_used_map: *mut i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut ref_frame: MV_REFERENCE_FRAME = 0;
    ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    while ref_frame as i32 <= ALTREF_FRAME as i32 {
        if (*cpi).ref_frame_flags & av1_ref_frame_flag_list[ref_frame as usize] as i32 != 0 {
            let ref_0: *const YV12_BUFFER_CONFIG =
                get_ref_frame_yv12_buf(cm, ref_frame) as *const YV12_BUFFER_CONFIG;
            if ref_0.is_null() {
                (*cpi).scaled_ref_buf[(ref_frame as i32 - 1) as usize] = 0 as *mut RefCntBuffer;
            } else {
                if cfg!(debug_assertions) as i32 != 0
                    && !((*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width == (*cm).width
                        && (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height == (*cm).height)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"ref->y_crop_width == cm->width && ref->y_crop_height == cm->height\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                            as *const core::ffi::c_char,
                        5549 as u32,
                        (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                            *b"scale_references_fpmt\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                let buf: *mut RefCntBuffer = get_ref_frame_buf(cm, ref_frame);
                (*cpi).scaled_ref_buf[(ref_frame as i32 - 1) as usize] = buf;
                let mut i: i32 = 0;
                while i < (*(*cm).buffer_pool).num_frame_bufs as i32 {
                    if &raw mut *((*(*cm).buffer_pool).frame_bufs).offset(i as isize)
                        as *mut RefCntBuffer
                        == buf
                    {
                        *ref_buffers_used_map |= 1 << i;
                    }
                    i += 1;
                }
            }
        } else if has_no_stats_stage(cpi) == 0 {
            (*cpi).scaled_ref_buf[(ref_frame as i32 - 1) as usize] = 0 as *mut RefCntBuffer;
        }
        ref_frame += 1;
    }
}
unsafe extern "C-unwind" fn increment_scaled_ref_counts_fpmt(
    buffer_pool: *mut BufferPool,
    ref_buffers_used_map: i32,
) {
    let mut i: i32 = 0;
    while i < (*buffer_pool).num_frame_bufs as i32 {
        if ref_buffers_used_map & 1 << i != 0 {
            let fresh3 = &raw mut (*((*buffer_pool).frame_bufs).offset(i as isize)).ref_count;
            *fresh3 += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_release_scaled_references_fpmt"
)]
pub unsafe extern "C-unwind" fn av1_release_scaled_references_fpmt(cpi: *mut AV1_COMP) {
    let mut i: i32 = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        let buf: *mut RefCntBuffer = (*cpi).scaled_ref_buf[i as usize];
        if !buf.is_null() {
            (*cpi).scaled_ref_buf[i as usize] = 0 as *mut RefCntBuffer;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_decrement_ref_counts_fpmt"
)]
pub unsafe extern "C-unwind" fn av1_decrement_ref_counts_fpmt(
    buffer_pool: *mut BufferPool,
    ref_buffers_used_map: i32,
) {
    let mut i: i32 = 0;
    while i < (*buffer_pool).num_frame_bufs as i32 {
        if ref_buffers_used_map & 1 << i != 0 {
            let fresh2 = &raw mut (*((*buffer_pool).frame_bufs).offset(i as isize)).ref_count;
            *fresh2 -= 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_sc_decisions")]
pub unsafe extern "C-unwind" fn av1_init_sc_decisions(ppi: *mut AV1_PRIMARY) {
    let first_cpi: *mut AV1_COMP = (*ppi).cpi as *mut AV1_COMP;
    let mut i: i32 = 1;
    while i < (*ppi).num_fp_contexts {
        let cur_cpi: *mut AV1_COMP = (*ppi).parallel_cpi[i as usize];
        (*cur_cpi).common.features.allow_screen_content_tools =
            (*first_cpi).common.features.allow_screen_content_tools;
        (*cur_cpi).common.features.allow_intrabc = (*first_cpi).common.features.allow_intrabc;
        (*cur_cpi).use_screen_content_tools = (*first_cpi).use_screen_content_tools;
        (*cur_cpi).is_screen_content_type = (*first_cpi).is_screen_content_type;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_parallel_frame_enc_data"
)]
pub unsafe extern "C-unwind" fn av1_get_parallel_frame_enc_data(
    ppi: *mut AV1_PRIMARY,
    first_cpi_data: *mut AV1_COMP_DATA,
) -> *mut AV1_COMP {
    let mut cpi_idx: i32 = 0;
    let mut i: i32 = 1;
    while i < (*ppi).num_fp_contexts {
        if (*(*ppi).cpi).gf_frame_index as i32
            == (*(*ppi).parallel_cpi[i as usize]).gf_frame_index as i32
        {
            cpi_idx = i;
            break;
        } else {
            i += 1;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !(cpi_idx > 0) {
        crate::platform::ferrisma_assert_fail(
            b"cpi_idx > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            5625 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"av1_get_parallel_frame_enc_data\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && (*(*ppi).parallel_cpi[cpi_idx as usize])
            .common
            .show_existing_frame
            != 0
    {
        crate::platform::ferrisma_assert_fail(
            b"!ppi->parallel_cpi[cpi_idx]->common.show_existing_frame\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            5626 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"av1_get_parallel_frame_enc_data\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if !((*(*ppi).cpi).common.cur_frame).is_null() {
        (*(*(*ppi).cpi).common.cur_frame).ref_count -= 1;
        (*(*ppi).cpi).common.cur_frame = 0 as *mut RefCntBuffer;
    }
    (*ppi).cpi = (*ppi).parallel_cpi[cpi_idx as usize];
    (*ppi).parallel_cpi[cpi_idx as usize] = (*ppi).parallel_cpi[0];
    (*ppi).parallel_cpi[0] = (*ppi).cpi;
    let data: *mut AV1_COMP_DATA = &raw mut *((*ppi).parallel_frames_data)
        .as_mut_ptr()
        .offset((cpi_idx - 1) as isize) as *mut AV1_COMP_DATA;
    if cfg!(debug_assertions) as i32 != 0 && !((*data).frame_size > 0 as usize) {
        crate::platform::ferrisma_assert_fail(
            b"data->frame_size > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            5642 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"av1_get_parallel_frame_enc_data\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*data).frame_size > (*first_cpi_data).cx_data_sz {
        aom_internal_error(
            &raw mut (*ppi).error as *mut aom_internal_error_info,
            AOM_CODEC_ERROR,
            b"first_cpi_data->cx_data buffer full\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    (*first_cpi_data).lib_flags = (*data).lib_flags;
    (*first_cpi_data).ts_frame_start = (*data).ts_frame_start;
    (*first_cpi_data).ts_frame_end = (*data).ts_frame_end;
    memcpy(
        (*first_cpi_data).cx_data as *mut core::ffi::c_void,
        (*data).cx_data as *const core::ffi::c_void,
        (*data).frame_size,
    );
    (*first_cpi_data).frame_size = (*data).frame_size;
    if (*(*ppi).cpi).common.show_frame != 0 {
        (*first_cpi_data).pop_lookahead = 1;
    }
    return (*ppi).cpi as *mut AV1_COMP;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_init_parallel_frame_context"
)]
pub unsafe extern "C-unwind" fn av1_init_parallel_frame_context(
    first_cpi_data: *const AV1_COMP_DATA,
    ppi: *mut AV1_PRIMARY,
    ref_buffers_used_map: *mut i32,
) -> i32 {
    let first_cpi: *mut AV1_COMP = (*ppi).cpi as *mut AV1_COMP;
    let gf_group: *mut GF_GROUP = &raw mut (*ppi).gf_group;
    let gf_index_start: i32 = (*first_cpi).gf_frame_index as i32;
    if cfg!(debug_assertions) as i32 != 0
        && !((*gf_group).frame_parallel_level[gf_index_start as usize] == 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"gf_group->frame_parallel_level[gf_index_start] == 1\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            5668 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"av1_init_parallel_frame_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut parallel_frame_count: i32 = 0;
    let mut cur_frame_num: i32 = (*first_cpi).common.current_frame.frame_number as i32;
    let mut show_frame_count: i32 = (*first_cpi).frame_index_set.show_frame_count;
    let mut frames_since_key: i32 = (*first_cpi).rc.frames_since_key;
    let mut frames_to_key: i32 = (*first_cpi).rc.frames_to_key;
    let mut frames_to_fwd_kf: i32 = (*first_cpi).rc.frames_to_fwd_kf;
    let mut cur_frame_disp: i32 =
        cur_frame_num + (*gf_group).arf_src_offset[gf_index_start as usize] as i32;
    let mut stats_in: *const FIRSTPASS_STATS = (*first_cpi).twopass_frame.stats_in;
    if cfg!(debug_assertions) as i32 != 0 && !(*ref_buffers_used_map == 0) {
        crate::platform::ferrisma_assert_fail(
            b"*ref_buffers_used_map == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            5678 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"av1_init_parallel_frame_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if !((*first_cpi).common.cur_frame).is_null() {
        (*(*first_cpi).common.cur_frame).ref_count -= 1;
        (*first_cpi).common.cur_frame = 0 as *mut RefCntBuffer;
    }
    let mut ref_frame_map_pairs: [RefFrameMapPair; 8] = [RefFrameMapPair {
        pyr_level: 0,
        disp_order: 0,
    }; 8];
    let mut first_ref_frame_map_pairs: [RefFrameMapPair; 8] = [RefFrameMapPair {
        pyr_level: 0,
        disp_order: 0,
    }; 8];
    init_ref_map_pair(first_cpi, first_ref_frame_map_pairs.as_mut_ptr());
    memcpy(
        ref_frame_map_pairs.as_mut_ptr() as *mut core::ffi::c_void,
        first_ref_frame_map_pairs.as_mut_ptr() as *const core::ffi::c_void,
        (::core::mem::size_of::<RefFrameMapPair>() as usize)
            .wrapping_mul(REF_FRAMES as i32 as usize),
    );
    if (*gf_group).update_type[gf_index_start as usize] as i32 == INTNL_ARF_UPDATE as i32 {
        (*first_cpi).ref_refresh_index = av1_calc_refresh_idx_for_intnl_arf(
            first_cpi,
            ref_frame_map_pairs.as_mut_ptr(),
            gf_index_start,
        );
        if cfg!(debug_assertions) as i32 != 0
            && !((*first_cpi).ref_refresh_index != -1
                && (*first_cpi).ref_refresh_index < REF_FRAMES as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"first_cpi->ref_refresh_index != INVALID_IDX && first_cpi->ref_refresh_index < REF_FRAMES\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder.c\0" as *const u8
                    as *const core::ffi::c_char,
                5698 as u32,
                (::core::mem::transmute::<
                    [u8; 32],
                    [core::ffi::c_char; 32],
                >(*b"av1_init_parallel_frame_context\0"))
                    .as_ptr(),
            );
        } else {
        };
        (*first_cpi).refresh_idx_available = 1 != 0;
        ref_frame_map_pairs[(*first_cpi).ref_refresh_index as usize].disp_order =
            (*gf_group).display_idx[gf_index_start as usize];
        ref_frame_map_pairs[(*first_cpi).ref_refresh_index as usize].pyr_level =
            (*gf_group).layer_depth[gf_index_start as usize];
    }
    (*first_cpi).do_frame_data_update = 0 != 0;
    if (*gf_group).arf_src_offset[gf_index_start as usize] as i32 == 0 {
        (*first_cpi).time_stamps.prev_ts_start = (*ppi).ts_start_last_show_frame;
        (*first_cpi).time_stamps.prev_ts_end = (*ppi).ts_end_last_show_frame;
    }
    av1_get_ref_frames(
        first_ref_frame_map_pairs.as_mut_ptr(),
        cur_frame_disp,
        first_cpi,
        gf_index_start,
        1,
        ((*first_cpi).common.remapped_ref_idx).as_mut_ptr(),
    );
    scale_references_fpmt(first_cpi, ref_buffers_used_map);
    parallel_frame_count += 1;
    let mut i: i32 = gf_index_start + 1;
    while i < (*gf_group).size {
        if (*gf_group).arf_src_offset[(i - 1) as usize] as i32 == 0 {
            cur_frame_num += 1;
            show_frame_count += 1;
            if frames_to_fwd_kf <= 0 {
                frames_to_fwd_kf = (*first_cpi).oxcf.kf_cfg.fwd_kf_dist;
            }
            if frames_to_key != 0 {
                frames_since_key += 1;
                frames_to_key -= 1;
                frames_to_fwd_kf -= 1;
            }
            stats_in = stats_in.offset(1);
        }
        cur_frame_disp = cur_frame_num + (*gf_group).arf_src_offset[i as usize] as i32;
        if (*gf_group).frame_parallel_level[i as usize] == 2 {
            let cur_cpi: *mut AV1_COMP = (*ppi).parallel_cpi[parallel_frame_count as usize];
            let cur_cpi_data: *mut AV1_COMP_DATA = &raw mut *((*ppi).parallel_frames_data)
                .as_mut_ptr()
                .offset((parallel_frame_count - 1) as isize)
                as *mut AV1_COMP_DATA;
            (*cur_cpi).gf_frame_index = i as u8;
            (*cur_cpi).framerate = (*first_cpi).framerate;
            (*cur_cpi).common.current_frame.frame_number = cur_frame_num as u32;
            (*cur_cpi).common.current_frame.frame_type = (*gf_group).frame_type[i as usize];
            (*cur_cpi).frame_index_set.show_frame_count = show_frame_count;
            (*cur_cpi).rc.frames_since_key = frames_since_key;
            (*cur_cpi).rc.frames_to_key = frames_to_key;
            (*cur_cpi).rc.frames_to_fwd_kf = frames_to_fwd_kf;
            (*cur_cpi).rc.active_worst_quality = (*first_cpi).rc.active_worst_quality;
            (*cur_cpi).rc.avg_frame_bandwidth = (*first_cpi).rc.avg_frame_bandwidth;
            (*cur_cpi).rc.max_frame_bandwidth = (*first_cpi).rc.max_frame_bandwidth;
            (*cur_cpi).rc.min_frame_bandwidth = (*first_cpi).rc.min_frame_bandwidth;
            (*cur_cpi).rc.intervals_till_gf_calculate_due =
                (*first_cpi).rc.intervals_till_gf_calculate_due;
            (*cur_cpi).mv_search_params.max_mv_magnitude =
                (*first_cpi).mv_search_params.max_mv_magnitude;
            if (*gf_group).update_type[(*cur_cpi).gf_frame_index as usize] as i32
                == INTNL_ARF_UPDATE as i32
            {
                (*cur_cpi).common.lf.mode_ref_delta_enabled = 1 as u8;
            }
            (*cur_cpi).do_frame_data_update = 0 != 0;
            if (*gf_group).arf_src_offset[i as usize] as i32 == 0 {
                let src_index: i32 = (*gf_group).src_offset[i as usize];
                let prev_source: *mut lookahead_entry = av1_lookahead_peek(
                    (*ppi).lookahead,
                    src_index - 1,
                    (*cur_cpi).compressor_stage,
                );
                (*cur_cpi).time_stamps.prev_ts_start = (*prev_source).ts_start;
                (*cur_cpi).time_stamps.prev_ts_end = (*prev_source).ts_end;
            }
            (*cur_cpi).time_stamps.first_ts_start = (*first_cpi).time_stamps.first_ts_start;
            memcpy(
                ((*cur_cpi).common.ref_frame_map).as_mut_ptr() as *mut core::ffi::c_void,
                ((*first_cpi).common.ref_frame_map).as_mut_ptr() as *const core::ffi::c_void,
                ::core::mem::size_of::<[*mut RefCntBuffer; 8]>() as usize,
            );
            (*cur_cpi_data).lib_flags = 0 as u32;
            (*cur_cpi_data).timestamp_ratio = (*first_cpi_data).timestamp_ratio;
            (*cur_cpi_data).flush = (*first_cpi_data).flush;
            (*cur_cpi_data).frame_size = 0 as usize;
            if (*gf_group).update_type[gf_index_start as usize] as i32 == INTNL_ARF_UPDATE as i32 {
                (*cur_cpi_data).lib_flags = (*first_cpi_data).lib_flags;
                (*cur_cpi).ref_refresh_index = av1_calc_refresh_idx_for_intnl_arf(
                    cur_cpi,
                    ref_frame_map_pairs.as_mut_ptr(),
                    i,
                );
                (*cur_cpi).refresh_idx_available = 1 != 0;
                (*cur_cpi).ref_idx_to_skip = (*first_cpi).ref_refresh_index;
            } else {
                (*cur_cpi).ref_idx_to_skip = INVALID_IDX;
                (*cur_cpi).ref_refresh_index = INVALID_IDX;
                (*cur_cpi).refresh_idx_available = 0 != 0;
            }
            (*cur_cpi).twopass_frame.stats_in = stats_in;
            av1_get_ref_frames(
                first_ref_frame_map_pairs.as_mut_ptr(),
                cur_frame_disp,
                cur_cpi,
                i,
                1,
                ((*cur_cpi).common.remapped_ref_idx).as_mut_ptr(),
            );
            scale_references_fpmt(cur_cpi, ref_buffers_used_map);
            parallel_frame_count += 1;
        }
        if i == (*gf_group).size - 1
            || (*gf_group).frame_parallel_level[(i + 1) as usize] == 0
                && ((*gf_group).update_type[(i + 1) as usize] as i32 == ARF_UPDATE as i32
                    || (*gf_group).update_type[(i + 1) as usize] as i32 == INTNL_ARF_UPDATE as i32)
            || (*gf_group).frame_parallel_level[(i + 1) as usize] == 1
        {
            (*(*ppi).parallel_cpi[(parallel_frame_count - 1) as usize]).do_frame_data_update =
                1 != 0;
            break;
        } else {
            i += 1;
        }
    }
    increment_scaled_ref_counts_fpmt((*first_cpi).common.buffer_pool, *ref_buffers_used_map);
    return parallel_frame_count;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_preview_raw_frame"
)]
pub unsafe extern "C-unwind" fn av1_get_preview_raw_frame(
    cpi: *mut AV1_COMP,
    dest: *mut YV12_BUFFER_CONFIG,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if (*cm).show_frame == 0 {
        return -1;
    } else {
        let mut ret: i32 = 0;
        if !((*cm).cur_frame).is_null() && !(*cpi).oxcf.algo_cfg.skip_postproc_filtering {
            *dest = (*(*cm).cur_frame).buf;
            (*dest).c2rust_unnamed.c2rust_unnamed.y_width = (*cm).width;
            (*dest).c2rust_unnamed_0.c2rust_unnamed.y_height = (*cm).height;
            (*dest).c2rust_unnamed.c2rust_unnamed.uv_width =
                (*cm).width >> (*(*cm).seq_params).subsampling_x;
            (*dest).c2rust_unnamed_0.c2rust_unnamed.uv_height =
                (*cm).height >> (*(*cm).seq_params).subsampling_y;
            ret = 0;
        } else {
            ret = -1;
        }
        return ret;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_last_show_frame"
)]
pub unsafe extern "C-unwind" fn av1_get_last_show_frame(
    cpi: *mut AV1_COMP,
    frame: *mut YV12_BUFFER_CONFIG,
) -> i32 {
    if ((*cpi).last_show_frame_buf).is_null()
        || (*cpi).oxcf.algo_cfg.skip_postproc_filtering as i32 != 0
    {
        return -1;
    }
    *frame = (*(*cpi).last_show_frame_buf).buf;
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_copy_new_frame_enc"
)]
pub unsafe extern "C-unwind" fn av1_copy_new_frame_enc(
    cm: *mut AV1_COMMON,
    new_frame: *mut YV12_BUFFER_CONFIG,
    sd: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if equal_dimensions_and_border(new_frame, sd) == 0 {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"Incorrect buffer dimensions\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
        aom_yv12_copy_frame_c(new_frame, sd as *mut yv12_buffer_config, num_planes);
    }
    return (*(*cm).error).error_code;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_internal_size")]
pub unsafe extern "C-unwind" fn av1_set_internal_size(
    oxcf: *mut AV1EncoderConfig,
    resize_pending_params: *mut ResizePendingParams,
    horiz_mode: AOM_SCALING_MODE,
    vert_mode: AOM_SCALING_MODE,
) -> i32 {
    let mut hr: i32 = 0;
    let mut hs: i32 = 0;
    let mut vr: i32 = 0;
    let mut vs: i32 = 0;
    if horiz_mode as u32 > AOME_ONETHREE as i32 as u32
        || vert_mode as u32 > AOME_ONETHREE as i32 as u32
    {
        return -1;
    }
    Scale2Ratio(horiz_mode, &raw mut hr, &raw mut hs);
    Scale2Ratio(vert_mode, &raw mut vr, &raw mut vs);
    (*resize_pending_params).width = (hs - 1 + (*oxcf).frm_dim_cfg.width * hr) / hs;
    (*resize_pending_params).height = (vs - 1 + (*oxcf).frm_dim_cfg.height * vr) / vs;
    if horiz_mode as u32 != AOME_NORMAL as i32 as u32
        || vert_mode as u32 != AOME_NORMAL as i32 as u32
    {
        (*oxcf).resize_cfg.resize_mode = RESIZE_FIXED as i32 as RESIZE_MODE;
        (*oxcf).algo_cfg.enable_tpl_model = 0 != 0;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_quantizer")]
pub unsafe extern "C-unwind" fn av1_get_quantizer(cpi: *mut AV1_COMP) -> i32 {
    return (*cpi).common.quant_params.base_qindex;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_convert_sect5obus_to_annexb"
)]
pub unsafe extern "C-unwind" fn av1_convert_sect5obus_to_annexb(
    buffer: *mut u8,
    buffer_size: usize,
    frame_size: *mut usize,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(*frame_size <= buffer_size) {
        crate::platform::ferrisma_assert_fail(
            b"*frame_size <= buffer_size\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            5900 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"av1_convert_sect5obus_to_annexb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut output_size: usize = 0 as usize;
    let mut remaining_size: usize = *frame_size;
    let mut buff_ptr: *mut u8 = buffer;
    while remaining_size > 0 as usize {
        let mut saved_obu_header: [u8; 2] = [0; 2];
        let mut obu_payload_size: u64 = 0;
        let mut length_of_payload_size: usize = 0;
        let mut length_of_obu_size: usize = 0;
        let obu_header_size: u32 = (if *buff_ptr.offset(0) as i32 >> 2 & 0x1 != 0 {
            2
        } else {
            1
        }) as u32;
        let mut obu_bytes_read: usize = obu_header_size as usize;
        memcpy(
            saved_obu_header.as_mut_ptr() as *mut core::ffi::c_void,
            buff_ptr as *const core::ffi::c_void,
            obu_header_size as usize,
        );
        saved_obu_header[0] = (saved_obu_header[0] as i32 & !(0x2)) as u8;
        if aom_uleb_decode(
            buff_ptr.offset(obu_header_size as isize),
            remaining_size.wrapping_sub(obu_header_size as usize),
            &raw mut obu_payload_size,
            &raw mut length_of_payload_size,
        ) != 0
        {
            return AOM_CODEC_ERROR as i32;
        }
        obu_bytes_read = obu_bytes_read.wrapping_add(length_of_payload_size);
        let obu_size: u64 = (obu_header_size as u64).wrapping_add(obu_payload_size);
        length_of_obu_size = aom_uleb_size_in_bytes(obu_size);
        if length_of_obu_size.wrapping_add(obu_header_size as usize)
            > buffer_size
                .wrapping_sub(output_size)
                .wrapping_sub(remaining_size.wrapping_sub(obu_bytes_read))
        {
            return AOM_CODEC_ERROR as i32;
        }
        memmove(
            buff_ptr
                .offset(length_of_obu_size as isize)
                .offset(obu_header_size as isize) as *mut core::ffi::c_void,
            buff_ptr.offset(obu_bytes_read as isize) as *const core::ffi::c_void,
            remaining_size.wrapping_sub(obu_bytes_read),
        );
        obu_bytes_read = obu_bytes_read.wrapping_add(obu_payload_size as usize);
        let mut coded_obu_size: usize = 0;
        if aom_uleb_encode(
            obu_size,
            length_of_obu_size,
            buff_ptr,
            &raw mut coded_obu_size,
        ) != 0
            || coded_obu_size != length_of_obu_size
        {
            return AOM_CODEC_ERROR as i32;
        }
        memcpy(
            buff_ptr.offset(length_of_obu_size as isize) as *mut core::ffi::c_void,
            saved_obu_header.as_mut_ptr() as *const core::ffi::c_void,
            obu_header_size as usize,
        );
        remaining_size = remaining_size.wrapping_sub(obu_bytes_read);
        buff_ptr = buff_ptr.offset(length_of_obu_size.wrapping_add(obu_size as usize) as isize);
        output_size = output_size.wrapping_add(length_of_obu_size.wrapping_add(obu_size as usize));
    }
    *frame_size = output_size;
    return AOM_CODEC_OK as i32;
}
unsafe extern "C-unwind" fn rtc_set_updates_ref_frame_config(
    ext_refresh_frame_flags: *mut ExtRefreshFrameFlagsInfo,
    rtc_ref: *mut RTC_REF,
) {
    (*ext_refresh_frame_flags).update_pending = 1 != 0;
    (*ext_refresh_frame_flags).last_frame = (*rtc_ref).refresh[(*rtc_ref).ref_idx[0] as usize] != 0;
    (*ext_refresh_frame_flags).golden_frame =
        (*rtc_ref).refresh[(*rtc_ref).ref_idx[3] as usize] != 0;
    (*ext_refresh_frame_flags).bwd_ref_frame =
        (*rtc_ref).refresh[(*rtc_ref).ref_idx[4] as usize] != 0;
    (*ext_refresh_frame_flags).alt2_ref_frame =
        (*rtc_ref).refresh[(*rtc_ref).ref_idx[5] as usize] != 0;
    (*ext_refresh_frame_flags).alt_ref_frame =
        (*rtc_ref).refresh[(*rtc_ref).ref_idx[6] as usize] != 0;
    (*rtc_ref).non_reference_frame = 1;
    let mut i: i32 = 0;
    while i < REF_FRAMES as i32 {
        if (*rtc_ref).refresh[i as usize] == 1 {
            (*rtc_ref).non_reference_frame = 0;
            break;
        } else {
            i += 1;
        }
    }
}
unsafe extern "C-unwind" fn rtc_set_references_external_ref_frame_config(
    cpi: *mut AV1_COMP,
) -> i32 {
    let mut ref_0: i32 = AOM_REFFRAME_ALL as i32;
    let mut i: i32 = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        if (*(*cpi).ppi).rtc_ref.reference[i as usize] == 0 {
            ref_0 ^= 1 << i;
        }
        i += 1;
    }
    return ref_0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_apply_encoding_flags"
)]
pub unsafe extern "C-unwind" fn av1_apply_encoding_flags(
    cpi: *mut AV1_COMP,
    flags: aom_enc_frame_flags_t,
) {
    let ext_flags: *mut ExternalFlags = &raw mut (*cpi).ext_flags;
    let ext_refresh_frame_flags: *mut ExtRefreshFrameFlagsInfo =
        &raw mut (*ext_flags).refresh_frame;
    (*ext_flags).ref_frame_flags = AOM_REFFRAME_ALL as i32;
    if flags
        & (AOM_EFLAG_NO_REF_LAST
            | AOM_EFLAG_NO_REF_LAST2
            | AOM_EFLAG_NO_REF_LAST3
            | AOM_EFLAG_NO_REF_GF
            | AOM_EFLAG_NO_REF_ARF
            | AOM_EFLAG_NO_REF_BWD
            | AOM_EFLAG_NO_REF_ARF2) as aom_enc_frame_flags_t
        != 0
    {
        let mut ref_0: i32 = AOM_REFFRAME_ALL as i32;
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
        av1_use_as_reference(&raw mut (*ext_flags).ref_frame_flags, ref_0);
    } else if (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0 {
        let ref_1: i32 = rtc_set_references_external_ref_frame_config(cpi);
        av1_use_as_reference(&raw mut (*ext_flags).ref_frame_flags, ref_1);
    }
    if flags
        & (AOM_EFLAG_NO_UPD_LAST | AOM_EFLAG_NO_UPD_GF | AOM_EFLAG_NO_UPD_ARF)
            as aom_enc_frame_flags_t
        != 0
    {
        let mut upd: i32 = AOM_REFFRAME_ALL as i32;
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
        (*ext_refresh_frame_flags).last_frame = upd & AOM_LAST_FLAG as i32 != 0;
        (*ext_refresh_frame_flags).golden_frame = upd & AOM_GOLD_FLAG as i32 != 0;
        (*ext_refresh_frame_flags).alt_ref_frame = upd & AOM_ALT_FLAG as i32 != 0;
        (*ext_refresh_frame_flags).bwd_ref_frame = upd & AOM_BWD_FLAG as i32 != 0;
        (*ext_refresh_frame_flags).alt2_ref_frame = upd & AOM_ALT2_FLAG as i32 != 0;
        (*ext_refresh_frame_flags).update_pending = 1 != 0;
    } else if (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0 {
        rtc_set_updates_ref_frame_config(ext_refresh_frame_flags, &raw mut (*(*cpi).ppi).rtc_ref);
    } else {
        (*ext_refresh_frame_flags).update_pending = 0 != 0;
    }
    (*ext_flags).use_ref_frame_mvs = (*cpi).oxcf.tool_cfg.enable_ref_frame_mvs as i32
        & (flags & AOM_EFLAG_NO_REF_FRAME_MVS as aom_enc_frame_flags_t
            == 0 as aom_enc_frame_flags_t) as i32
        != 0;
    (*ext_flags).use_error_resilient = (*cpi).oxcf.tool_cfg.error_resilient_mode as i32
        | (flags & AOM_EFLAG_ERROR_RESILIENT as aom_enc_frame_flags_t != 0 as aom_enc_frame_flags_t)
            as i32
        != 0;
    (*ext_flags).use_s_frame = (*cpi).oxcf.kf_cfg.enable_sframe as i32
        | (flags & AOM_EFLAG_SET_S_FRAME as aom_enc_frame_flags_t != 0 as aom_enc_frame_flags_t)
            as i32
        != 0;
    (*ext_flags).use_primary_ref_none = flags
        & AOM_EFLAG_SET_PRIMARY_REF_NONE as aom_enc_frame_flags_t
        != 0 as aom_enc_frame_flags_t;
    if flags & AOM_EFLAG_NO_UPD_ENTROPY as aom_enc_frame_flags_t != 0 {
        update_entropy(
            &raw mut (*ext_flags).refresh_frame_context,
            &raw mut (*ext_flags).refresh_frame_context_pending,
            0 != 0,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_global_headers"
)]
pub unsafe extern "C-unwind" fn av1_get_global_headers(
    ppi: *mut AV1_PRIMARY,
) -> *mut aom_fixed_buf_t {
    if ppi.is_null() {
        return 0 as *mut aom_fixed_buf_t;
    }
    let mut header_buf: [u8; 512] = [
        0 as u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0,
    ];
    let sequence_header_size: u32 = av1_write_sequence_header_obu(
        &raw mut (*ppi).seq_params,
        &raw mut *header_buf.as_mut_ptr().offset(0),
        ::core::mem::size_of::<[u8; 512]>() as usize,
    ) as u32;
    if cfg!(debug_assertions) as i32 != 0
        && !(sequence_header_size as usize <= ::core::mem::size_of::<[u8; 512]>() as usize)
    {
        crate::platform::ferrisma_assert_fail(
            b"sequence_header_size <= sizeof(header_buf)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            6081 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_get_global_headers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if sequence_header_size == 0 as u32 {
        return 0 as *mut aom_fixed_buf_t;
    }
    let obu_header_size: usize = 1 as usize;
    let size_field_size: usize = aom_uleb_size_in_bytes(sequence_header_size as u64) as usize;
    let payload_offset: usize = obu_header_size.wrapping_add(size_field_size);
    if payload_offset.wrapping_add(sequence_header_size as usize)
        > ::core::mem::size_of::<[u8; 512]>() as usize
    {
        return 0 as *mut aom_fixed_buf_t;
    }
    memmove(
        &raw mut *header_buf.as_mut_ptr().offset(payload_offset as isize) as *mut u8
            as *mut core::ffi::c_void,
        &raw mut *header_buf.as_mut_ptr().offset(0) as *mut u8 as *const core::ffi::c_void,
        sequence_header_size as usize,
    );
    if av1_write_obu_header(
        &raw mut (*ppi).level_params,
        &raw mut (*(*ppi).cpi).frame_header_count,
        OBU_SEQUENCE_HEADER,
        (*ppi).seq_params.has_nonzero_operating_point_idc,
        0 != 0,
        0,
        &raw mut *header_buf.as_mut_ptr().offset(0),
    ) as usize
        != obu_header_size
    {
        return 0 as *mut aom_fixed_buf_t;
    }
    let mut coded_size_field_size: usize = 0 as usize;
    if aom_uleb_encode(
        sequence_header_size as u64,
        size_field_size,
        &raw mut *header_buf.as_mut_ptr().offset(obu_header_size as isize),
        &raw mut coded_size_field_size,
    ) != 0
    {
        return 0 as *mut aom_fixed_buf_t;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(coded_size_field_size == size_field_size) {
        crate::platform::ferrisma_assert_fail(
            b"coded_size_field_size == size_field_size\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.c\0" as *const u8 as *const core::ffi::c_char,
            6105 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_get_global_headers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let global_headers: *mut aom_fixed_buf_t =
        malloc(::core::mem::size_of::<aom_fixed_buf_t>() as usize) as *mut aom_fixed_buf_t;
    if global_headers.is_null() {
        return 0 as *mut aom_fixed_buf_t;
    }
    let global_header_buf_size: usize = obu_header_size
        .wrapping_add(size_field_size)
        .wrapping_add(sequence_header_size as usize);
    (*global_headers).buf = malloc(global_header_buf_size);
    if ((*global_headers).buf).is_null() {
        free(global_headers as *mut core::ffi::c_void);
        return 0 as *mut aom_fixed_buf_t;
    }
    memcpy(
        (*global_headers).buf,
        &raw mut *header_buf.as_mut_ptr().offset(0) as *mut u8 as *const core::ffi::c_void,
        global_header_buf_size,
    );
    (*global_headers).sz = global_header_buf_size;
    return global_headers;
}
