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

// Ported from upstream/aom/av1/common/resize.c.

use core::mem::MaybeUninit;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_convolve::aom_scaled_2d_c;
use crate::aom_dsp::aom_dsp_common::{clamp, clip_pixel, clip_pixel_highbd};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::generic::yv12config::{
    aom_alloc_frame_buffer, aom_copy_metadata_to_frame_buffer, aom_free_frame_buffer,
    aom_realloc_frame_buffer,
};
use crate::aom_scale::generic::yv12extend::{aom_extend_frame_borders_c, aom_yv12_copy_frame_c};
use crate::av1::common::av1_common_int::{av1_num_planes, lock_buffer_pool, unlock_buffer_pool};
use crate::av1::common::convolve::{av1_convolve_horiz_rs_c, av1_highbd_convolve_horiz_rs_c};
use crate::av1::common::filter::av1_interp_filter_params_list;
use crate::av1::common::tile_common::av1_tile_set_col;
use crate::platform::c_assert;
use crate::types::*;

static av1_down2_symeven_half_filter: [i16; 4] = [56, 12, -3, -1];
static av1_down2_symodd_half_filter: [i16; 4] = [64, 35, 0, -3];

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_superres_scaled(cm: *const AV1_COMMON) -> i32 {
    i32::from((*cm).width != (*cm).superres_upscaled_width)
}

#[inline]
pub(crate) extern "C-unwind" fn av1_has_optimized_scaler(
    src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
) -> bool {
    dst_width * 4 >= src_width
        && dst_height * 4 >= src_height
        && (dst_width <= src_width * 16 && dst_height <= src_height * 16)
        && 16 * dst_width % src_width == 0
        && 16 * src_width % dst_width == 0
        && 16 * dst_height % src_height == 0
        && 16 * src_height % dst_height == 0
}
static filteredinterp_filters500: [InterpKernel; 64] = [
    [-3, 0, 35, 64, 35, 0, -3, 0],
    [-3, 0, 34, 64, 36, 0, -3, 0],
    [-3, -1, 34, 64, 36, 1, -3, 0],
    [-3, -1, 33, 64, 37, 1, -3, 0],
    [-3, -1, 32, 64, 38, 1, -3, 0],
    [-3, -1, 31, 64, 39, 1, -3, 0],
    [-3, -1, 31, 63, 39, 2, -3, 0],
    [-2, -2, 30, 63, 40, 2, -3, 0],
    [-2, -2, 29, 63, 41, 2, -3, 0],
    [-2, -2, 29, 63, 41, 3, -4, 0],
    [-2, -2, 28, 63, 42, 3, -4, 0],
    [-2, -2, 27, 63, 43, 3, -4, 0],
    [-2, -3, 27, 63, 43, 4, -4, 0],
    [-2, -3, 26, 62, 44, 5, -4, 0],
    [-2, -3, 25, 62, 45, 5, -4, 0],
    [-2, -3, 25, 62, 45, 5, -4, 0],
    [-2, -3, 24, 62, 46, 5, -4, 0],
    [-2, -3, 23, 61, 47, 6, -4, 0],
    [-2, -3, 23, 61, 47, 6, -4, 0],
    [-2, -3, 22, 61, 48, 7, -4, -1],
    [-2, -3, 21, 60, 49, 7, -4, 0],
    [-1, -4, 20, 60, 49, 8, -4, 0],
    [-1, -4, 20, 60, 50, 8, -4, -1],
    [-1, -4, 19, 59, 51, 9, -4, -1],
    [-1, -4, 19, 59, 51, 9, -4, -1],
    [-1, -4, 18, 58, 52, 10, -4, -1],
    [-1, -4, 17, 58, 52, 11, -4, -1],
    [-1, -4, 16, 58, 53, 11, -4, -1],
    [-1, -4, 16, 57, 53, 12, -4, -1],
    [-1, -4, 15, 57, 54, 12, -4, -1],
    [-1, -4, 15, 56, 54, 13, -4, -1],
    [-1, -4, 14, 56, 55, 13, -4, -1],
    [-1, -4, 14, 55, 55, 14, -4, -1],
    [-1, -4, 13, 55, 56, 14, -4, -1],
    [-1, -4, 13, 54, 56, 15, -4, -1],
    [-1, -4, 12, 54, 57, 15, -4, -1],
    [-1, -4, 12, 53, 57, 16, -4, -1],
    [-1, -4, 11, 53, 58, 16, -4, -1],
    [-1, -4, 11, 52, 58, 17, -4, -1],
    [-1, -4, 10, 52, 58, 18, -4, -1],
    [-1, -4, 9, 51, 59, 19, -4, -1],
    [-1, -4, 9, 51, 59, 19, -4, -1],
    [-1, -4, 8, 50, 60, 20, -4, -1],
    [0, -4, 8, 49, 60, 20, -4, -1],
    [0, -4, 7, 49, 60, 21, -3, -2],
    [-1, -4, 7, 48, 61, 22, -3, -2],
    [0, -4, 6, 47, 61, 23, -3, -2],
    [0, -4, 6, 47, 61, 23, -3, -2],
    [0, -4, 5, 46, 62, 24, -3, -2],
    [0, -4, 5, 45, 62, 25, -3, -2],
    [0, -4, 5, 45, 62, 25, -3, -2],
    [0, -4, 5, 44, 62, 26, -3, -2],
    [0, -4, 4, 43, 63, 27, -3, -2],
    [0, -4, 3, 43, 63, 27, -2, -2],
    [0, -4, 3, 42, 63, 28, -2, -2],
    [0, -4, 3, 41, 63, 29, -2, -2],
    [0, -3, 2, 41, 63, 29, -2, -2],
    [0, -3, 2, 40, 63, 30, -2, -2],
    [0, -3, 2, 39, 63, 31, -1, -3],
    [0, -3, 1, 39, 64, 31, -1, -3],
    [0, -3, 1, 38, 64, 32, -1, -3],
    [0, -3, 1, 37, 64, 33, -1, -3],
    [0, -3, 1, 36, 64, 34, -1, -3],
    [0, -3, 0, 36, 64, 34, 0, -3],
];
static filteredinterp_filters625: [InterpKernel; 64] = [
    [-1, -8, 33, 80, 33, -8, -1, 0],
    [-1, -8, 31, 80, 34, -8, -1, 1],
    [-1, -8, 30, 80, 35, -8, -1, 1],
    [-1, -8, 29, 80, 36, -7, -2, 1],
    [-1, -8, 28, 80, 37, -7, -2, 1],
    [-1, -8, 27, 80, 38, -7, -2, 1],
    [0, -8, 26, 79, 39, -7, -2, 1],
    [0, -8, 25, 79, 40, -7, -2, 1],
    [0, -8, 24, 79, 41, -7, -2, 1],
    [0, -8, 23, 78, 42, -6, -2, 1],
    [0, -8, 22, 78, 43, -6, -2, 1],
    [0, -8, 21, 78, 44, -6, -2, 1],
    [0, -8, 20, 78, 45, -5, -3, 1],
    [0, -8, 19, 77, 47, -5, -3, 1],
    [0, -8, 18, 77, 48, -5, -3, 1],
    [0, -8, 17, 77, 49, -5, -3, 1],
    [0, -8, 16, 76, 50, -4, -3, 1],
    [0, -8, 15, 76, 51, -4, -3, 1],
    [0, -8, 15, 75, 52, -3, -4, 1],
    [0, -7, 14, 74, 53, -3, -4, 1],
    [0, -7, 13, 74, 54, -3, -4, 1],
    [0, -7, 12, 73, 55, -2, -4, 1],
    [0, -7, 11, 73, 56, -2, -4, 1],
    [0, -7, 10, 72, 57, -1, -4, 1],
    [1, -7, 10, 71, 58, -1, -5, 1],
    [0, -7, 9, 71, 59, 0, -5, 1],
    [1, -7, 8, 70, 60, 0, -5, 1],
    [1, -7, 7, 69, 61, 1, -5, 1],
    [1, -6, 6, 68, 62, 1, -5, 1],
    [0, -6, 6, 68, 62, 2, -5, 1],
    [1, -6, 5, 67, 63, 2, -5, 1],
    [1, -6, 5, 66, 64, 3, -6, 1],
    [1, -6, 4, 65, 65, 4, -6, 1],
    [1, -6, 3, 64, 66, 5, -6, 1],
    [1, -5, 2, 63, 67, 5, -6, 1],
    [1, -5, 2, 62, 68, 6, -6, 0],
    [1, -5, 1, 62, 68, 6, -6, 1],
    [1, -5, 1, 61, 69, 7, -7, 1],
    [1, -5, 0, 60, 70, 8, -7, 1],
    [1, -5, 0, 59, 71, 9, -7, 0],
    [1, -5, -1, 58, 71, 10, -7, 1],
    [1, -4, -1, 57, 72, 10, -7, 0],
    [1, -4, -2, 56, 73, 11, -7, 0],
    [1, -4, -2, 55, 73, 12, -7, 0],
    [1, -4, -3, 54, 74, 13, -7, 0],
    [1, -4, -3, 53, 74, 14, -7, 0],
    [1, -4, -3, 52, 75, 15, -8, 0],
    [1, -3, -4, 51, 76, 15, -8, 0],
    [1, -3, -4, 50, 76, 16, -8, 0],
    [1, -3, -5, 49, 77, 17, -8, 0],
    [1, -3, -5, 48, 77, 18, -8, 0],
    [1, -3, -5, 47, 77, 19, -8, 0],
    [1, -3, -5, 45, 78, 20, -8, 0],
    [1, -2, -6, 44, 78, 21, -8, 0],
    [1, -2, -6, 43, 78, 22, -8, 0],
    [1, -2, -6, 42, 78, 23, -8, 0],
    [1, -2, -7, 41, 79, 24, -8, 0],
    [1, -2, -7, 40, 79, 25, -8, 0],
    [1, -2, -7, 39, 79, 26, -8, 0],
    [1, -2, -7, 38, 80, 27, -8, -1],
    [1, -2, -7, 37, 80, 28, -8, -1],
    [1, -2, -7, 36, 80, 29, -8, -1],
    [1, -1, -8, 35, 80, 30, -8, -1],
    [1, -1, -8, 34, 80, 31, -8, -1],
];
static filteredinterp_filters750: [InterpKernel; 64] = [
    [2, -11, 25, 96, 25, -11, 2, 0],
    [2, -11, 24, 96, 26, -11, 2, 0],
    [2, -11, 22, 96, 28, -11, 2, 0],
    [2, -10, 21, 96, 29, -12, 2, 0],
    [2, -10, 19, 96, 31, -12, 2, 0],
    [2, -10, 18, 95, 32, -11, 2, 0],
    [2, -10, 17, 95, 34, -12, 2, 0],
    [2, -9, 15, 95, 35, -12, 2, 0],
    [2, -9, 14, 94, 37, -12, 2, 0],
    [2, -9, 13, 94, 38, -12, 2, 0],
    [2, -8, 12, 93, 40, -12, 1, 0],
    [2, -8, 11, 93, 41, -12, 1, 0],
    [2, -8, 9, 92, 43, -12, 1, 1],
    [2, -8, 8, 92, 44, -12, 1, 1],
    [2, -7, 7, 91, 46, -12, 1, 0],
    [2, -7, 6, 90, 47, -12, 1, 1],
    [2, -7, 5, 90, 49, -12, 1, 0],
    [2, -6, 4, 89, 50, -12, 1, 0],
    [2, -6, 3, 88, 52, -12, 0, 1],
    [2, -6, 2, 87, 54, -12, 0, 1],
    [2, -5, 1, 86, 55, -12, 0, 1],
    [2, -5, 0, 85, 57, -12, 0, 1],
    [2, -5, -1, 84, 58, -11, 0, 1],
    [2, -5, -2, 83, 60, -11, 0, 1],
    [2, -4, -2, 82, 61, -11, -1, 1],
    [1, -4, -3, 81, 63, -10, -1, 1],
    [2, -4, -4, 80, 64, -10, -1, 1],
    [1, -4, -4, 79, 66, -10, -1, 1],
    [1, -3, -5, 77, 67, -9, -1, 1],
    [1, -3, -6, 76, 69, -9, -1, 1],
    [1, -3, -6, 75, 70, -8, -2, 1],
    [1, -2, -7, 74, 71, -8, -2, 1],
    [1, -2, -7, 72, 72, -7, -2, 1],
    [1, -2, -8, 71, 74, -7, -2, 1],
    [1, -2, -8, 70, 75, -6, -3, 1],
    [1, -1, -9, 69, 76, -6, -3, 1],
    [1, -1, -9, 67, 77, -5, -3, 1],
    [1, -1, -10, 66, 79, -4, -4, 1],
    [1, -1, -10, 64, 80, -4, -4, 2],
    [1, -1, -10, 63, 81, -3, -4, 1],
    [1, -1, -11, 61, 82, -2, -4, 2],
    [1, 0, -11, 60, 83, -2, -5, 2],
    [1, 0, -11, 58, 84, -1, -5, 2],
    [1, 0, -12, 57, 85, 0, -5, 2],
    [1, 0, -12, 55, 86, 1, -5, 2],
    [1, 0, -12, 54, 87, 2, -6, 2],
    [1, 0, -12, 52, 88, 3, -6, 2],
    [0, 1, -12, 50, 89, 4, -6, 2],
    [0, 1, -12, 49, 90, 5, -7, 2],
    [1, 1, -12, 47, 90, 6, -7, 2],
    [0, 1, -12, 46, 91, 7, -7, 2],
    [1, 1, -12, 44, 92, 8, -8, 2],
    [1, 1, -12, 43, 92, 9, -8, 2],
    [0, 1, -12, 41, 93, 11, -8, 2],
    [0, 1, -12, 40, 93, 12, -8, 2],
    [0, 2, -12, 38, 94, 13, -9, 2],
    [0, 2, -12, 37, 94, 14, -9, 2],
    [0, 2, -12, 35, 95, 15, -9, 2],
    [0, 2, -12, 34, 95, 17, -10, 2],
    [0, 2, -11, 32, 95, 18, -10, 2],
    [0, 2, -12, 31, 96, 19, -10, 2],
    [0, 2, -12, 29, 96, 21, -10, 2],
    [0, 2, -11, 28, 96, 22, -11, 2],
    [0, 2, -11, 26, 96, 24, -11, 2],
];
static filteredinterp_filters875: [InterpKernel; 64] = [
    [3, -8, 13, 112, 13, -8, 3, 0],
    [2, -7, 12, 112, 15, -8, 3, -1],
    [3, -7, 10, 112, 17, -9, 3, -1],
    [2, -6, 8, 112, 19, -9, 3, -1],
    [2, -6, 7, 112, 21, -10, 3, -1],
    [2, -5, 6, 111, 22, -10, 3, -1],
    [2, -5, 4, 111, 24, -10, 3, -1],
    [2, -4, 3, 110, 26, -11, 3, -1],
    [2, -4, 1, 110, 28, -11, 3, -1],
    [2, -4, 0, 109, 30, -12, 4, -1],
    [1, -3, -1, 108, 32, -12, 4, -1],
    [1, -3, -2, 108, 34, -13, 4, -1],
    [1, -2, -4, 107, 36, -13, 4, -1],
    [1, -2, -5, 106, 38, -13, 4, -1],
    [1, -1, -6, 105, 40, -14, 4, -1],
    [1, -1, -7, 104, 42, -14, 4, -1],
    [1, -1, -7, 103, 44, -15, 4, -1],
    [1, 0, -8, 101, 46, -15, 4, -1],
    [1, 0, -9, 100, 48, -15, 4, -1],
    [1, 0, -10, 99, 50, -15, 4, -1],
    [1, 1, -11, 97, 53, -16, 4, -1],
    [0, 1, -11, 96, 55, -16, 4, -1],
    [0, 1, -12, 95, 57, -16, 4, -1],
    [0, 2, -13, 93, 59, -16, 4, -1],
    [0, 2, -13, 91, 61, -16, 4, -1],
    [0, 2, -14, 90, 63, -16, 4, -1],
    [0, 2, -14, 88, 65, -16, 4, -1],
    [0, 2, -15, 86, 67, -16, 4, 0],
    [0, 3, -15, 84, 69, -17, 4, 0],
    [0, 3, -16, 83, 71, -17, 4, 0],
    [0, 3, -16, 81, 73, -16, 3, 0],
    [0, 3, -16, 79, 75, -16, 3, 0],
    [0, 3, -16, 77, 77, -16, 3, 0],
    [0, 3, -16, 75, 79, -16, 3, 0],
    [0, 3, -16, 73, 81, -16, 3, 0],
    [0, 4, -17, 71, 83, -16, 3, 0],
    [0, 4, -17, 69, 84, -15, 3, 0],
    [0, 4, -16, 67, 86, -15, 2, 0],
    [-1, 4, -16, 65, 88, -14, 2, 0],
    [-1, 4, -16, 63, 90, -14, 2, 0],
    [-1, 4, -16, 61, 91, -13, 2, 0],
    [-1, 4, -16, 59, 93, -13, 2, 0],
    [-1, 4, -16, 57, 95, -12, 1, 0],
    [-1, 4, -16, 55, 96, -11, 1, 0],
    [-1, 4, -16, 53, 97, -11, 1, 1],
    [-1, 4, -15, 50, 99, -10, 0, 1],
    [-1, 4, -15, 48, 100, -9, 0, 1],
    [-1, 4, -15, 46, 101, -8, 0, 1],
    [-1, 4, -15, 44, 103, -7, -1, 1],
    [-1, 4, -14, 42, 104, -7, -1, 1],
    [-1, 4, -14, 40, 105, -6, -1, 1],
    [-1, 4, -13, 38, 106, -5, -2, 1],
    [-1, 4, -13, 36, 107, -4, -2, 1],
    [-1, 4, -13, 34, 108, -2, -3, 1],
    [-1, 4, -12, 32, 108, -1, -3, 1],
    [-1, 4, -12, 30, 109, 0, -4, 2],
    [-1, 3, -11, 28, 110, 1, -4, 2],
    [-1, 3, -11, 26, 110, 3, -4, 2],
    [-1, 3, -10, 24, 111, 4, -5, 2],
    [-1, 3, -10, 22, 111, 6, -5, 2],
    [-1, 3, -10, 21, 112, 7, -6, 2],
    [-1, 3, -9, 19, 112, 8, -6, 2],
    [-1, 3, -9, 17, 112, 10, -7, 3],
    [-1, 3, -8, 15, 112, 12, -7, 2],
];
pub static av1_resize_filter_normative: [[i16; 8]; 64] = [
    [0, 0, 0, 128, 0, 0, 0, 0],
    [0, 0, -1, 128, 2, -1, 0, 0],
    [0, 1, -3, 127, 4, -2, 1, 0],
    [0, 1, -4, 127, 6, -3, 1, 0],
    [0, 2, -6, 126, 8, -3, 1, 0],
    [0, 2, -7, 125, 11, -4, 1, 0],
    [-1, 2, -8, 125, 13, -5, 2, 0],
    [-1, 3, -9, 124, 15, -6, 2, 0],
    [-1, 3, -10, 123, 18, -6, 2, -1],
    [-1, 3, -11, 122, 20, -7, 3, -1],
    [-1, 4, -12, 121, 22, -8, 3, -1],
    [-1, 4, -13, 120, 25, -9, 3, -1],
    [-1, 4, -14, 118, 28, -9, 3, -1],
    [-1, 4, -15, 117, 30, -10, 4, -1],
    [-1, 5, -16, 116, 32, -11, 4, -1],
    [-1, 5, -16, 114, 35, -12, 4, -1],
    [-1, 5, -17, 112, 38, -12, 4, -1],
    [-1, 5, -18, 111, 40, -13, 5, -1],
    [-1, 5, -18, 109, 43, -14, 5, -1],
    [-1, 6, -19, 107, 45, -14, 5, -1],
    [-1, 6, -19, 105, 48, -15, 5, -1],
    [-1, 6, -19, 103, 51, -16, 5, -1],
    [-1, 6, -20, 101, 53, -16, 6, -1],
    [-1, 6, -20, 99, 56, -17, 6, -1],
    [-1, 6, -20, 97, 58, -17, 6, -1],
    [-1, 6, -20, 95, 61, -18, 6, -1],
    [-2, 7, -20, 93, 64, -18, 6, -2],
    [-2, 7, -20, 91, 66, -19, 6, -1],
    [-2, 7, -20, 88, 69, -19, 6, -1],
    [-2, 7, -20, 86, 71, -19, 6, -1],
    [-2, 7, -20, 84, 74, -20, 7, -2],
    [-2, 7, -20, 81, 76, -20, 7, -1],
    [-2, 7, -20, 79, 79, -20, 7, -2],
    [-1, 7, -20, 76, 81, -20, 7, -2],
    [-2, 7, -20, 74, 84, -20, 7, -2],
    [-1, 6, -19, 71, 86, -20, 7, -2],
    [-1, 6, -19, 69, 88, -20, 7, -2],
    [-1, 6, -19, 66, 91, -20, 7, -2],
    [-2, 6, -18, 64, 93, -20, 7, -2],
    [-1, 6, -18, 61, 95, -20, 6, -1],
    [-1, 6, -17, 58, 97, -20, 6, -1],
    [-1, 6, -17, 56, 99, -20, 6, -1],
    [-1, 6, -16, 53, 101, -20, 6, -1],
    [-1, 5, -16, 51, 103, -19, 6, -1],
    [-1, 5, -15, 48, 105, -19, 6, -1],
    [-1, 5, -14, 45, 107, -19, 6, -1],
    [-1, 5, -14, 43, 109, -18, 5, -1],
    [-1, 5, -13, 40, 111, -18, 5, -1],
    [-1, 4, -12, 38, 112, -17, 5, -1],
    [-1, 4, -12, 35, 114, -16, 5, -1],
    [-1, 4, -11, 32, 116, -16, 5, -1],
    [-1, 4, -10, 30, 117, -15, 4, -1],
    [-1, 3, -9, 28, 118, -14, 4, -1],
    [-1, 3, -9, 25, 120, -13, 4, -1],
    [-1, 3, -8, 22, 121, -12, 4, -1],
    [-1, 3, -7, 20, 122, -11, 3, -1],
    [-1, 2, -6, 18, 123, -10, 3, -1],
    [0, 2, -6, 15, 124, -9, 3, -1],
    [0, 2, -5, 13, 125, -8, 2, -1],
    [0, 1, -4, 11, 125, -7, 2, 0],
    [0, 1, -3, 8, 126, -6, 2, 0],
    [0, 1, -3, 6, 127, -4, 1, 0],
    [0, 1, -2, 4, 127, -3, 1, 0],
    [0, 0, -1, 2, 128, -1, 0, 0],
];
trait ResizePixel: Copy + Default {
    fn to_i32(self) -> i32;
    fn clip(v: i32, bd: i32) -> Self;
    // SAFETY: caller guarantees `src`, `dst`, and `x_filters` satisfy the
    // corresponding lowbd/highbd horizontal resampling convolve contract.
    #[allow(clippy::too_many_arguments)]
    unsafe fn convolve_horiz_rs(
        src: *const Self,
        src_stride: i32,
        dst: *mut Self,
        dst_stride: i32,
        w: i32,
        h: i32,
        x_filters: *const i16,
        x0_qn: i32,
        x_step_qn: i32,
        bd: i32,
    );
}

impl ResizePixel for u8 {
    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn clip(v: i32, _bd: i32) -> Self {
        clip_pixel(v)
    }

    // SAFETY: forwards to `av1_convolve_horiz_rs_c` under the trait contract.
    #[inline]
    unsafe fn convolve_horiz_rs(
        src: *const Self,
        src_stride: i32,
        dst: *mut Self,
        dst_stride: i32,
        w: i32,
        h: i32,
        x_filters: *const i16,
        x0_qn: i32,
        x_step_qn: i32,
        _bd: i32,
    ) {
        av1_convolve_horiz_rs_c(
            src, src_stride, dst, dst_stride, w, h, x_filters, x0_qn, x_step_qn,
        );
    }
}

impl ResizePixel for u16 {
    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn clip(v: i32, bd: i32) -> Self {
        clip_pixel_highbd(v, bd)
    }

    // SAFETY: forwards to `av1_highbd_convolve_horiz_rs_c` under the trait contract.
    #[inline]
    unsafe fn convolve_horiz_rs(
        src: *const Self,
        src_stride: i32,
        dst: *mut Self,
        dst_stride: i32,
        w: i32,
        h: i32,
        x_filters: *const i16,
        x0_qn: i32,
        x_step_qn: i32,
        bd: i32,
    ) {
        av1_highbd_convolve_horiz_rs_c(
            src, src_stride, dst, dst_stride, w, h, x_filters, x0_qn, x_step_qn, bd,
        );
    }
}

#[inline]
fn try_alloc_vec<T: Copy + Default>(len: usize) -> Option<Vec<T>> {
    let mut v = Vec::new();
    v.try_reserve_exact(len).ok()?;
    v.resize(len, T::default());
    Some(v)
}

#[inline]
fn choose_interp_filter_table(in_length: i32, out_length: i32) -> &'static [InterpKernel; 64] {
    let out_length16 = out_length * 16;
    if out_length16 >= in_length * 16 {
        &av1_resize_filter_normative
    } else if out_length16 >= in_length * 13 {
        &filteredinterp_filters875
    } else if out_length16 >= in_length * 11 {
        &filteredinterp_filters750
    } else if out_length16 >= in_length * 9 {
        &filteredinterp_filters625
    } else {
        &filteredinterp_filters500
    }
}

#[inline]
fn interpolate_core_slice<T: ResizePixel>(
    input: &[T],
    output: &mut [T],
    interp_filters: &[InterpKernel; 64],
    bd: i32,
) {
    let in_length = input.len() as i32;
    let out_length = output.len() as i32;
    if in_length <= 0 || out_length <= 0 {
        return;
    }
    let delta = ((in_length as u32) << RS_SCALE_SUBPEL_BITS)
        .wrapping_add((out_length / 2) as u32)
        .wrapping_div(out_length as u32) as i32;
    let offset = if in_length > out_length {
        (((in_length - out_length) << (RS_SCALE_SUBPEL_BITS - 1)) + out_length / 2) / out_length
    } else {
        -(((out_length - in_length) << (RS_SCALE_SUBPEL_BITS - 1)) + out_length / 2) / out_length
    };
    let half_taps = SUBPEL_TAPS / 2;

    let mut x1 = 0i32;
    let mut y = offset + RS_SCALE_EXTRA_OFF;
    while x1 < out_length && (y >> RS_SCALE_SUBPEL_BITS) < half_taps - 1 {
        x1 += 1;
        y += delta;
    }
    let mut x2 = out_length - 1;
    y = delta * x2 + offset + RS_SCALE_EXTRA_OFF;
    while x2 >= 0 && (y >> RS_SCALE_SUBPEL_BITS) + half_taps >= in_length {
        x2 -= 1;
        y -= delta;
    }

    if x1 > x2 {
        y = offset + RS_SCALE_EXTRA_OFF;
        for dst in output.iter_mut() {
            let int_pel = y >> RS_SCALE_SUBPEL_BITS;
            let sub_pel = ((y >> RS_SCALE_EXTRA_BITS) & RS_SUBPEL_MASK) as usize;
            let filter = &interp_filters[sub_pel];
            let mut sum = 0i32;
            for (k, &f) in filter.iter().enumerate() {
                let pk = clamp(int_pel - half_taps + 1 + k as i32, 0, in_length - 1) as usize;
                sum += i32::from(f) * input[pk].to_i32();
            }
            *dst = T::clip((sum + (1 << 6)) >> 7, bd);
            y += delta;
        }
    } else {
        let x1_u = x1 as usize;
        let x2_end = (x2 + 1) as usize;
        y = offset + RS_SCALE_EXTRA_OFF;
        for dst in &mut output[..x1_u] {
            let int_pel = y >> RS_SCALE_SUBPEL_BITS;
            let sub_pel = ((y >> RS_SCALE_EXTRA_BITS) & RS_SUBPEL_MASK) as usize;
            let filter = &interp_filters[sub_pel];
            let mut sum = 0i32;
            for (k, &f) in filter.iter().enumerate() {
                let pk = (int_pel - half_taps + 1 + k as i32).max(0) as usize;
                sum += i32::from(f) * input[pk].to_i32();
            }
            *dst = T::clip((sum + (1 << 6)) >> 7, bd);
            y += delta;
        }
        for dst in &mut output[x1_u..x2_end] {
            let int_pel = y >> RS_SCALE_SUBPEL_BITS;
            let sub_pel = ((y >> RS_SCALE_EXTRA_BITS) & RS_SUBPEL_MASK) as usize;
            let filter = &interp_filters[sub_pel];
            let base = (int_pel - half_taps + 1) as usize;
            let win = &input[base..base + 8];
            let mut sum = 0i32;
            for (&px, &f) in win.iter().zip(filter.iter()) {
                sum += i32::from(f) * px.to_i32();
            }
            *dst = T::clip((sum + (1 << 6)) >> 7, bd);
            y += delta;
        }
        for dst in &mut output[x2_end..] {
            let int_pel = y >> RS_SCALE_SUBPEL_BITS;
            let sub_pel = ((y >> RS_SCALE_EXTRA_BITS) & RS_SUBPEL_MASK) as usize;
            let filter = &interp_filters[sub_pel];
            let mut sum = 0i32;
            for (k, &f) in filter.iter().enumerate() {
                let pk = (int_pel - half_taps + 1 + k as i32).min(in_length - 1) as usize;
                sum += i32::from(f) * input[pk].to_i32();
            }
            *dst = T::clip((sum + (1 << 6)) >> 7, bd);
            y += delta;
        }
    }
}

#[inline]
fn interpolate_slice<T: ResizePixel>(input: &[T], output: &mut [T], bd: i32) {
    let filters = choose_interp_filter_table(input.len() as i32, output.len() as i32);
    interpolate_core_slice(input, output, filters, bd);
}

pub extern "C-unwind" fn av1_get_upscale_convolve_step(in_length: i32, out_length: i32) -> i32 {
    ((in_length << RS_SCALE_SUBPEL_BITS) + out_length / 2) / out_length
}

#[inline]
fn get_upscale_convolve_x0(in_length: i32, out_length: i32, x_step_qn: i32) -> i32 {
    let err = out_length * x_step_qn - (in_length << RS_SCALE_SUBPEL_BITS);
    let x0 = (-((out_length - in_length) << (RS_SCALE_SUBPEL_BITS - 1)) + out_length / 2)
        / out_length
        + RS_SCALE_EXTRA_OFF
        - err / 2;
    (x0 as u32 & RS_SCALE_SUBPEL_MASK as u32) as i32
}

#[inline]
fn down2_symeven_slice<T: ResizePixel>(
    input: &[T],
    output: &mut [MaybeUninit<T>],
    start_offset: i32,
    bd: i32,
) {
    let filter = &av1_down2_symeven_half_filter;
    let length = input.len() as i32;
    if length <= start_offset {
        return;
    }
    let last = length - 1;
    let mut out_idx = 0usize;
    let mut i = start_offset;
    while i < length {
        let mut sum = 1 << (FILTER_BITS - 1);
        if i >= 3 && i + 4 < length {
            let iu = i as usize;
            for (j, &f) in filter.iter().enumerate() {
                sum += (input[iu - j].to_i32() + input[iu + 1 + j].to_i32()) * i32::from(f);
            }
        } else {
            for (j, &f) in filter.iter().enumerate() {
                let jj = j as i32;
                let a = input[(i - jj).max(0) as usize].to_i32();
                let b = input[(i + 1 + jj).min(last) as usize].to_i32();
                sum += (a + b) * i32::from(f);
            }
        }
        output[out_idx].write(T::clip(sum >> FILTER_BITS, bd));
        out_idx += 1;
        i += 2;
    }
}

// SAFETY: caller guarantees `input` points to `length` readable initialized
// `u8` samples, and when `length > start_offset`, `output` points to
// `(length - start_offset + 1) / 2` writable (possibly uninitialized) `u8`
// samples not aliasing `input`.
pub unsafe extern "C-unwind" fn down2_symeven(
    input: *const u8,
    length: i32,
    output: *mut u8,
    start_offset: i32,
) {
    if length <= start_offset || length <= 0 {
        return;
    }
    let in_slice = core::slice::from_raw_parts(input, length as usize);
    let out_len = ((length - start_offset + 1) / 2) as usize;
    let out_slice = core::slice::from_raw_parts_mut(output.cast::<MaybeUninit<u8>>(), out_len);
    down2_symeven_slice(in_slice, out_slice, start_offset, 8);
}

#[inline]
fn get_down2_length(mut length: i32, steps: i32) -> i32 {
    for _ in 0..steps {
        length = (length + 1) >> 1;
    }
    length
}

#[inline]
fn get_down2_steps(mut in_length: i32, out_length: i32) -> i32 {
    let mut steps = 0;
    loop {
        let proj_in_length = get_down2_length(in_length, 1);
        if proj_in_length < out_length {
            break;
        }
        steps += 1;
        in_length = proj_in_length;
        if in_length == 1 {
            break;
        }
    }
    steps
}

#[inline]
fn down2_init_slice<T: ResizePixel>(input: &[T], output: &mut [T], bd: i32) {
    // Write into initialized `output` via `MaybeUninit` wrapper.
    let mut tmp_idx = 0usize;
    let len = input.len() as i32;
    if len & 1 != 0 {
        let filter = &av1_down2_symodd_half_filter;
        let last = len - 1;
        let mut i = 0i32;
        while i < len {
            let mut sum =
                (1 << (FILTER_BITS - 1)) + input[i as usize].to_i32() * i32::from(filter[0]);
            if i >= 3 && i + 3 < len {
                let iu = i as usize;
                for j in 1..4 {
                    sum += (input[iu - j].to_i32() + input[iu + j].to_i32()) * i32::from(filter[j]);
                }
            } else {
                for j in 1..4 {
                    let jj = j as i32;
                    let a = input[(i - jj).max(0) as usize].to_i32();
                    let b = input[(i + jj).min(last) as usize].to_i32();
                    sum += (a + b) * i32::from(filter[j]);
                }
            }
            output[tmp_idx] = T::clip(sum >> FILTER_BITS, bd);
            tmp_idx += 1;
            i += 2;
        }
    } else {
        let filter = &av1_down2_symeven_half_filter;
        let last = len - 1;
        let mut i = 0i32;
        while i < len {
            let mut sum = 1 << (FILTER_BITS - 1);
            if i >= 3 && i + 4 < len {
                let iu = i as usize;
                for (j, &f) in filter.iter().enumerate() {
                    sum += (input[iu - j].to_i32() + input[iu + 1 + j].to_i32()) * i32::from(f);
                }
            } else {
                for (j, &f) in filter.iter().enumerate() {
                    let jj = j as i32;
                    let a = input[(i - jj).max(0) as usize].to_i32();
                    let b = input[(i + 1 + jj).min(last) as usize].to_i32();
                    sum += (a + b) * i32::from(f);
                }
            }
            output[tmp_idx] = T::clip(sum >> FILTER_BITS, bd);
            tmp_idx += 1;
            i += 2;
        }
    }
}

fn resize_multistep_slice<T: ResizePixel>(input: &[T], output: &mut [T], otmp: &mut [T], bd: i32) {
    let length = input.len() as i32;
    let olength = output.len() as i32;
    if length == olength {
        output.copy_from_slice(input);
        return;
    }
    let steps = get_down2_steps(length, olength);
    if steps > 0 {
        let split_at = get_down2_length(length, 1) as usize;
        let (otmp1, otmp2) = otmp.split_at_mut(split_at);
        let mut filteredlength = length;
        let mut last_in_otmp1 = true;
        for s in 0..steps {
            let proj_len = get_down2_length(filteredlength, 1);
            let fl = filteredlength as usize;
            let pl = proj_len as usize;
            let to_output = s == steps - 1 && proj_len == olength;
            if s == 0 {
                if to_output {
                    down2_init_slice(&input[..fl], &mut output[..pl], bd);
                } else {
                    down2_init_slice(&input[..fl], &mut otmp1[..pl], bd);
                    last_in_otmp1 = true;
                }
            } else if to_output {
                if last_in_otmp1 {
                    down2_init_slice(&otmp1[..fl], &mut output[..pl], bd);
                } else {
                    down2_init_slice(&otmp2[..fl], &mut output[..pl], bd);
                }
            } else if s & 1 != 0 {
                down2_init_slice(&otmp1[..fl], &mut otmp2[..pl], bd);
                last_in_otmp1 = false;
            } else {
                down2_init_slice(&otmp2[..fl], &mut otmp1[..pl], bd);
                last_in_otmp1 = true;
            }
            filteredlength = proj_len;
        }
        if filteredlength != olength {
            let fl = filteredlength as usize;
            let src_slice = if last_in_otmp1 {
                &otmp1[..fl]
            } else {
                &otmp2[..fl]
            };
            interpolate_slice(src_slice, output, bd);
        }
    } else {
        interpolate_slice(input, output, bd);
    }
}

// SAFETY: caller guarantees `intbuf` covers `height` readable rows of `width2`
// `u8` samples, and `output` covers `height2` writable (possibly uninitialized)
// rows of `width2` `u8` samples at `out_stride` (at columns `start_col..width2`)
// not aliasing `intbuf`.
pub unsafe extern "C-unwind" fn av1_resize_vert_dir_c(
    intbuf: *mut u8,
    output: *mut u8,
    out_stride: i32,
    height: i32,
    height2: i32,
    width2: i32,
    start_col: i32,
) -> bool {
    if height <= 0 || height2 <= 0 || start_col >= width2 {
        return true;
    }
    let h = height as usize;
    let h2 = height2 as usize;
    let w2 = width2 as usize;
    let out_cap = ((height + 1) / 2).max(height2) as usize;
    let Some(mut arrbuf) = try_alloc_vec::<u8>(h) else {
        return false;
    };
    let Some(mut arrbuf2) = try_alloc_vec::<u8>(out_cap) else {
        return false;
    };
    let int_slice = core::slice::from_raw_parts(intbuf, h * w2);
    let out_stride = out_stride as isize;
    for col in start_col as usize..w2 {
        for r in 0..h {
            arrbuf[r] = int_slice[r * w2 + col];
        }
        let dst_uninit = core::slice::from_raw_parts_mut(
            arrbuf2.as_mut_ptr().cast::<MaybeUninit<u8>>(),
            out_cap,
        );
        down2_symeven_slice(&arrbuf, dst_uninit, 0, 8);
        for r in 0..h2 {
            output
                .offset(r as isize * out_stride + col as isize)
                .write(arrbuf2[r]);
        }
    }
    true
}

// SAFETY: caller guarantees `input` covers `height` readable rows of
// `filtered_length` `u8` at `in_stride`, and `intbuf` covers `height` writable
// (possibly uninitialized) rows of `width2` (at least `(filtered_length+1)/2`)
// `u8` at stride `width2` not aliasing `input`.
pub unsafe extern "C-unwind" fn av1_resize_horz_dir_c(
    input: *const u8,
    in_stride: i32,
    intbuf: *mut u8,
    height: i32,
    filtered_length: i32,
    width2: i32,
) {
    if height <= 0 || filtered_length <= 0 {
        return;
    }
    let in_stride = in_stride as isize;
    let w2 = width2 as isize;
    let fl = filtered_length as usize;
    let out_len = ((filtered_length + 1) / 2) as usize;
    for i in 0..height as usize {
        let in_row = core::slice::from_raw_parts(input.offset(i as isize * in_stride), fl);
        let out_row = core::slice::from_raw_parts_mut(
            intbuf.offset(i as isize * w2).cast::<MaybeUninit<u8>>(),
            out_len,
        );
        down2_symeven_slice(in_row, out_row, 0, 8);
    }
}

// SAFETY: caller guarantees `input` covers `height x width` readable `u8` at
// `in_stride` and `output` covers `height2 x width2` writable `u8` at
// `out_stride` not aliasing `input`.
pub unsafe extern "C-unwind" fn av1_resize_plane_to_half(
    input: *const u8,
    height: i32,
    width: i32,
    in_stride: i32,
    output: *mut u8,
    height2: i32,
    width2: i32,
    out_stride: i32,
) -> bool {
    if height <= 0 || width <= 0 || height2 <= 0 || width2 <= 0 {
        return true;
    }
    let Some(mut intbuf) = try_alloc_vec::<u8>((width2 as usize) * (height as usize)) else {
        return false;
    };
    av1_resize_horz_dir_c(input, in_stride, intbuf.as_mut_ptr(), height, width, width2);
    av1_resize_vert_dir_c(
        intbuf.as_mut_ptr(),
        output,
        out_stride,
        height,
        height2,
        width2,
        0,
    )
}

pub extern "C-unwind" fn should_resize_by_half(
    height: i32,
    width: i32,
    height2: i32,
    width2: i32,
) -> bool {
    get_down2_length(width, 1) == width2 && get_down2_length(height, 1) == height2
}

// SAFETY: caller guarantees `input` is aligned for `T` and covers `height`
// readable rows of `width` `T` at `in_stride`, and `output` is aligned for `T`
// and covers `height2` writable (possibly uninitialized) rows of `width2` `T`
// at `out_stride` not aliasing `input`.
#[allow(clippy::too_many_arguments)]
unsafe fn resize_plane_raw<T: ResizePixel>(
    input: *const T,
    height: i32,
    width: i32,
    in_stride: i32,
    output: *mut T,
    height2: i32,
    width2: i32,
    out_stride: i32,
    bd: i32,
) -> bool {
    c_assert!(
        width > 0,
        c"width > 0",
        c"upstream/aom/av1/common/resize.c",
        592,
        c"av1_resize_plane"
    );
    c_assert!(
        height > 0,
        c"height > 0",
        c"upstream/aom/av1/common/resize.c",
        593,
        c"av1_resize_plane"
    );
    c_assert!(
        width2 > 0,
        c"width2 > 0",
        c"upstream/aom/av1/common/resize.c",
        594,
        c"av1_resize_plane"
    );
    c_assert!(
        height2 > 0,
        c"height2 > 0",
        c"upstream/aom/av1/common/resize.c",
        595,
        c"av1_resize_plane"
    );
    let h = height as usize;
    let w = width as usize;
    let h2 = height2 as usize;
    let w2 = width2 as usize;
    let tmp_len = w.max(h);
    let (Some(mut intbuf), Some(mut tmpbuf), Some(mut arrbuf), Some(mut arrbuf2)) = (
        try_alloc_vec::<T>(w2 * h),
        try_alloc_vec::<T>(tmp_len),
        try_alloc_vec::<T>(h),
        try_alloc_vec::<T>(h2),
    ) else {
        return false;
    };

    let in_stride = in_stride as isize;
    let out_stride = out_stride as isize;
    for i in 0..h {
        let in_row = core::slice::from_raw_parts(input.offset(i as isize * in_stride), w);
        resize_multistep_slice(in_row, &mut intbuf[i * w2..(i + 1) * w2], &mut tmpbuf, bd);
    }
    for col in 0..w2 {
        for r in 0..h {
            arrbuf[r] = intbuf[r * w2 + col];
        }
        resize_multistep_slice(&arrbuf, &mut arrbuf2, &mut tmpbuf, bd);
        for r in 0..h2 {
            output
                .offset(r as isize * out_stride + col as isize)
                .write(arrbuf2[r]);
        }
    }
    true
}

// SAFETY: caller guarantees `input` and `output` satisfy
// `resize_plane_raw::<u8>` preconditions.
pub unsafe extern "C-unwind" fn av1_resize_plane(
    input: *const u8,
    height: i32,
    width: i32,
    in_stride: i32,
    output: *mut u8,
    height2: i32,
    width2: i32,
    out_stride: i32,
) -> bool {
    resize_plane_raw::<u8>(
        input, height, width, in_stride, output, height2, width2, out_stride, 8,
    )
}

// SAFETY: caller guarantees `input` is aligned for `T` and covers `height`
// readable rows of `width` `T` at `in_stride` (plus `UPSCALE_NORMATIVE_TAPS/2 +
// 1` readable border columns on the left when `pad_left == 0` and on the right
// when `pad_right == 0`), and `output` is aligned for `T` and covers `height2`
// writable rows of `width2` `T` at `out_stride` not aliasing `input`.
#[allow(clippy::too_many_arguments)]
unsafe fn upscale_normative_rect_raw<T: ResizePixel>(
    input: *const T,
    height: i32,
    width: i32,
    in_stride: i32,
    output: *mut T,
    height2: i32,
    width2: i32,
    out_stride: i32,
    x_step_qn: i32,
    x0_qn: i32,
    pad_left: i32,
    pad_right: i32,
    bd: i32,
) -> bool {
    c_assert!(
        width > 0,
        c"width > 0",
        c"upstream/aom/av1/common/resize.c",
        618,
        c"upscale_normative_rect"
    );
    c_assert!(
        height > 0,
        c"height > 0",
        c"upstream/aom/av1/common/resize.c",
        619,
        c"upscale_normative_rect"
    );
    c_assert!(
        width2 > 0,
        c"width2 > 0",
        c"upstream/aom/av1/common/resize.c",
        620,
        c"upscale_normative_rect"
    );
    c_assert!(
        height2 > 0,
        c"height2 > 0",
        c"upstream/aom/av1/common/resize.c",
        621,
        c"upscale_normative_rect"
    );
    c_assert!(
        height2 == height,
        c"height2 == height",
        c"upstream/aom/av1/common/resize.c",
        622,
        c"upscale_normative_rect"
    );
    let filters = av1_resize_filter_normative.as_ptr().cast::<i16>();
    if pad_left == 0 && pad_right == 0 {
        T::convolve_horiz_rs(
            input.offset(-1),
            in_stride,
            output,
            out_stride,
            width2,
            height2,
            filters,
            x0_qn,
            x_step_qn,
            bd,
        );
        return true;
    }

    let border_cols = (UPSCALE_NORMATIVE_TAPS / 2 + 1) as usize;
    let w = width as usize;
    let Some(mut row_buf) = try_alloc_vec::<T>(w + 2 * border_cols) else {
        return false;
    };
    let in_stride = in_stride as isize;
    let out_stride = out_stride as isize;
    let border_isize = border_cols as isize;
    for y in 0..height as usize {
        let row_ptr = input.offset(y as isize * in_stride);
        let src_mid = core::slice::from_raw_parts(row_ptr, w);
        row_buf[border_cols..border_cols + w].copy_from_slice(src_mid);
        if pad_left != 0 {
            row_buf[..border_cols].fill(src_mid[0]);
        } else {
            let left = core::slice::from_raw_parts(row_ptr.offset(-border_isize), border_cols);
            row_buf[..border_cols].copy_from_slice(left);
        }
        if pad_right != 0 {
            row_buf[border_cols + w..].fill(src_mid[w - 1]);
        } else {
            let right = core::slice::from_raw_parts(row_ptr.add(w), border_cols);
            row_buf[border_cols + w..].copy_from_slice(right);
        }
        T::convolve_horiz_rs(
            row_buf.as_ptr().add(border_cols - 1),
            0,
            output.offset(y as isize * out_stride),
            out_stride as i32,
            width2,
            1,
            filters,
            x0_qn,
            x_step_qn,
            bd,
        );
    }
    true
}

// SAFETY: caller guarantees `src` and `dst` point to valid initialized
// `YV12_BUFFER_CONFIG` buffers with sufficient borders for `aom_scaled_2d_c`
// and `aom_extend_frame_borders_c`, and `filter` is `BILINEAR`,
// `EIGHTTAP_SMOOTH`, or `EIGHTTAP_REGULAR`.
pub unsafe extern "C-unwind" fn av1_resize_and_extend_frame_c(
    src: *const YV12_BUFFER_CONFIG,
    dst: *mut YV12_BUFFER_CONFIG,
    filter: InterpFilter,
    phase_scaler: i32,
    num_planes: i32,
) {
    c_assert!(
        filter as i32 == BILINEAR as i32
            || filter as i32 == EIGHTTAP_SMOOTH as i32
            || filter as i32 == EIGHTTAP_REGULAR as i32,
        c"filter == BILINEAR || filter == EIGHTTAP_SMOOTH || filter == EIGHTTAP_REGULAR",
        c"upstream/aom/av1/common/resize.c",
        1040,
        c"av1_resize_and_extend_frame_c"
    );
    let kernel = av1_interp_filter_params_list[filter as usize].filter_ptr as *const InterpKernel;
    let planes = num_planes.min(3);
    for i in 0..planes {
        let is_uv = usize::from(i > 0);
        let src_w = (*src).c2rust_unnamed_1.crop_widths[is_uv];
        let src_h = (*src).c2rust_unnamed_2.crop_heights[is_uv];
        let src_buffer = (*src).c2rust_unnamed_4.buffers[i as usize];
        let src_stride = (*src).c2rust_unnamed_3.strides[is_uv];
        let dst_w = (*dst).c2rust_unnamed_1.crop_widths[is_uv];
        let dst_h = (*dst).c2rust_unnamed_2.crop_heights[is_uv];
        let dst_buffer = (*dst).c2rust_unnamed_4.buffers[i as usize];
        let dst_stride = (*dst).c2rust_unnamed_3.strides[is_uv];
        let x_step = 16 * src_w / dst_w;
        let y_step = 16 * src_h / dst_h;
        let mut y = 0;
        while y < dst_h {
            let y_q4 = if src_h == dst_h {
                0
            } else {
                y * 16 * src_h / dst_h + phase_scaler
            };
            let work_h = 16.min(dst_h - y);
            let src_y_off = ((y * src_h / dst_h) as isize) * (src_stride as isize);
            let dst_y_off = (y as isize) * (dst_stride as isize);
            let mut x = 0;
            while x < dst_w {
                let x_q4 = if src_w == dst_w {
                    0
                } else {
                    x * 16 * src_w / dst_w + phase_scaler
                };
                let work_w = 16.min(dst_w - x);
                let src_ptr = src_buffer.offset(src_y_off + (x * src_w / dst_w) as isize);
                let dst_ptr = dst_buffer.offset(dst_y_off + x as isize);
                aom_scaled_2d_c(
                    src_ptr,
                    src_stride as isize,
                    dst_ptr,
                    dst_stride as isize,
                    kernel,
                    x_q4 & 0xf,
                    x_step,
                    y_q4 & 0xf,
                    y_step,
                    work_w,
                    work_h,
                );
                x += 16;
            }
            y += 16;
        }
    }
    aom_extend_frame_borders_c(dst as *mut yv12_buffer_config, num_planes);
}

// SAFETY: caller guarantees `src` and `dst` point to valid initialized
// `YV12_BUFFER_CONFIG` buffers matching bit depth `bd` and `num_planes`.
pub unsafe extern "C-unwind" fn av1_resize_and_extend_frame_nonnormative(
    src: *const YV12_BUFFER_CONFIG,
    dst: *mut YV12_BUFFER_CONFIG,
    bd: i32,
    num_planes: i32,
) -> bool {
    let planes = num_planes.min(3);
    let is_highbd = ((*src).flags & YV12_FLAG_HIGHBITDEPTH) != 0;
    for i in 0..planes {
        let is_uv = usize::from(i > 0);
        let src_h = (*src).c2rust_unnamed_2.crop_heights[is_uv];
        let src_w = (*src).c2rust_unnamed_1.crop_widths[is_uv];
        let src_stride = (*src).c2rust_unnamed_3.strides[is_uv];
        let src_buf = (*src).c2rust_unnamed_4.buffers[i as usize];
        let dst_h = (*dst).c2rust_unnamed_2.crop_heights[is_uv];
        let dst_w = (*dst).c2rust_unnamed_1.crop_widths[is_uv];
        let dst_stride = (*dst).c2rust_unnamed_3.strides[is_uv];
        let dst_buf = (*dst).c2rust_unnamed_4.buffers[i as usize];
        if is_highbd {
            let _ = resize_plane_raw::<u16>(
                CONVERT_TO_SHORTPTR(src_buf),
                src_h,
                src_w,
                src_stride,
                CONVERT_TO_SHORTPTR(dst_buf),
                dst_h,
                dst_w,
                dst_stride,
                bd,
            );
        } else if !resize_plane_raw::<u8>(
            src_buf, src_h, src_w, src_stride, dst_buf, dst_h, dst_w, dst_stride, 8,
        ) {
            return false;
        }
    }
    aom_extend_frame_borders_c(dst as *mut yv12_buffer_config, num_planes);
    true
}

// SAFETY: caller guarantees `cm` and `(*cm).seq_params` are valid, `src` covers
// `rows` readable downscaled rows for `plane` at `src_stride` (with
// `CONVERT_TO_BYTEPTR` encoding when high-bitdepth), and `dst` covers `rows`
// writable upscaled rows at `dst_stride` not aliasing `src`.
pub unsafe extern "C-unwind" fn av1_upscale_normative_rows(
    cm: *const AV1_COMMON,
    src: *const u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    plane: i32,
    rows: i32,
) {
    let seq_params = (*cm).seq_params;
    let is_uv = plane > 0;
    let ss_x = i32::from(is_uv && (*seq_params).subsampling_x != 0);
    let downscaled_plane_width = ((*cm).width + ((1 << ss_x) >> 1)) >> ss_x;
    let upscaled_plane_width = ((*cm).superres_upscaled_width + ((1 << ss_x) >> 1)) >> ss_x;
    let superres_denom = i32::from((*cm).superres_scale_denominator);
    let use_highbitdepth = (*seq_params).use_highbitdepth != 0;
    let bd = (*seq_params).bit_depth as i32;
    let tile_cols = (*(&raw const (*cm).tiles)).cols;

    let mut tile_col = TileInfo {
        mi_row_start: 0,
        mi_row_end: 0,
        mi_col_start: 0,
        mi_col_end: 0,
        tile_row: 0,
        tile_col: 0,
    };
    let x_step_qn = av1_get_upscale_convolve_step(downscaled_plane_width, upscaled_plane_width);
    let mut x0_qn =
        get_upscale_convolve_x0(downscaled_plane_width, upscaled_plane_width, x_step_qn);

    for j in 0..tile_cols {
        av1_tile_set_col(&raw mut tile_col, cm as *const AV1Common, j);
        let downscaled_x0 = tile_col.mi_col_start << (MI_SIZE_LOG2 - ss_x);
        let downscaled_x1 = tile_col.mi_col_end << (MI_SIZE_LOG2 - ss_x);
        let src_width = downscaled_x1 - downscaled_x0;
        let upscaled_x0 = downscaled_x0 * superres_denom / SCALE_NUMERATOR;
        let upscaled_x1 = if j == tile_cols - 1 {
            upscaled_plane_width
        } else {
            downscaled_x1 * superres_denom / SCALE_NUMERATOR
        };
        let dst_width = upscaled_x1 - upscaled_x0;
        let pad_left = i32::from(j == 0);
        let pad_right = i32::from(j == tile_cols - 1);

        let success = if use_highbitdepth {
            upscale_normative_rect_raw::<u16>(
                CONVERT_TO_SHORTPTR(src).offset(downscaled_x0 as isize),
                rows,
                src_width,
                src_stride,
                CONVERT_TO_SHORTPTR(dst).offset(upscaled_x0 as isize),
                rows,
                dst_width,
                dst_stride,
                x_step_qn,
                x0_qn,
                pad_left,
                pad_right,
                bd,
            )
        } else {
            upscale_normative_rect_raw::<u8>(
                src.offset(downscaled_x0 as isize),
                rows,
                src_width,
                src_stride,
                dst.offset(upscaled_x0 as isize),
                rows,
                dst_width,
                dst_stride,
                x_step_qn,
                x0_qn,
                pad_left,
                pad_right,
                8,
            )
        };
        if !success {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Error upscaling frame\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        x0_qn += dst_width * x_step_qn - (src_width << RS_SCALE_SUBPEL_BITS);
    }
}

// SAFETY: caller guarantees `cm`, `unscaled`, and `scaled` are valid pointers
// with `cm.error` initialized for error reporting.
pub unsafe extern "C-unwind" fn av1_realloc_and_scale_if_required(
    cm: *mut AV1_COMMON,
    unscaled: *mut YV12_BUFFER_CONFIG,
    scaled: *mut YV12_BUFFER_CONFIG,
    filter: InterpFilter,
    phase: i32,
    use_optimized_scaler: bool,
    for_psnr: bool,
    border_in_pixels: i32,
    alloc_pyramid: bool,
) -> *mut YV12_BUFFER_CONFIG {
    let scaled_width = if for_psnr {
        (*cm).superres_upscaled_width
    } else {
        (*cm).width
    };
    let scaled_height = if for_psnr {
        (*cm).superres_upscaled_height
    } else {
        (*cm).height
    };
    let unscaled_y_w = (*unscaled).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let unscaled_y_h = (*unscaled).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    if scaled_width == unscaled_y_w && scaled_height == unscaled_y_h {
        return unscaled;
    }

    let num_planes = av1_num_planes(cm);
    let seq_params = (*cm).seq_params;
    if aom_realloc_frame_buffer(
        scaled,
        scaled_width,
        scaled_height,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        i32::from((*seq_params).use_highbitdepth),
        border_in_pixels,
        (*cm).features.byte_alignment,
        core::ptr::null_mut(),
        None,
        core::ptr::null_mut(),
        alloc_pyramid,
        0,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate scaled buffer\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    let mut has_optimized_scaler =
        av1_has_optimized_scaler(unscaled_y_w, unscaled_y_h, scaled_width, scaled_height);
    if num_planes > 1 {
        has_optimized_scaler = has_optimized_scaler
            && av1_has_optimized_scaler(
                (*unscaled).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                (*unscaled).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                (*scaled).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                (*scaled).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
            );
    }
    if use_optimized_scaler
        && has_optimized_scaler
        && (*seq_params).bit_depth as u32 == AOM_BITS_8 as u32
    {
        av1_resize_and_extend_frame_c(unscaled, scaled, filter, phase, num_planes);
    } else if !av1_resize_and_extend_frame_nonnormative(
        unscaled,
        scaled,
        (*seq_params).bit_depth as i32,
        num_planes,
    ) {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate buffers during resize\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if !(*unscaled).metadata.is_null()
        && aom_copy_metadata_to_frame_buffer(scaled, (*unscaled).metadata) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to copy source metadata to scaled frame\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    scaled
}

#[inline]
fn calculate_scaled_size_value(dim: i32, denom: i32) -> i32 {
    if denom != SCALE_NUMERATOR {
        let min_dim = 16.min(dim);
        ((dim * SCALE_NUMERATOR + denom / 2) / denom).max(min_dim)
    } else {
        dim
    }
}

// SAFETY: caller guarantees `width` and `height` are valid writable `i32`
// pointers.
pub unsafe extern "C-unwind" fn av1_calculate_scaled_size(
    width: *mut i32,
    height: *mut i32,
    resize_denom: i32,
) {
    *width = calculate_scaled_size_value(*width, resize_denom);
    *height = calculate_scaled_size_value(*height, resize_denom);
}

// SAFETY: caller guarantees `width` is a valid writable `i32` pointer.
pub unsafe extern "C-unwind" fn av1_calculate_scaled_superres_size(
    width: *mut i32,
    _height: *mut i32,
    superres_denom: i32,
) {
    *width = calculate_scaled_size_value(*width, superres_denom);
}

#[inline]
fn copy_buffer_config_safe(src: &YV12_BUFFER_CONFIG, dst: &mut YV12_BUFFER_CONFIG) {
    dst.bit_depth = src.bit_depth;
    dst.color_primaries = src.color_primaries;
    dst.transfer_characteristics = src.transfer_characteristics;
    dst.matrix_coefficients = src.matrix_coefficients;
    dst.monochrome = src.monochrome;
    dst.chroma_sample_position = src.chroma_sample_position;
    dst.color_range = src.color_range;
}

#[inline]
fn zeroed_yv12_buffer() -> YV12_BUFFER_CONFIG {
    yv12_buffer_config {
        c2rust_unnamed: yv12_buffer_config_widths {
            c2rust_unnamed: yv12_buffer_config_plane_widths {
                y_width: 0,
                uv_width: 0,
            },
        },
        c2rust_unnamed_0: yv12_buffer_config_heights {
            c2rust_unnamed: yv12_buffer_config_plane_heights {
                y_height: 0,
                uv_height: 0,
            },
        },
        c2rust_unnamed_1: yv12_buffer_config_crop_widths {
            c2rust_unnamed: yv12_buffer_config_plane_crop_widths {
                y_crop_width: 0,
                uv_crop_width: 0,
            },
        },
        c2rust_unnamed_2: yv12_buffer_config_crop_heights {
            c2rust_unnamed: yv12_buffer_config_plane_crop_heights {
                y_crop_height: 0,
                uv_crop_height: 0,
            },
        },
        c2rust_unnamed_3: yv12_buffer_config_strides {
            c2rust_unnamed: yv12_buffer_config_plane_strides {
                y_stride: 0,
                uv_stride: 0,
            },
        },
        c2rust_unnamed_4: yv12_buffer_config_buffers {
            c2rust_unnamed: yv12_buffer_config_plane_buffers {
                y_buffer: core::ptr::null_mut(),
                u_buffer: core::ptr::null_mut(),
                v_buffer: core::ptr::null_mut(),
            },
        },
        use_external_reference_buffers: 0,
        store_buf_adr: [core::ptr::null_mut(); 3],
        y_pyramid: core::ptr::null_mut(),
        corners: core::ptr::null_mut(),
        buffer_alloc: core::ptr::null_mut(),
        buffer_alloc_sz: 0,
        border: 0,
        frame_size: 0,
        subsampling_x: 0,
        subsampling_y: 0,
        bit_depth: 0,
        color_primaries: AOM_CICP_CP_RESERVED_0,
        transfer_characteristics: AOM_CICP_TC_RESERVED_0,
        matrix_coefficients: AOM_CICP_MC_IDENTITY,
        monochrome: 0,
        chroma_sample_position: AOM_CSP_UNKNOWN,
        color_range: AOM_CR_STUDIO_RANGE,
        render_width: 0,
        render_height: 0,
        corrupted: 0,
        flags: 0,
        metadata: core::ptr::null_mut(),
    }
}

// SAFETY: caller guarantees `cm` and `(*cm).cur_frame` are valid (with
// `cm.error` initialized), and `pool` (when non-null) is a valid initialized
// `BufferPool` with non-null frame-buffer callbacks.
pub unsafe extern "C-unwind" fn av1_superres_upscale(
    cm: *mut AV1_COMMON,
    pool: *mut BufferPool,
    alloc_pyramid: bool,
) {
    let num_planes = av1_num_planes(cm);
    if av1_superres_scaled(cm) == 0 {
        return;
    }
    let seq_params = (*cm).seq_params;
    let byte_alignment = (*cm).features.byte_alignment;
    let mut copy_buffer = zeroed_yv12_buffer();
    let frame_to_show = &raw mut (*(*cm).cur_frame).buf;
    let aligned_width = ((*cm).width + ((1 << 3) - 1)) & !((1 << 3) - 1);
    if aom_alloc_frame_buffer(
        &raw mut copy_buffer,
        aligned_width,
        (*cm).height,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        i32::from((*seq_params).use_highbitdepth),
        AOM_BORDER_IN_PIXELS,
        byte_alignment,
        false,
        0,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate copy buffer for superres upscaling\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    aom_yv12_copy_frame_c(frame_to_show, &raw mut copy_buffer, num_planes);
    c_assert!(
        copy_buffer.c2rust_unnamed_1.c2rust_unnamed.y_crop_width == aligned_width,
        c"copy_buffer.y_crop_width == aligned_width",
        c"upstream/aom/av1/common/resize.c",
        1341,
        c"av1_superres_upscale"
    );
    c_assert!(
        copy_buffer.c2rust_unnamed_2.c2rust_unnamed.y_crop_height == (*cm).height,
        c"copy_buffer.y_crop_height == cm->height",
        c"upstream/aom/av1/common/resize.c",
        1342,
        c"av1_superres_upscale"
    );

    if !pool.is_null() {
        let fb = &raw mut (*(*cm).cur_frame).raw_frame_buffer;
        let release_fb_cb = (*pool).release_fb_cb;
        let cb = (*pool).get_fb_cb;
        let cb_priv = (*pool).cb_priv;
        lock_buffer_pool(pool);
        if release_fb_cb.expect("non-null function pointer")(cb_priv, fb) != 0 {
            unlock_buffer_pool(pool);
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to free current frame buffer before superres upscaling\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        if aom_realloc_frame_buffer(
            frame_to_show,
            (*cm).superres_upscaled_width,
            (*cm).superres_upscaled_height,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
            i32::from((*seq_params).use_highbitdepth),
            AOM_BORDER_IN_PIXELS,
            byte_alignment,
            fb,
            cb,
            cb_priv,
            alloc_pyramid,
            0,
        ) != 0
        {
            unlock_buffer_pool(pool);
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate current frame buffer for superres upscaling\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        unlock_buffer_pool(pool);
    } else {
        copy_buffer_config_safe(&*frame_to_show, &mut copy_buffer);
        if aom_alloc_frame_buffer(
            frame_to_show,
            (*cm).superres_upscaled_width,
            (*cm).superres_upscaled_height,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
            i32::from((*seq_params).use_highbitdepth),
            AOM_BORDER_IN_PIXELS,
            byte_alignment,
            alloc_pyramid,
            0,
        ) != 0
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to reallocate current frame buffer for superres upscaling\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        copy_buffer_config_safe(&copy_buffer, &mut *frame_to_show);
    }

    c_assert!(
        (*frame_to_show)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
            == (*cm).superres_upscaled_width,
        c"frame_to_show->y_crop_width == cm->superres_upscaled_width",
        c"upstream/aom/av1/common/resize.c",
        1395,
        c"av1_superres_upscale"
    );
    c_assert!(
        (*frame_to_show)
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height
            == (*cm).superres_upscaled_height,
        c"frame_to_show->y_crop_height == cm->superres_upscaled_height",
        c"upstream/aom/av1/common/resize.c",
        1396,
        c"av1_superres_upscale"
    );
    c_assert!(
        (*frame_to_show)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
            != (*cm).width,
        c"frame_to_show->y_crop_width != cm->width",
        c"upstream/aom/av1/common/resize.c",
        1399,
        c"av1_superres_upscale"
    );

    for i in 0..num_planes {
        let is_uv = usize::from(i > 0);
        av1_upscale_normative_rows(
            cm,
            copy_buffer.c2rust_unnamed_4.buffers[i as usize],
            copy_buffer.c2rust_unnamed_3.strides[is_uv],
            (*frame_to_show).c2rust_unnamed_4.buffers[i as usize],
            (*frame_to_show).c2rust_unnamed_3.strides[is_uv],
            i,
            copy_buffer.c2rust_unnamed_2.crop_heights[is_uv],
        );
    }
    aom_extend_frame_borders_c(frame_to_show as *mut yv12_buffer_config, num_planes);
    aom_free_frame_buffer(&raw mut copy_buffer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaled_size_helpers_and_down2_metrics() {
        let mut w = 128;
        let mut h = 96;
        // SAFETY: `w` and `h` are valid writable `i32` locals.
        unsafe {
            av1_calculate_scaled_size(&raw mut w, &raw mut h, 16);
        }
        assert_eq!((w, h), (64, 48));

        let mut sw = 128;
        let mut sh = 96;
        // SAFETY: `sw` and `sh` are valid writable `i32` locals.
        unsafe {
            av1_calculate_scaled_superres_size(&raw mut sw, &raw mut sh, 12);
        }
        assert_eq!((sw, sh), (85, 96));

        assert_eq!(get_down2_length(16, 1), 8);
        assert_eq!(get_down2_length(15, 1), 8);
        assert_eq!(get_down2_steps(32, 8), 2);
        assert_eq!(get_down2_steps(8, 16), 0);
    }

    #[test]
    fn resize_plane_and_half_handle_8_10_12bit_and_negative_stride() {
        const SRC_W: usize = 16;
        const SRC_H: usize = 12;
        const SRC_STRIDE: usize = 20;
        const DST_W: usize = 8;
        const DST_H: usize = 6;
        const DST_STRIDE: usize = 12;

        let mut src8 = [0u8; SRC_H * SRC_STRIDE];
        let mut src8_rev = [0u8; SRC_H * SRC_STRIDE];
        for r in 0..SRC_H {
            for c in 0..SRC_W {
                let val = ((r * 13 + c * 9 + 40) & 0xff) as u8;
                src8[r * SRC_STRIDE + c] = val;
                src8_rev[(SRC_H - 1 - r) * SRC_STRIDE + c] = val;
            }
        }
        let mut out_pos = [MaybeUninit::<u8>::uninit(); DST_H * DST_STRIDE];
        let mut out_neg = [MaybeUninit::<u8>::uninit(); DST_H * DST_STRIDE];
        let mut half_pos = [MaybeUninit::<u8>::uninit(); DST_H * DST_STRIDE];
        let mut half_neg = [MaybeUninit::<u8>::uninit(); DST_H * DST_STRIDE];
        // SAFETY: source and destination buffers cover their declared dimensions at positive and
        // negative strides.
        unsafe {
            assert!(av1_resize_plane(
                src8.as_ptr(),
                SRC_H as i32,
                SRC_W as i32,
                SRC_STRIDE as i32,
                out_pos.as_mut_ptr().cast(),
                DST_H as i32,
                DST_W as i32,
                DST_STRIDE as i32,
            ));
            assert!(av1_resize_plane(
                src8_rev.as_ptr().add((SRC_H - 1) * SRC_STRIDE),
                SRC_H as i32,
                SRC_W as i32,
                -(SRC_STRIDE as i32),
                out_neg.as_mut_ptr().add((DST_H - 1) * DST_STRIDE).cast(),
                DST_H as i32,
                DST_W as i32,
                -(DST_STRIDE as i32),
            ));
            assert!(av1_resize_plane_to_half(
                src8.as_ptr(),
                SRC_H as i32,
                SRC_W as i32,
                SRC_STRIDE as i32,
                half_pos.as_mut_ptr().cast(),
                DST_H as i32,
                DST_W as i32,
                DST_STRIDE as i32,
            ));
            assert!(av1_resize_plane_to_half(
                src8_rev.as_ptr().add((SRC_H - 1) * SRC_STRIDE),
                SRC_H as i32,
                SRC_W as i32,
                -(SRC_STRIDE as i32),
                half_neg.as_mut_ptr().add((DST_H - 1) * DST_STRIDE).cast(),
                DST_H as i32,
                DST_W as i32,
                -(DST_STRIDE as i32),
            ));
        }
        for r in 0..DST_H {
            for c in 0..DST_W {
                // SAFETY: initialized by `av1_resize_plane` and `av1_resize_plane_to_half`.
                unsafe {
                    assert_eq!(
                        out_pos[r * DST_STRIDE + c].assume_init(),
                        out_neg[(DST_H - 1 - r) * DST_STRIDE + c].assume_init()
                    );
                    assert_eq!(
                        half_pos[r * DST_STRIDE + c].assume_init(),
                        half_neg[(DST_H - 1 - r) * DST_STRIDE + c].assume_init()
                    );
                }
            }
        }

        // High-bitdepth 10/12-bit plane resize + superres normative upscale (with padding).
        for bd in [10, 12] {
            let max_val = (1u32 << bd) - 1;
            let mut src16 = [0u16; SRC_H * SRC_STRIDE];
            for r in 0..SRC_H {
                for c in 0..SRC_W {
                    src16[r * SRC_STRIDE + c] = (((r * 101 + c * 59 + 17) as u32) & max_val) as u16;
                }
            }
            let mut dst16 = [MaybeUninit::<u16>::uninit(); DST_H * DST_STRIDE];
            let mut up16 = [MaybeUninit::<u16>::uninit(); SRC_H * 24];
            let x_step_qn = av1_get_upscale_convolve_step(SRC_W as i32, 24);
            let x0_qn = get_upscale_convolve_x0(SRC_W as i32, 24, x_step_qn);
            // SAFETY: `src16`, `dst16`, and `up16` cover their declared dimensions; `pad_left = 1`
            // and `pad_right = 1` ensure `upscale_normative_rect_raw` does not read past `0..SRC_W`
            // or mutate `src16`.
            unsafe {
                assert!(resize_plane_raw::<u16>(
                    src16.as_ptr(),
                    SRC_H as i32,
                    SRC_W as i32,
                    SRC_STRIDE as i32,
                    dst16.as_mut_ptr().cast(),
                    DST_H as i32,
                    DST_W as i32,
                    DST_STRIDE as i32,
                    bd,
                ));
                assert!(upscale_normative_rect_raw::<u16>(
                    src16.as_ptr(),
                    SRC_H as i32,
                    SRC_W as i32,
                    SRC_STRIDE as i32,
                    up16.as_mut_ptr().cast(),
                    SRC_H as i32,
                    24,
                    24,
                    x_step_qn,
                    x0_qn,
                    1,
                    1,
                    bd,
                ));
            }
            for r in 0..DST_H {
                for c in 0..DST_W {
                    // SAFETY: initialized by `resize_plane_raw`.
                    assert!(
                        u32::from(unsafe { dst16[r * DST_STRIDE + c].assume_init() }) <= max_val
                    );
                }
            }
            for r in 0..SRC_H {
                for c in 0..24 {
                    // SAFETY: initialized by `upscale_normative_rect_raw`.
                    assert!(u32::from(unsafe { up16[r * 24 + c].assume_init() }) <= max_val);
                }
            }
        }
    }
}
