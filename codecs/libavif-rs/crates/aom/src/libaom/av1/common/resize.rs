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
use core::ptr::{null as np, null_mut as nm};

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::{clamp, clip_pixel, clip_pixel_highbd};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::{av1_num_planes, lock_buffer_pool, unlock_buffer_pool};
use crate::av1::common::filter::av1_interp_filter_params_list;
use crate::av1::common::tile_common::av1_tile_set_col;
use crate::platform::c_assert;
use crate::types::*;

static av1_down2_symeven_half_filter: [i16; 4] = [56, 12, -3, -1];
static av1_down2_symodd_half_filter: [i16; 4] = [64, 35, 0, -3];

// SAFETY: caller guarantees `cm` points to an initialized `AV1_COMMON`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_superres_scaled(cm: *const AV1_COMMON) -> i32 {
    i32::from(superres_scaled((*cm).width, (*cm).superres_upscaled_width))
}

/// Whether super-resolution changes the width. The denominator does not tell: a
/// frame with the minimum width of 16 keeps it.
#[inline]
pub(crate) fn superres_scaled(width: i32, upscaled_width: i32) -> bool {
    width != upscaled_width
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
    const IS_HIGHBD: bool;
    fn to_i32(self) -> i32;
    fn clip(v: i32, bd: i32) -> Self;
}

impl ResizePixel for u8 {
    const IS_HIGHBD: bool = false;

    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn clip(v: i32, _bd: i32) -> Self {
        clip_pixel(v)
    }
}

impl ResizePixel for u16 {
    const IS_HIGHBD: bool = true;

    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn clip(v: i32, bd: i32) -> Self {
        clip_pixel_highbd(v, bd)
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

#[inline]
fn down2_symeven_lens(length: i32, start_offset: i32) -> Option<(usize, usize)> {
    (length > start_offset && length > 0)
        .then_some((length as usize, ((length - start_offset + 1) / 2) as usize))
}

// SAFETY: caller guarantees `input` points to `length` readable initialized
// `u8` samples, and when `length > start_offset`, `output` points to
// `(length - start_offset + 1) / 2` writable (possibly uninitialized) `u8`
// samples not aliasing `input`.
pub unsafe extern "C-unwind" fn down2_symeven(inp: *const u8, len: i32, out: *mut u8, so: i32) {
    if let Some((n, m)) = down2_symeven_lens(len, so) {
        use core::slice::{from_raw_parts as sr, from_raw_parts_mut as srm};
        down2_symeven_slice(sr(inp, n), srm(out.cast(), m), so, 8);
    }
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

mod raw_resize {
    use super::*;
    use core::marker::PhantomData;

    #[derive(Clone, Copy)]
    struct PlaneDims {
        ss: isize,
        sw: usize,
        sh: usize,
        ds: isize,
        dw: usize,
        dh: usize,
        lb: usize,
        rb: usize,
        bd: i32,
    }

    pub(super) struct PlaneIo<'a, T: ResizePixel> {
        src: *const T,
        dst: *mut T,
        d: PlaneDims,
        _marker: PhantomData<&'a mut ()>,
    }

    pub(super) enum PlaneOp<'a, T> {
        ReadRow {
            y: usize,
            col_off: isize,
            len: usize,
        },
        WriteRow {
            y: usize,
            vals: &'a [T],
        },
        WriteCol {
            col: usize,
            vals: &'a [T],
        },
        ConvolveAll {
            x0_qn: i32,
            x_step_qn: i32,
        },
        ConvolveRow {
            y: usize,
            padded: &'a [T],
            left_pad: usize,
            x0_qn: i32,
            x_step_qn: i32,
        },
    }

    impl<'env, T: ResizePixel> PlaneIo<'env, T> {
        #[inline]
        fn check_dims(
            s: (i32, i32, i32),
            d: (i32, i32, i32),
            b: (usize, usize),
            bd: i32,
        ) -> PlaneDims {
            assert!(if T::IS_HIGHBD {
                (8..=12).contains(&bd)
            } else {
                bd == 8
            });
            PlaneDims {
                ss: s.0 as isize,
                sw: s.1.max(0) as usize,
                sh: s.2.max(0) as usize,
                ds: d.0 as isize,
                dw: d.1.max(0) as usize,
                dh: d.2.max(0) as usize,
                lb: b.0,
                rb: b.1,
                bd,
            }
        }

        // SAFETY: caller guarantees `src` covers `src.3` readable rows of `src.2` elements at
        // `src.1` stride (plus `borders.0`/`borders.1` readable border elements), `dst` covers
        // `dst.3` writable (possibly uninitialized) rows of `dst.2` elements at `dst.1` stride,
        // not aliasing `src`, and `bd` matches `T` (`8` for `u8`, `8..=12` for `u16`).
        #[inline]
        pub(super) unsafe fn new(
            s: (*const T, i32, i32, i32),
            d: (*mut T, i32, i32, i32),
            b: (usize, usize),
            bd: i32,
        ) -> Self {
            let dm = Self::check_dims((s.1, s.2, s.3), (d.1, d.2, d.3), b, bd);
            Self {
                src: s.0,
                dst: d.0,
                d: dm,
                _marker: PhantomData,
            }
        }

        #[inline]
        pub(super) fn bit_depth(&self) -> i32 {
            self.d.bd
        }

        #[inline]
        pub(super) fn exec<'a>(&'a mut self, op: PlaneOp<'_, T>) -> Option<&'a [T]> {
            let dm = self.d;
            match &op {
                PlaneOp::ReadRow { y, col_off, len } => {
                    assert!(*y < dm.sh && (*len == 0 || !self.src.is_null()));
                    let len_i = isize::try_from(*len).expect("len overflow");
                    let end = col_off.checked_add(len_i).expect("col_off overflow");
                    assert!(*col_off >= -(dm.lb as isize) && end <= (dm.sw + dm.rb) as isize);
                }
                PlaneOp::WriteRow { y, vals } => {
                    assert!(
                        *y < dm.dh
                            && vals.len() <= dm.dw
                            && (vals.is_empty() || !self.dst.is_null())
                    );
                }
                PlaneOp::WriteCol { col, vals } => {
                    assert!(
                        *col < dm.dw
                            && vals.len() <= dm.dh
                            && (vals.is_empty() || !self.dst.is_null())
                    );
                }
                PlaneOp::ConvolveAll { x0_qn, x_step_qn } => {
                    assert!(
                        !self.src.is_null()
                            && !self.dst.is_null()
                            && dm.sh == dm.dh
                            && dm.sw > 0
                            && dm.dw > 0
                            && *x_step_qn > 0
                    );
                    let last_qn = i64::from(*x0_qn) + ((dm.dw - 1) as i64) * i64::from(*x_step_qn);
                    assert!(last_qn <= i64::from(i32::MAX));
                    let half = (UPSCALE_NORMATIVE_TAPS / 2) as i64;
                    let min_rel = i64::from(*x0_qn >> RS_SCALE_SUBPEL_BITS) - half;
                    let end_rel = i64::from((last_qn as i32) >> RS_SCALE_SUBPEL_BITS) + half;
                    assert!(
                        dm.lb >= half as usize
                            && dm.rb >= half as usize
                            && min_rel >= -(dm.lb as i64)
                            && end_rel <= (dm.sw + dm.rb) as i64
                    );
                }
                PlaneOp::ConvolveRow {
                    y,
                    padded,
                    left_pad,
                    x0_qn,
                    x_step_qn,
                } => {
                    assert!(
                        !self.dst.is_null()
                            && *y < dm.dh
                            && dm.dw > 0
                            && *x_step_qn > 0
                            && *left_pad <= padded.len()
                    );
                    let last_qn = i64::from(*x0_qn) + ((dm.dw - 1) as i64) * i64::from(*x_step_qn);
                    assert!(last_qn <= i64::from(i32::MAX));
                    let half = (UPSCALE_NORMATIVE_TAPS / 2) as i64;
                    let lp64 = i64::try_from(*left_pad).expect("left_pad overflow");
                    let min_idx = lp64 + i64::from(*x0_qn >> RS_SCALE_SUBPEL_BITS) - (half - 1);
                    let end_idx =
                        lp64 + i64::from((last_qn as i32) >> RS_SCALE_SUBPEL_BITS) + (half + 1);
                    assert!(min_idx >= 0 && (end_idx as usize) <= padded.len());
                }
            }
            let f = av1_resize_filter_normative.as_ptr().cast::<i16>();
            let (s, ss, d, ds) = (self.src, dm.ss, self.dst, dm.ds);
            let (dw, dh, ssi, dsi) = (dm.dw as i32, dm.dh as i32, ss as i32, ds as i32);
            let (hbd, bd, mut out) = (T::IS_HIGHBD, dm.bd, None);
            use crate::av1::common::convolve::{
                av1_convolve_horiz_rs_c as chrs, av1_highbd_convolve_horiz_rs_c as hchrs,
            };
            let (ro, rw, cl, ca, p_ptr, is_all) = match &op {
                PlaneOp::ReadRow { y, col_off, len } => {
                    (*y as isize * ss + *col_off, *len, 0, (0, 0), np(), false)
                }
                PlaneOp::WriteRow { y, .. } => (*y as isize * ds, 0, 0, (0, 0), np(), false),
                PlaneOp::WriteCol { col, .. } => (0, 0, *col as isize, (0, 0), np(), false),
                PlaneOp::ConvolveAll { x0_qn, x_step_qn } => {
                    (0, 0, 0, (*x0_qn, *x_step_qn), np(), true)
                }
                PlaneOp::ConvolveRow {
                    y,
                    padded,
                    left_pad,
                    x0_qn,
                    x_step_qn,
                } => (
                    *y as isize * ds,
                    0,
                    0,
                    (*x0_qn, *x_step_qn),
                    padded.as_ptr().wrapping_add(*left_pad),
                    false,
                ),
            };
            let (x0, xs) = ca;
            let (cs, ch) = if is_all { (ssi, dh) } else { (0, 1) };
            let (sp, dp) = if is_all {
                (s.wrapping_offset(-1), d)
            } else {
                (p_ptr, d.wrapping_offset(ro))
            };
            let (sr_p, dr_p) = (s.wrapping_offset(ro), d.wrapping_offset(ro));
            let (s8, d8, s16, d16) = (sp.cast(), dp.cast(), sp.cast(), dp.cast());
            use core::ptr::copy_nonoverlapping as cpy;
            use core::slice::from_raw_parts as sr;
            use PlaneOp::*;
            // SAFETY: non-null pointers, overflow-checked row/column/border bounds, matching
            // `sh == dh`, positive `x_step_qn`, tap reach across `0..dw`, `left_pad`
            // within `padded`, and `dm.bd` were validated above against `PlaneIo::new`.
            unsafe {
                match op {
                    ReadRow { .. } => out = Some(sr(sr_p, rw)),
                    WriteRow { vals, .. } => cpy(vals.as_ptr(), dr_p, vals.len()),
                    WriteCol { vals, .. } => {
                        for (r, &v) in vals.iter().enumerate() {
                            d.offset(r as isize * ds + cl).write(v);
                        }
                    }
                    _ if hbd => hchrs(s16, cs, d16, dsi, dw, ch, f, x0, xs, bd),
                    _ => chrs(s8, cs, d8, dsi, dw, ch, f, x0, xs),
                }
            }
            out
        }
    }

    struct FrameState {
        rows_src: *const u8,
        rows_src_stride: i32,
        rows_dst: *mut u8,
        rows_dst_stride: i32,
        rows_count: i32,
        rows_src_limit: i32,
        rows_src_ext_limit: i32,
        rows_dst_limit: i32,
        plane_count: usize,
        dst_is_highbd: bool,
        src_border: i32,
        src_ss_x: i32,
        src_ss_y: i32,
        copy_buf_allocated: bool,
        copy_buf: YV12_BUFFER_CONFIG,
        meta: FrameMeta,
        src_cw: [i32; 2],
        src_ch: [i32; 2],
        src_st: [i32; 2],
        src_bufs: [*mut u8; 3],
        dst_cw: [i32; 2],
        dst_ch: [i32; 2],
        dst_st: [i32; 2],
        dst_bufs: [*mut u8; 3],
    }

    pub(super) struct FrameIo {
        cm: *mut AV1_COMMON,
        src: *const YV12_BUFFER_CONFIG,
        dst: *mut YV12_BUFFER_CONFIG,
        pool: *mut BufferPool,
        st: FrameState,
    }

    #[derive(Clone, Copy, Default)]
    pub(super) struct FrameMeta {
        pub(super) width: i32,
        pub(super) height: i32,
        pub(super) sr_width: i32,
        pub(super) sr_height: i32,
        pub(super) sr_denom: u8,
        pub(super) num_planes: i32,
        pub(super) ss_x: i32,
        pub(super) ss_y: i32,
        pub(super) use_hbd: i32,
        pub(super) bit_depth: i32,
        pub(super) byte_alignment: i32,
        pub(super) tile_cols: i32,
        pub(super) has_pool: bool,
        pub(super) src_y_w: i32,
        pub(super) src_y_h: i32,
        pub(super) src_uv_w: i32,
        pub(super) src_uv_h: i32,
        pub(super) src_has_metadata: bool,
        pub(super) src_is_highbd: bool,
    }

    #[derive(Clone, Copy)]
    pub(super) struct AllocCfg {
        pub(super) w: i32,
        pub(super) h: i32,
        pub(super) sx: i32,
        pub(super) sy: i32,
        pub(super) hb: i32,
        pub(super) b: i32,
        pub(super) al: i32,
        pub(super) ap: bool,
    }

    pub(super) enum FrameFfi {
        ScaleTile(ScaleTileCall, InterpFilter),
        ExtendBorders(i32),
        TileColRange(i32),
        ReallocDst(AllocCfg),
        CopyMetadata,
        AllocCopyBuf(AllocCfg),
        CopyFrameToCopyBuf(i32),
        SuperresRealloc(AllocCfg, bool),
        UpscaleCurFramePlane(i32),
        ExtendCurFrameAndFreeCopy(i32),
        InternalError(&'static core::ffi::CStr),
        NonnormPlane(usize),
        UpscaleTile(UpscaleTileJob),
    }

    pub(super) enum FrameRes<'a> {
        Unit,
        Int(i32),
        Pair(i32, i32),
        Plane8(PlaneIo<'a, u8>, i32, i32, i32, i32),
        Plane16(PlaneIo<'a, u16>, i32, i32, i32, i32),
    }

    fn extract_meta(
        cm: Option<&AV1_COMMON>,
        seq: Option<&SequenceHeader>,
        num_planes: i32,
        src_dims: (i32, i32, i32, i32, bool, bool),
        has_pool: bool,
    ) -> FrameMeta {
        let mut m = FrameMeta {
            bit_depth: 8,
            has_pool,
            num_planes,
            src_y_w: src_dims.0,
            src_y_h: src_dims.1,
            src_uv_w: src_dims.2,
            src_uv_h: src_dims.3,
            src_has_metadata: src_dims.4,
            src_is_highbd: src_dims.5,
            ..FrameMeta::default()
        };
        if let (Some(c), Some(s)) = (cm, seq) {
            m.width = c.width;
            m.height = c.height;
            m.sr_width = c.superres_upscaled_width;
            m.sr_height = c.superres_upscaled_height;
            m.sr_denom = c.superres_scale_denominator;
            m.ss_x = s.subsampling_x;
            m.ss_y = s.subsampling_y;
            m.use_hbd = i32::from(s.use_highbitdepth);
            m.bit_depth = s.bit_depth as i32;
            m.byte_alignment = c.features.byte_alignment;
            m.tile_cols = c.tiles.cols;
        }
        m
    }

    type YBufGeom = ([i32; 2], [i32; 2], [i32; 2], [*mut u8; 3], i32, i32, i32);

    macro_rules! ybuf_g {
        ($p:expr) => {
            if $p.is_null() {
                (([0; 2], [0; 2], [0; 2], [nm(); 3], 0, 0, 0), false, false)
            } else {
                let r = &*$p;
                (
                    (
                        r.c2rust_unnamed_1.crop_widths,
                        r.c2rust_unnamed_2.crop_heights,
                        r.c2rust_unnamed_3.strides,
                        r.c2rust_unnamed_4.buffers,
                        r.border,
                        r.subsampling_x,
                        r.subsampling_y,
                    ),
                    !r.metadata.is_null(),
                    (r.flags & YV12_FLAG_HIGHBITDEPTH) != 0,
                )
            }
        };
    }

    macro_rules! ybuf_c0 {
        ($p:expr) => {
            FrameRes::Pair(
                (*$p).c2rust_unnamed_1.crop_widths[0],
                (*$p).c2rust_unnamed_2.crop_heights[0],
            )
        };
    }

    pub(super) type FramePtrs = (
        *mut AV1_COMMON,
        *const YV12_BUFFER_CONFIG,
        *mut YV12_BUFFER_CONFIG,
        *mut BufferPool,
    );
    pub(super) type RowArgs = (*const u8, i32, *mut u8, i32, i32, i32);
    pub(super) const EMPTY_ROWS: RowArgs = (np(), 0, nm(), 0, 0, 0);

    #[inline]
    pub(super) fn f_sd(s: *const YV12_BUFFER_CONFIG, d: *mut YV12_BUFFER_CONFIG) -> FramePtrs {
        (nm(), s, d, nm())
    }
    #[inline]
    pub(super) fn f_cm(c: *const AV1_COMMON) -> FramePtrs {
        (c as *mut _, np(), nm(), nm())
    }
    #[inline]
    pub(super) fn f_csd(
        c: *mut AV1_COMMON,
        s: *const YV12_BUFFER_CONFIG,
        d: *mut YV12_BUFFER_CONFIG,
    ) -> FramePtrs {
        (c, s, d, nm())
    }
    #[inline]
    pub(super) fn f_cp(c: *mut AV1_COMMON, p: *mut BufferPool) -> FramePtrs {
        (c, np(), nm(), p)
    }

    impl FrameIo {
        fn build_state(
            cfg: (bool, RowArgs, usize, Option<i32>),
            cm_i: (Option<&AV1_COMMON>, Option<&SequenceHeader>, i32),
            src_info: (YBufGeom, bool, bool),
            dst_info: (YBufGeom, bool, bool),
        ) -> FrameState {
            let (has_pool, rows, pc, bd_override) = cfg;
            let (cr, sr, np_c) = cm_i;
            let (sg, md, hb) = src_info;
            let (dg, _, dst_is_highbd) = dst_info;
            let mut meta = extract_meta(
                cr,
                sr,
                np_c,
                (sg.0[0], sg.1[0], sg.0[1], sg.1[1], md, hb),
                has_pool,
            );
            if cr.is_none() {
                meta.bit_depth = if hb { bd_override.unwrap_or(8) } else { 8 };
                meta.use_hbd = i32::from(hb);
            }
            let (r_ss, r_ds, r_pl) = (rows.1, rows.3, rows.5);
            let (l0, l1, l2) = if let Some(c) = cr {
                let ss_x = i32::from(r_pl > 0 && meta.ss_x != 0);
                let src_mi_w = c.mi_params.mi_cols << (MI_SIZE_LOG2 - ss_x);
                let bdr = UPSCALE_NORMATIVE_TAPS / 2 + 1;
                let dst_up_w = (meta.sr_width + ((1 << ss_x) >> 1)) >> ss_x;
                (
                    src_mi_w.min(r_ss).max(0),
                    src_mi_w.saturating_add(bdr).min(r_ss).max(0),
                    // Not limited to the stride: rows of the stripe boundaries can overlap.
                    dst_up_w.max(0),
                )
            } else {
                (0, 0, 0)
            };
            FrameState {
                rows_src: rows.0,
                rows_src_stride: rows.1,
                rows_dst: rows.2,
                rows_dst_stride: rows.3,
                rows_count: rows.4,
                rows_src_limit: l0,
                rows_src_ext_limit: l1,
                rows_dst_limit: l2,
                plane_count: pc.min(3),
                dst_is_highbd,
                src_border: sg.4,
                src_ss_x: sg.5,
                src_ss_y: sg.6,
                copy_buf_allocated: false,
                copy_buf: zeroed_yv12_buffer(),
                meta,
                src_cw: sg.0,
                src_ch: sg.1,
                src_st: sg.2,
                src_bufs: sg.3,
                dst_cw: dg.0,
                dst_ch: dg.1,
                dst_st: dg.2,
                dst_bufs: dg.3,
            }
        }

        fn update_dst_geom(&mut self, dg: (YBufGeom, bool, bool)) {
            (
                self.st.dst_cw,
                self.st.dst_ch,
                self.st.dst_st,
                self.st.dst_bufs,
                _,
                _,
                _,
            ) = dg.0;
            self.st.dst_is_highbd = dg.2;
        }

        // SAFETY: caller guarantees any non-null pointers among `ptrs` and `rows` are valid for
        // the operations invoked by the corresponding resize/superres entrypoint. When `rows.0`
        // (`rows_src`) is non-null for `upscale_tile`, it must cover `rows.4` readable rows at
        // stride `rows.1`, including at least `UPSCALE_NORMATIVE_TAPS / 2 + 1` readable
        // right-border samples beyond `cm.mi_params.mi_cols << (MI_SIZE_LOG2 - ss_x)` when
        // interior tile columns have `pad_right == 0`.
        #[inline]
        pub(super) unsafe fn new(p: FramePtrs, rows: RowArgs, pc: usize, bdo: Option<i32>) -> Self {
            let (cm, s, d, pl) = p;
            let sq = if cm.is_null() { np() } else { (*cm).seq_params };
            let (cr, sr) = ((!cm.is_null()).then(|| &*cm), (!sq.is_null()).then(|| &*sq));
            let n = if sr.is_some() { av1_num_planes(cm) } else { 0 };
            let st = Self::build_state(
                (!pl.is_null(), rows, pc, bdo),
                (cr, sr, n),
                ybuf_g!(s),
                ybuf_g!(d),
            );
            Self {
                cm,
                src: s,
                dst: d,
                pool: pl,
                st,
            }
        }

        #[inline]
        pub(super) fn meta(&self) -> FrameMeta {
            self.st.meta
        }

        #[inline]
        pub(super) fn dst_uv_dims(&self) -> (i32, i32) {
            (self.st.dst_cw[1], self.st.dst_ch[1])
        }

        #[inline]
        pub(super) fn plane_dims(&self, plane: usize) -> ScalePlaneDims {
            assert!(plane < self.st.plane_count);
            let u = usize::from(plane > 0);
            ScalePlaneDims {
                src_w: self.st.src_cw[u],
                src_h: self.st.src_ch[u],
                dst_w: self.st.dst_cw[u],
                dst_h: self.st.dst_ch[u],
            }
        }

        #[inline]
        pub(super) fn nonnorm_plane(&mut self, plane: usize) -> FrameRes<'_> {
            self.ffi(FrameFfi::NonnormPlane(plane))
        }

        #[inline]
        pub(super) fn upscale_tile(&mut self, j: UpscaleTileJob) -> FrameRes<'_> {
            self.ffi(FrameFfi::UpscaleTile(j))
        }

        pub(super) fn ffi(&mut self, op: FrameFfi) -> FrameRes<'_> {
            let st = &self.st;
            let mut plane_prep: Option<(
                bool,
                (*const u8, i32, i32, i32),
                (*mut u8, i32, i32, i32),
                (usize, usize),
                i32,
            )> = None;
            match &op {
                FrameFfi::ScaleTile(call, f) => {
                    assert!(
                        !self.src.is_null()
                            && !self.dst.is_null()
                            && !st.meta.src_is_highbd
                            && !st.dst_is_highbd
                            && call.plane < st.plane_count
                            && (*f as usize) < 5
                            && !st.src_bufs[call.plane].is_null()
                            && !st.dst_bufs[call.plane].is_null()
                            && call.w > 0
                            && call.w <= 64
                            && call.h > 0
                            && call.h <= 64
                            && call.src_x >= 0
                            && call.src_y >= 0
                            && call.dst_x >= 0
                            && call.dst_y >= 0
                            && call.x_step_q4 > 0
                            && call.x_step_q4 <= 64
                            && call.y_step_q4 > 0
                            && call.y_step_q4 <= 64
                            && (0..16).contains(&call.subpixel_x)
                            && (0..16).contains(&call.subpixel_y)
                    );
                    let u = usize::from(call.plane > 0);
                    let (sx, sy) = if u > 0 {
                        (st.src_ss_x, st.src_ss_y)
                    } else {
                        (0, 0)
                    };
                    assert!((0..=1).contains(&sx) && (0..=1).contains(&sy) && st.src_border >= 0);
                    let bdr_x = i64::from(st.src_border >> sx);
                    let bdr_y = i64::from(st.src_border >> sy);
                    let x_q4_end = i64::from(call.subpixel_x)
                        + i64::from(call.w - 1) * i64::from(call.x_step_q4);
                    let y_q4_end = i64::from(call.subpixel_y)
                        + i64::from(call.h - 1) * i64::from(call.y_step_q4);
                    let min_src_x = i64::from(call.src_x) + i64::from(call.subpixel_x >> 4) - 3;
                    let max_src_x = i64::from(call.src_x) + (x_q4_end >> 4) + 5;
                    let im_h = (y_q4_end >> 4) + 8;
                    let min_src_y = i64::from(call.src_y) - 3;
                    let max_src_y = min_src_y + im_h;
                    assert!(
                        i64::from(call.dst_x) + i64::from(call.w) <= i64::from(st.dst_cw[u])
                            && i64::from(call.dst_y) + i64::from(call.h) <= i64::from(st.dst_ch[u])
                            && x_q4_end <= i64::from(i32::MAX)
                            && y_q4_end <= i64::from(i32::MAX)
                            && im_h <= 135
                            && min_src_x >= -bdr_x
                            && max_src_x <= i64::from(st.src_cw[u]) + bdr_x
                            && min_src_y >= -bdr_y
                            && max_src_y <= i64::from(st.src_ch[u]) + bdr_y
                    );
                }
                FrameFfi::ExtendBorders(n) => {
                    assert!(!self.dst.is_null() && (0..=3).contains(n));
                }
                FrameFfi::TileColRange(j) => {
                    assert!(!self.cm.is_null() && *j >= 0 && *j < st.meta.tile_cols);
                }
                FrameFfi::ReallocDst(c) => {
                    assert!(!self.dst.is_null() && c.w > 0 && c.h > 0);
                }
                FrameFfi::CopyMetadata => {
                    assert!(!self.src.is_null() && !self.dst.is_null());
                }
                FrameFfi::AllocCopyBuf(c) => {
                    assert!(c.w > 0 && c.h > 0);
                }
                FrameFfi::CopyFrameToCopyBuf(n) => {
                    assert!(!self.cm.is_null() && st.copy_buf_allocated && (0..=3).contains(n));
                }
                FrameFfi::SuperresRealloc(c, use_pool) => {
                    assert!(
                        !self.cm.is_null()
                            && c.w > 0
                            && c.h > 0
                            && (!*use_pool || !self.pool.is_null())
                    );
                }
                FrameFfi::UpscaleCurFramePlane(p) => {
                    assert!(!self.cm.is_null() && st.copy_buf_allocated && (0..3).contains(p));
                }
                FrameFfi::ExtendCurFrameAndFreeCopy(n) => {
                    assert!(!self.cm.is_null() && (0..=3).contains(n));
                }
                FrameFfi::InternalError(_) => {
                    assert!(!self.cm.is_null());
                }
                FrameFfi::NonnormPlane(plane) => {
                    let is_hbd = st.meta.src_is_highbd;
                    assert!(
                        !self.src.is_null()
                            && !self.dst.is_null()
                            && *plane < st.plane_count
                            && st.dst_is_highbd == is_hbd
                    );
                    let u = usize::from(*plane > 0);
                    let (sb, db) = (st.src_bufs[*plane], st.dst_bufs[*plane]);
                    assert!(!sb.is_null() && !db.is_null());
                    plane_prep = Some((
                        is_hbd,
                        (sb, st.src_st[u], st.src_cw[u], st.src_ch[u]),
                        (db, st.dst_st[u], st.dst_cw[u], st.dst_ch[u]),
                        (0, 0),
                        if is_hbd { st.meta.bit_depth } else { 8 },
                    ));
                }
                FrameFfi::UpscaleTile(j) => {
                    let bdr = (UPSCALE_NORMATIVE_TAPS / 2 + 1) as usize;
                    let (lb, rb) = (
                        if j.pad_left == 0 { bdr } else { 0 },
                        if j.pad_right == 0 { bdr } else { 0 },
                    );
                    assert!(
                        !st.rows_src.is_null()
                            && !st.rows_dst.is_null()
                            && st.rows_count >= 0
                            && (j.pad_left == 0 || j.pad_left == 1)
                            && (j.pad_right == 0 || j.pad_right == 1)
                            && j.downscaled_x0 >= 0
                            && j.src_width >= 0
                            && j.upscaled_x0 >= 0
                            && j.dst_width >= 0
                            && i64::from(j.downscaled_x0) - lb as i64 >= 0
                            && i64::from(j.downscaled_x0) + i64::from(j.src_width)
                                <= i64::from(st.rows_src_limit)
                            && i64::from(j.downscaled_x0) + i64::from(j.src_width) + rb as i64
                                <= i64::from(st.rows_src_ext_limit)
                            && i64::from(j.upscaled_x0) + i64::from(j.dst_width)
                                <= i64::from(st.rows_dst_limit)
                    );
                    let hbd = st.meta.use_hbd != 0;
                    let (sx, dx) = (j.downscaled_x0 as isize, j.upscaled_x0 as isize);
                    let off = |p: *const u8, d: isize| {
                        if hbd {
                            CONVERT_TO_SHORTPTR(p).wrapping_offset(d) as *const u8
                        } else {
                            p.wrapping_offset(d)
                        }
                    };
                    plane_prep = Some((
                        hbd,
                        (
                            off(st.rows_src, sx),
                            st.rows_src_stride,
                            j.src_width,
                            st.rows_count,
                        ),
                        (
                            off(st.rows_dst, dx) as *mut u8,
                            st.rows_dst_stride,
                            j.dst_width,
                            st.rows_count,
                        ),
                        (lb, rb),
                        if hbd { st.meta.bit_depth } else { 8 },
                    ));
                }
            }
            use crate::aom_scale::generic::yv12config::{
                aom_alloc_frame_buffer as alloc_fb, aom_copy_metadata_to_frame_buffer as copy_md,
                aom_free_frame_buffer as free_fb, aom_realloc_frame_buffer as realloc_fb,
            };
            use crate::aom_scale::generic::yv12extend::{
                aom_extend_frame_borders_c as ext_bdr, aom_yv12_copy_frame_c as copy_fr,
            };
            let (cm, src, dst, pool) = (self.cm, self.src, self.dst, self.pool);
            let (zfb, zp, cp, bp) = (nm(), nm(), &raw mut self.st.copy_buf, AOM_BORDER_IN_PIXELS);
            use super::av1_upscale_normative_rows as up_rows;
            use crate::aom_dsp::aom_convolve::aom_scaled_2d_c as s2d;
            let sc_prep = match &op {
                FrameFfi::ScaleTile(t, f) => {
                    let u = usize::from(t.plane > 0);
                    let (ss, ds) = (self.st.src_st[u] as isize, self.st.dst_st[u] as isize);
                    let so = t.src_y as isize * ss + t.src_x as isize;
                    let doff = t.dst_y as isize * ds + t.dst_x as isize;
                    Some((
                        *f as usize,
                        self.st.src_bufs[t.plane].wrapping_offset(so),
                        ss,
                        self.st.dst_bufs[t.plane].wrapping_offset(doff),
                        ds,
                        t.subpixel_x,
                        t.x_step_q4,
                        t.subpixel_y,
                        t.y_step_q4,
                        t.w,
                        t.h,
                    ))
                }
                _ => None,
            };
            let ac = match &op {
                FrameFfi::ReallocDst(c)
                | FrameFfi::AllocCopyBuf(c)
                | FrameFfi::SuperresRealloc(c, _) => (c.w, c.h, c.sx, c.sy, c.hb, c.b, c.al, c.ap),
                _ => (0, 0, 0, 0, 0, 0, 0, false),
            };
            let (w, h, sx, sy, hb, b, al, ap) = ac;
            fn assert_copy_geom(
                s: ([i32; 2], [i32; 2], i32),
                d: ([i32; 2], [i32; 2], i32),
                n: i32,
            ) {
                assert!(
                    s.0[0] == d.0[0]
                        && s.1[0] == d.1[0]
                        && (s.2 & YV12_FLAG_HIGHBITDEPTH) == (d.2 & YV12_FLAG_HIGHBITDEPTH)
                        && (n <= 1 || (s.0[1] == d.0[1] && s.1[1] == d.1[1]))
                );
            }
            fn validate_upscale(u: (*mut u8, i32, *mut u8, i32, i32, i32)) {
                assert!(!u.0.is_null() && !u.2.is_null() && u.4 <= u.5);
            }
            let needs_cf = matches!(
                op,
                FrameFfi::CopyFrameToCopyBuf(_)
                    | FrameFfi::SuperresRealloc(..)
                    | FrameFfi::UpscaleCurFramePlane(_)
                    | FrameFfi::ExtendCurFrameAndFreeCopy(_)
            );
            let is_nonnorm = matches!(op, FrameFfi::NonnormPlane(_));
            enum FLeaf {
                Scale,
                ExtDst(i32),
                TileCol(i32),
                ReallocDst,
                DstGeom,
                CopyMd,
                AllocCp,
                CopyFr(i32),
                PoolLock(bool),
                PoolRel,
                PoolRealloc,
                CopyCfg(bool),
                AllocFts,
                FtsC0,
                UpPlane(i32),
                ExtFree(i32),
                Err(&'static core::ffi::CStr),
                Plane(bool),
            }
            enum FOut<'a> {
                Unit,
                I(i32),
                Res(FrameRes<'a>),
                Dg((YBufGeom, bool, bool)),
            }
            fn fi_int(o: FOut<'_>) -> i32 {
                match o {
                    FOut::I(v) => v,
                    _ => unreachable!(),
                }
            }
            fn fi_res(o: FOut<'_>) -> FrameRes<'_> {
                match o {
                    FOut::Res(r) => r,
                    _ => unreachable!(),
                }
            }
            fn run_frame_ffi<'a>(
                op: FrameFfi,
                hbd_plane: bool,
                mut f: impl FnMut(FLeaf) -> FOut<'a>,
            ) -> (
                FrameRes<'a>,
                Option<(YBufGeom, bool, bool)>,
                Option<bool>,
                bool,
            ) {
                let (mut res, mut dg, mut ok, mut freed) = (FrameRes::Unit, None, None, false);
                match op {
                    FrameFfi::ScaleTile(..) => _ = f(FLeaf::Scale),
                    FrameFfi::ExtendBorders(n) => _ = f(FLeaf::ExtDst(n)),
                    FrameFfi::TileColRange(j) => res = fi_res(f(FLeaf::TileCol(j))),
                    FrameFfi::ReallocDst(_) => {
                        let rc = fi_int(f(FLeaf::ReallocDst));
                        if rc == 0 {
                            if let FOut::Dg(g) = f(FLeaf::DstGeom) {
                                dg = Some(g);
                            }
                        }
                        res = FrameRes::Int(rc);
                    }
                    FrameFfi::CopyMetadata => res = FrameRes::Int(fi_int(f(FLeaf::CopyMd))),
                    FrameFfi::AllocCopyBuf(_) => {
                        let rc = fi_int(f(FLeaf::AllocCp));
                        ok = Some(rc == 0);
                        res = FrameRes::Int(rc);
                    }
                    FrameFfi::CopyFrameToCopyBuf(n) => res = fi_res(f(FLeaf::CopyFr(n))),
                    FrameFfi::SuperresRealloc(_, true) => {
                        f(FLeaf::PoolLock(true));
                        let e = if fi_int(f(FLeaf::PoolRel)) != 0 {
                            1
                        } else if fi_int(f(FLeaf::PoolRealloc)) != 0 {
                            2
                        } else {
                            0
                        };
                        f(FLeaf::PoolLock(false));
                        res = if e != 0 {
                            FrameRes::Int(e)
                        } else {
                            fi_res(f(FLeaf::FtsC0))
                        };
                    }
                    FrameFfi::SuperresRealloc(_, false) => {
                        f(FLeaf::CopyCfg(true));
                        let rc = fi_int(f(FLeaf::AllocFts));
                        if rc == 0 {
                            f(FLeaf::CopyCfg(false));
                        }
                        res = if rc != 0 {
                            FrameRes::Int(1)
                        } else {
                            fi_res(f(FLeaf::FtsC0))
                        };
                    }
                    FrameFfi::UpscaleCurFramePlane(i) => _ = f(FLeaf::UpPlane(i)),
                    FrameFfi::ExtendCurFrameAndFreeCopy(n) => {
                        f(FLeaf::ExtFree(n));
                        freed = true;
                    }
                    FrameFfi::InternalError(m) => _ = f(FLeaf::Err(m)),
                    FrameFfi::NonnormPlane(_) | FrameFfi::UpscaleTile(_) => {
                        res = fi_res(f(FLeaf::Plane(hbd_plane)));
                    }
                }
                (res, dg, ok, freed)
            }
            let (hbd_p, mut tc) = (
                plane_prep.is_some_and(|p| p.0),
                TileInfo {
                    mi_row_start: 0,
                    mi_row_end: 0,
                    mi_col_start: 0,
                    mi_col_end: 0,
                    tile_row: 0,
                    tile_col: 0,
                },
            );
            let (s_p, d_p, br_p, bd_p) = match plane_prep {
                Some((_, s, d, br, bd)) => (s, d, br, bd),
                None => ((np(), 0, 0, 0), (nm(), 0, 0, 0), (0, 0), 8),
            };
            let s16 = (
                if is_nonnorm {
                    CONVERT_TO_SHORTPTR(s_p.0)
                } else {
                    s_p.0.cast()
                },
                s_p.1,
                s_p.2,
                s_p.3,
            );
            let d16 = (
                if is_nonnorm {
                    CONVERT_TO_SHORTPTR(d_p.0)
                } else {
                    d_p.0.cast()
                },
                d_p.1,
                d_p.2,
                d_p.3,
            );
            use FLeaf as L;
            use FOut as O;
            fn unit_out(_: ()) -> FOut<'static> {
                FOut::Unit
            }
            let (x, y, q) = (sx, sy, ap);
            let (s0, s1, s2, s3, s4, s5, s6, s7, s8, s9, s10) =
                sc_prep.unwrap_or((0, nm(), 0, nm(), 0, 0, 0, 0, 0, 0, 0));
            let (br, bd) = (br_p, bd_p);
            fn mk_p16<'a>(p: PlaneIo<'a, u16>, s: (i32, i32), d: (i32, i32)) -> FOut<'a> {
                FOut::Res(FrameRes::Plane16(p, s.1, s.0, d.1, d.0))
            }
            fn mk_p8<'a>(p: PlaneIo<'a, u8>, s: (i32, i32), d: (i32, i32)) -> FOut<'a> {
                FOut::Res(FrameRes::Plane8(p, s.1, s.0, d.1, d.0))
            }
            let (sd, dd) = ((s_p.2, s_p.3), (d_p.2, d_p.3));
            // SAFETY: required `cm`/`src`/`dst`/`pool`/plane pointers, overflow-checked source and
            // destination extents (including tap borders for `ScaleTile` and `UpscaleTile`),
            // tile/plane/filter indices, and `copy_buf` allocation state were validated above;
            // `CopyFrameToCopyBuf` and `UpscaleCurFramePlane` also validate matching geometry.
            let (res, dst_g, alloc_ok, freed_copy) = unsafe {
                let cf = if needs_cf {
                    assert!(!(*cm).cur_frame.is_null());
                    (*cm).cur_frame
                } else {
                    nm()
                };
                let fts = if needs_cf { &raw mut (*cf).buf } else { nm() };
                let fb = if needs_cf {
                    &raw mut (*cf).raw_frame_buffer
                } else {
                    nm()
                };
                let (pc, pp) = if !pool.is_null() {
                    ((*pool).get_fb_cb, (*pool).cb_priv)
                } else {
                    (None, nm())
                };
                let k = av1_interp_filter_params_list[s0].filter_ptr.cast();
                run_frame_ffi(op, hbd_p, |l| match l {
                    L::Scale => unit_out(s2d(s1, s2, s3, s4, k, s5, s6, s7, s8, s9, s10)),
                    L::ExtDst(n) => unit_out(ext_bdr(dst, n)),
                    L::TileCol(j) => {
                        av1_tile_set_col(&raw mut tc, cm, j);
                        O::Res(FrameRes::Pair(tc.mi_col_start, tc.mi_col_end))
                    }
                    L::ReallocDst => {
                        O::I(realloc_fb(dst, w, h, x, y, hb, b, al, zfb, None, zp, q, 0))
                    }
                    L::DstGeom => O::Dg(ybuf_g!(dst)),
                    L::CopyMd => O::I(copy_md(dst, (*src).metadata)),
                    L::AllocCp => O::I(alloc_fb(cp, w, h, x, y, hb, bp, al, false, 0)),
                    L::CopyFr(n) => {
                        let (a, b) = (&*fts, &*cp);
                        assert_copy_geom(
                            (a.c2rust_unnamed.widths, a.c2rust_unnamed_0.heights, a.flags),
                            (b.c2rust_unnamed.widths, b.c2rust_unnamed_0.heights, b.flags),
                            n,
                        );
                        copy_fr(fts, cp, n);
                        O::Res(ybuf_c0!(cp))
                    }
                    L::PoolLock(true) => unit_out(lock_buffer_pool(pool)),
                    L::PoolLock(false) => unit_out(unlock_buffer_pool(pool)),
                    L::PoolRel => O::I((*pool).release_fb_cb.unwrap()(pp, fb)),
                    L::PoolRealloc => {
                        O::I(realloc_fb(fts, w, h, x, y, hb, bp, al, fb, pc, pp, q, 0))
                    }
                    L::CopyCfg(true) => unit_out(copy_buffer_config_safe(&*fts, &mut *cp)),
                    L::CopyCfg(false) => unit_out(copy_buffer_config_safe(&*cp, &mut *fts)),
                    L::AllocFts => O::I(alloc_fb(fts, w, h, x, y, hb, bp, al, q, 0)),
                    L::FtsC0 => O::Res(ybuf_c0!(fts)),
                    L::UpPlane(i) => {
                        let (a, b, v) = (&*cp, &*fts, usize::from(i > 0));
                        let u = (
                            a.c2rust_unnamed_4.buffers[i as usize],
                            a.c2rust_unnamed_3.strides[v],
                            b.c2rust_unnamed_4.buffers[i as usize],
                            b.c2rust_unnamed_3.strides[v],
                            a.c2rust_unnamed_2.crop_heights[v],
                            b.c2rust_unnamed_2.crop_heights[v],
                        );
                        validate_upscale(u);
                        up_rows(cm, u.0, u.1, u.2, u.3, i, u.4);
                        O::Unit
                    }
                    L::ExtFree(n) => unit_out((ext_bdr(fts, n), free_fb(cp)).0),
                    L::Err(m) => unit_out(aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        m.as_ptr(),
                    )),
                    L::Plane(true) => mk_p16(PlaneIo::new(s16, d16, br, bd), sd, dd),
                    L::Plane(false) => mk_p8(PlaneIo::new(s_p, d_p, br, 8), sd, dd),
                })
            };
            if let Some(dg) = dst_g {
                self.update_dst_geom(dg);
            }
            if let Some(ok) = alloc_ok {
                self.st.copy_buf_allocated = ok;
            }
            if freed_copy {
                self.st.copy_buf_allocated = false;
            }
            res
        }
    }
}

fn resize_plane_to_half_safe(
    io: &mut raw_resize::PlaneIo<'_, u8>,
    height: i32,
    width: i32,
    height2: i32,
    width2: i32,
) -> bool {
    if height <= 0 || width <= 0 || height2 <= 0 || width2 <= 0 {
        return true;
    }
    let (h, w, h2, w2) = (
        height as usize,
        width as usize,
        height2 as usize,
        width2 as usize,
    );
    let out_cap = ((height + 1) / 2).max(height2) as usize;
    let (Some(mut intbuf), Some(mut arrbuf), Some(mut arrbuf2)) = (
        try_alloc_vec::<u8>(w2 * h),
        try_alloc_vec::<u8>(h),
        try_alloc_vec::<u8>(out_cap),
    ) else {
        return false;
    };
    let horz_out = ((width + 1) / 2) as usize;
    for i in 0..h {
        let in_row = io
            .exec(raw_resize::PlaneOp::ReadRow {
                y: i,
                col_off: 0,
                len: w,
            })
            .expect("row");
        down2_symeven_init_slice(in_row, &mut intbuf[i * w2..i * w2 + horz_out], 0, 8);
    }
    for col in 0..w2 {
        for r in 0..h {
            arrbuf[r] = intbuf[r * w2 + col];
        }
        down2_symeven_init_slice(&arrbuf, &mut arrbuf2, 0, 8);
        io.exec(raw_resize::PlaneOp::WriteCol {
            col,
            vals: &arrbuf2[..h2],
        });
    }
    true
}

fn resize_vert_dir_safe(
    io: &mut raw_resize::PlaneIo<'_, u8>,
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
    for col in start_col as usize..w2 {
        for r in 0..h {
            let row = io
                .exec(raw_resize::PlaneOp::ReadRow {
                    y: r,
                    col_off: col as isize,
                    len: 1,
                })
                .expect("row");
            arrbuf[r] = row[0];
        }
        down2_symeven_init_slice(&arrbuf, &mut arrbuf2, 0, 8);
        io.exec(raw_resize::PlaneOp::WriteCol {
            col,
            vals: &arrbuf2[..h2],
        });
    }
    true
}

fn resize_horz_dir_safe(io: &mut raw_resize::PlaneIo<'_, u8>, height: i32, filtered_length: i32) {
    if height <= 0 || filtered_length <= 0 {
        return;
    }
    let fl = filtered_length as usize;
    let out_len = ((filtered_length + 1) / 2) as usize;
    let mut out_row = vec![0u8; out_len];
    for i in 0..height as usize {
        let in_row = io
            .exec(raw_resize::PlaneOp::ReadRow {
                y: i,
                col_off: 0,
                len: fl,
            })
            .expect("row");
        down2_symeven_init_slice(in_row, &mut out_row, 0, 8);
        io.exec(raw_resize::PlaneOp::WriteRow {
            y: i,
            vals: &out_row,
        });
    }
}

#[inline]
fn down2_symeven_init_slice<T: ResizePixel>(
    input: &[T],
    output: &mut [T],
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
        output[out_idx] = T::clip(sum >> FILTER_BITS, bd);
        out_idx += 1;
        i += 2;
    }
}

fn resize_plane_safe<T: ResizePixel>(
    io: &mut raw_resize::PlaneIo<'_, T>,
    height: i32,
    width: i32,
    height2: i32,
    width2: i32,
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
    let (h, w, h2, w2) = (
        height as usize,
        width as usize,
        height2 as usize,
        width2 as usize,
    );
    let tmp_len = w.max(h);
    let (Some(mut intbuf), Some(mut tmpbuf), Some(mut arrbuf), Some(mut arrbuf2)) = (
        try_alloc_vec::<T>(w2 * h),
        try_alloc_vec::<T>(tmp_len),
        try_alloc_vec::<T>(h),
        try_alloc_vec::<T>(h2),
    ) else {
        return false;
    };
    for i in 0..h {
        let in_row = io
            .exec(raw_resize::PlaneOp::ReadRow {
                y: i,
                col_off: 0,
                len: w,
            })
            .expect("row");
        resize_multistep_slice(in_row, &mut intbuf[i * w2..(i + 1) * w2], &mut tmpbuf, bd);
    }
    for col in 0..w2 {
        for r in 0..h {
            arrbuf[r] = intbuf[r * w2 + col];
        }
        resize_multistep_slice(&arrbuf, &mut arrbuf2, &mut tmpbuf, bd);
        io.exec(raw_resize::PlaneOp::WriteCol {
            col,
            vals: &arrbuf2,
        });
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn upscale_normative_rect_safe<T: ResizePixel>(
    io: &mut raw_resize::PlaneIo<'_, T>,
    height: i32,
    width: i32,
    height2: i32,
    width2: i32,
    x_step_qn: i32,
    x0_qn: i32,
    pad_left: i32,
    pad_right: i32,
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
    if pad_left == 0 && pad_right == 0 {
        io.exec(raw_resize::PlaneOp::ConvolveAll { x0_qn, x_step_qn });
        return true;
    }
    let border_cols = (UPSCALE_NORMATIVE_TAPS / 2 + 1) as usize;
    let w = width as usize;
    let Some(mut row_buf) = try_alloc_vec::<T>(w + 2 * border_cols) else {
        return false;
    };
    for y in 0..height as usize {
        let mid = io
            .exec(raw_resize::PlaneOp::ReadRow {
                y,
                col_off: 0,
                len: w,
            })
            .expect("row");
        row_buf[border_cols..border_cols + w].copy_from_slice(mid);
        let (first, last) = (mid[0], mid[w - 1]);
        if pad_left != 0 {
            row_buf[..border_cols].fill(first);
        } else {
            let left = io
                .exec(raw_resize::PlaneOp::ReadRow {
                    y,
                    col_off: -(border_cols as isize),
                    len: border_cols,
                })
                .expect("left");
            row_buf[..border_cols].copy_from_slice(left);
        }
        if pad_right != 0 {
            row_buf[border_cols + w..].fill(last);
        } else {
            let right = io
                .exec(raw_resize::PlaneOp::ReadRow {
                    y,
                    col_off: w as isize,
                    len: border_cols,
                })
                .expect("right");
            row_buf[border_cols + w..].copy_from_slice(right);
        }
        io.exec(raw_resize::PlaneOp::ConvolveRow {
            y,
            padded: &row_buf,
            left_pad: border_cols - 1,
            x0_qn,
            x_step_qn,
        });
    }
    true
}

#[derive(Clone, Copy, Default)]
struct ScalePlaneDims {
    src_w: i32,
    src_h: i32,
    dst_w: i32,
    dst_h: i32,
}

#[derive(Clone, Copy)]
struct ScaleTileCall {
    plane: usize,
    src_x: i32,
    src_y: i32,
    dst_x: i32,
    dst_y: i32,
    subpixel_x: i32,
    x_step_q4: i32,
    subpixel_y: i32,
    y_step_q4: i32,
    w: i32,
    h: i32,
}

fn resize_and_extend_frame_safe(
    io: &mut raw_resize::FrameIo,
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
    let planes = num_planes.min(3) as usize;
    for plane in 0..planes {
        let p = io.plane_dims(plane);
        let x_step = 16 * p.src_w / p.dst_w;
        let y_step = 16 * p.src_h / p.dst_h;
        let mut y = 0;
        while y < p.dst_h {
            let y_q4 = if p.src_h == p.dst_h {
                0
            } else {
                y * 16 * p.src_h / p.dst_h + phase_scaler
            };
            let work_h = 16.min(p.dst_h - y);
            let src_y = y * p.src_h / p.dst_h;
            let mut x = 0;
            while x < p.dst_w {
                let x_q4 = if p.src_w == p.dst_w {
                    0
                } else {
                    x * 16 * p.src_w / p.dst_w + phase_scaler
                };
                let work_w = 16.min(p.dst_w - x);
                io.ffi(raw_resize::FrameFfi::ScaleTile(
                    ScaleTileCall {
                        plane,
                        src_x: x * p.src_w / p.dst_w,
                        src_y,
                        dst_x: x,
                        dst_y: y,
                        subpixel_x: x_q4 & 0xf,
                        x_step_q4: x_step,
                        subpixel_y: y_q4 & 0xf,
                        y_step_q4: y_step,
                        w: work_w,
                        h: work_h,
                    },
                    filter,
                ));
                x += 16;
            }
            y += 16;
        }
    }
    io.ffi(raw_resize::FrameFfi::ExtendBorders(num_planes));
}

fn resize_and_extend_frame_nonnormative_safe(
    io: &mut raw_resize::FrameIo,
    num_planes: i32,
) -> bool {
    for plane in 0..num_planes.min(3) as usize {
        match io.nonnorm_plane(plane) {
            raw_resize::FrameRes::Plane16(mut pio, sh, sw, dh, dw) => {
                let bd = pio.bit_depth();
                let _ = resize_plane_safe(&mut pio, sh, sw, dh, dw, bd);
            }
            raw_resize::FrameRes::Plane8(mut pio, sh, sw, dh, dw) => {
                if !resize_plane_safe(&mut pio, sh, sw, dh, dw, 8) {
                    return false;
                }
            }
            _ => unreachable!(),
        }
    }
    io.ffi(raw_resize::FrameFfi::ExtendBorders(num_planes));
    true
}

#[derive(Clone, Copy)]
struct UpscaleTileJob {
    downscaled_x0: i32,
    src_width: i32,
    upscaled_x0: i32,
    dst_width: i32,
    x_step_qn: i32,
    x0_qn: i32,
    pad_left: i32,
    pad_right: i32,
}

fn upscale_normative_rows_safe(io: &mut raw_resize::FrameIo, plane: i32) {
    let m = io.meta();
    let is_uv = plane > 0;
    let ss_x = i32::from(is_uv && m.ss_x != 0);
    let downscaled_plane_width = (m.width + ((1 << ss_x) >> 1)) >> ss_x;
    let upscaled_plane_width = (m.sr_width + ((1 << ss_x) >> 1)) >> ss_x;
    let superres_denom = i32::from(m.sr_denom);
    let x_step_qn = av1_get_upscale_convolve_step(downscaled_plane_width, upscaled_plane_width);
    let mut x0_qn =
        get_upscale_convolve_x0(downscaled_plane_width, upscaled_plane_width, x_step_qn);
    for j in 0..m.tile_cols {
        let raw_resize::FrameRes::Pair(mi_col_start, mi_col_end) =
            io.ffi(raw_resize::FrameFfi::TileColRange(j))
        else {
            unreachable!()
        };
        let downscaled_x0 = mi_col_start << (MI_SIZE_LOG2 - ss_x);
        let downscaled_x1 = mi_col_end << (MI_SIZE_LOG2 - ss_x);
        let src_width = downscaled_x1 - downscaled_x0;
        let upscaled_x0 = downscaled_x0 * superres_denom / SCALE_NUMERATOR;
        let upscaled_x1 = if j == m.tile_cols - 1 {
            upscaled_plane_width
        } else {
            downscaled_x1 * superres_denom / SCALE_NUMERATOR
        };
        let dst_width = upscaled_x1 - upscaled_x0;
        let job = UpscaleTileJob {
            downscaled_x0,
            src_width,
            upscaled_x0,
            dst_width,
            x_step_qn,
            x0_qn,
            pad_left: i32::from(j == 0),
            pad_right: i32::from(j == m.tile_cols - 1),
        };
        let ok = match io.upscale_tile(job) {
            raw_resize::FrameRes::Plane16(mut pio, r, sw, r2, dw) => upscale_normative_rect_safe(
                &mut pio,
                r,
                sw,
                r2,
                dw,
                job.x_step_qn,
                job.x0_qn,
                job.pad_left,
                job.pad_right,
            ),
            raw_resize::FrameRes::Plane8(mut pio, r, sw, r2, dw) => upscale_normative_rect_safe(
                &mut pio,
                r,
                sw,
                r2,
                dw,
                job.x_step_qn,
                job.x0_qn,
                job.pad_left,
                job.pad_right,
            ),
            _ => unreachable!(),
        };
        if !ok {
            io.ffi(raw_resize::FrameFfi::InternalError(
                c"Error upscaling frame",
            ));
        }
        x0_qn += dst_width * x_step_qn - (src_width << RS_SCALE_SUBPEL_BITS);
    }
}

#[allow(clippy::too_many_arguments)]
fn realloc_and_scale_safe(
    io: &mut raw_resize::FrameIo,
    filter: InterpFilter,
    phase: i32,
    use_optimized_scaler: bool,
    for_psnr: bool,
    border_in_pixels: i32,
    alloc_pyramid: bool,
) -> bool {
    let m = io.meta();
    let (scaled_w, scaled_h) = if for_psnr {
        (m.sr_width, m.sr_height)
    } else {
        (m.width, m.height)
    };
    if scaled_w == m.src_y_w && scaled_h == m.src_y_h {
        return false;
    }
    let raw_resize::FrameRes::Int(rc) =
        io.ffi(raw_resize::FrameFfi::ReallocDst(raw_resize::AllocCfg {
            w: scaled_w,
            h: scaled_h,
            sx: m.ss_x,
            sy: m.ss_y,
            hb: m.use_hbd,
            b: border_in_pixels,
            al: m.byte_alignment,
            ap: alloc_pyramid,
        }))
    else {
        unreachable!()
    };
    if rc != 0 {
        io.ffi(raw_resize::FrameFfi::InternalError(
            c"Failed to allocate scaled buffer",
        ));
    }
    let (dst_uv_w, dst_uv_h) = io.dst_uv_dims();
    let mut has_opt = av1_has_optimized_scaler(m.src_y_w, m.src_y_h, scaled_w, scaled_h);
    if m.num_planes > 1 {
        has_opt = has_opt && av1_has_optimized_scaler(m.src_uv_w, m.src_uv_h, dst_uv_w, dst_uv_h);
    }
    if use_optimized_scaler && has_opt && m.bit_depth as u32 == AOM_BITS_8 as u32 {
        resize_and_extend_frame_safe(io, filter, phase, m.num_planes);
    } else if !resize_and_extend_frame_nonnormative_safe(io, m.num_planes) {
        io.ffi(raw_resize::FrameFfi::InternalError(
            c"Failed to allocate buffers during resize",
        ));
    }
    if m.src_has_metadata {
        let raw_resize::FrameRes::Int(mc) = io.ffi(raw_resize::FrameFfi::CopyMetadata) else {
            unreachable!()
        };
        if mc != 0 {
            io.ffi(raw_resize::FrameFfi::InternalError(
                c"Failed to copy source metadata to scaled frame",
            ));
        }
    }
    true
}

fn superres_upscale_safe(io: &mut raw_resize::FrameIo, alloc_pyramid: bool) {
    let m = io.meta();
    if m.width == m.sr_width {
        return;
    }
    let aligned_w = (m.width + 7) & !7;
    let raw_resize::FrameRes::Int(rc) =
        io.ffi(raw_resize::FrameFfi::AllocCopyBuf(raw_resize::AllocCfg {
            w: aligned_w,
            h: m.height,
            sx: m.ss_x,
            sy: m.ss_y,
            hb: m.use_hbd,
            b: AOM_BORDER_IN_PIXELS,
            al: m.byte_alignment,
            ap: false,
        }))
    else {
        unreachable!()
    };
    if rc != 0 {
        io.ffi(raw_resize::FrameFfi::InternalError(
            c"Failed to allocate copy buffer for superres upscaling",
        ));
    }
    let raw_resize::FrameRes::Pair(copy_y_w, copy_y_h) =
        io.ffi(raw_resize::FrameFfi::CopyFrameToCopyBuf(m.num_planes))
    else {
        unreachable!()
    };
    c_assert!(
        copy_y_w == aligned_w,
        c"copy_buffer.y_crop_width == aligned_width",
        c"upstream/aom/av1/common/resize.c",
        1341,
        c"av1_superres_upscale"
    );
    c_assert!(
        copy_y_h == m.height,
        c"copy_buffer.y_crop_height == cm->height",
        c"upstream/aom/av1/common/resize.c",
        1342,
        c"av1_superres_upscale"
    );
    let sr_cfg = raw_resize::AllocCfg {
        w: m.sr_width,
        h: m.sr_height,
        sx: m.ss_x,
        sy: m.ss_y,
        hb: m.use_hbd,
        b: AOM_BORDER_IN_PIXELS,
        al: m.byte_alignment,
        ap: alloc_pyramid,
    };
    let (frame_y_w, frame_y_h) =
        match io.ffi(raw_resize::FrameFfi::SuperresRealloc(sr_cfg, m.has_pool)) {
            raw_resize::FrameRes::Pair(w, h) => (w, h),
            raw_resize::FrameRes::Int(1) if m.has_pool => {
                io.ffi(raw_resize::FrameFfi::InternalError(
                    c"Failed to free current frame buffer before superres upscaling",
                ));
                unreachable!()
            }
            _ if m.has_pool => {
                io.ffi(raw_resize::FrameFfi::InternalError(
                    c"Failed to allocate current frame buffer for superres upscaling",
                ));
                unreachable!()
            }
            _ => {
                io.ffi(raw_resize::FrameFfi::InternalError(
                    c"Failed to reallocate current frame buffer for superres upscaling",
                ));
                unreachable!()
            }
        };
    c_assert!(
        frame_y_w == m.sr_width,
        c"frame_to_show->y_crop_width == cm->superres_upscaled_width",
        c"upstream/aom/av1/common/resize.c",
        1395,
        c"av1_superres_upscale"
    );
    c_assert!(
        frame_y_h == m.sr_height,
        c"frame_to_show->y_crop_height == cm->superres_upscaled_height",
        c"upstream/aom/av1/common/resize.c",
        1396,
        c"av1_superres_upscale"
    );
    c_assert!(
        frame_y_w != m.width,
        c"frame_to_show->y_crop_width != cm->width",
        c"upstream/aom/av1/common/resize.c",
        1399,
        c"av1_superres_upscale"
    );
    for i in 0..m.num_planes {
        io.ffi(raw_resize::FrameFfi::UpscaleCurFramePlane(i));
    }
    io.ffi(raw_resize::FrameFfi::ExtendCurFrameAndFreeCopy(
        m.num_planes,
    ));
}

// SAFETY: caller guarantees `intbuf` covers `height` readable rows of `width2`
// `u8` samples, and `output` covers `height2` writable (possibly uninitialized)
// rows of `width2` `u8` samples at `out_stride` (at columns `start_col..width2`)
// not aliasing `intbuf`.
pub unsafe extern "C-unwind" fn av1_resize_vert_dir_c(
    ib: *mut u8,
    out: *mut u8,
    os: i32,
    h: i32,
    h2: i32,
    w2: i32,
    sc: i32,
) -> bool {
    let mut io = raw_resize::PlaneIo::new((ib, w2, w2, h), (out, os, w2, h2), (0, 0), 8);
    resize_vert_dir_safe(&mut io, h, h2, w2, sc)
}

// SAFETY: caller guarantees `input` covers `height` readable rows of
// `filtered_length` `u8` at `in_stride`, and `intbuf` covers `height` writable
// rows of `width2` `u8` at stride `width2` not aliasing `input`.
pub unsafe extern "C-unwind" fn av1_resize_horz_dir_c(
    inp: *const u8,
    is_: i32,
    ib: *mut u8,
    h: i32,
    fl: i32,
    w2: i32,
) {
    let mut io = raw_resize::PlaneIo::new((inp, is_, fl, h), (ib, w2, w2, h), (0, 0), 8);
    resize_horz_dir_safe(&mut io, h, fl);
}

// SAFETY: caller guarantees `input` covers `height x width` readable `u8` at
// `in_stride` and `output` covers `height2 x width2` writable `u8` at
// `out_stride` not aliasing `input`.
pub unsafe extern "C-unwind" fn av1_resize_plane_to_half(
    inp: *const u8,
    h: i32,
    w: i32,
    is_: i32,
    out: *mut u8,
    h2: i32,
    w2: i32,
    os: i32,
) -> bool {
    let mut io = raw_resize::PlaneIo::new((inp, is_, w, h), (out, os, w2, h2), (0, 0), 8);
    resize_plane_to_half_safe(&mut io, h, w, h2, w2)
}

pub extern "C-unwind" fn should_resize_by_half(
    height: i32,
    width: i32,
    height2: i32,
    width2: i32,
) -> bool {
    get_down2_length(width, 1) == width2 && get_down2_length(height, 1) == height2
}

// SAFETY: caller guarantees `input` and `output` cover `height x width` readable
// and `height2 x width2` writable `u8` samples at `in_stride`/`out_stride`
// without aliasing.
pub unsafe extern "C-unwind" fn av1_resize_plane(
    inp: *const u8,
    h: i32,
    w: i32,
    is_: i32,
    out: *mut u8,
    h2: i32,
    w2: i32,
    os: i32,
) -> bool {
    let mut io = raw_resize::PlaneIo::new((inp, is_, w, h), (out, os, w2, h2), (0, 0), 8);
    resize_plane_safe(&mut io, h, w, h2, w2, 8)
}

// SAFETY: caller guarantees `src` and `dst` point to valid initialized
// `YV12_BUFFER_CONFIG` buffers with sufficient borders for `aom_scaled_2d_c`
// and `aom_extend_frame_borders_c`, and `filter` is `BILINEAR`,
// `EIGHTTAP_SMOOTH`, or `EIGHTTAP_REGULAR`.
pub unsafe extern "C-unwind" fn av1_resize_and_extend_frame_c(
    src: *const YV12_BUFFER_CONFIG,
    dst: *mut YV12_BUFFER_CONFIG,
    f: InterpFilter,
    ps: i32,
    np_c: i32,
) {
    use raw_resize as rr;
    let mut io = rr::FrameIo::new(rr::f_sd(src, dst), rr::EMPTY_ROWS, np_c as _, None);
    resize_and_extend_frame_safe(&mut io, f, ps, np_c);
}

// SAFETY: caller guarantees `src` and `dst` point to valid initialized
// `YV12_BUFFER_CONFIG` buffers matching bit depth `bd` and `num_planes`.
pub unsafe extern "C-unwind" fn av1_resize_and_extend_frame_nonnormative(
    src: *const YV12_BUFFER_CONFIG,
    dst: *mut YV12_BUFFER_CONFIG,
    bd: i32,
    np_c: i32,
) -> bool {
    use raw_resize as rr;
    let mut io = rr::FrameIo::new(rr::f_sd(src, dst), rr::EMPTY_ROWS, np_c as _, Some(bd));
    resize_and_extend_frame_nonnormative_safe(&mut io, np_c)
}

// SAFETY: caller guarantees `cm` and `(*cm).seq_params` are valid, `src` covers
// `rows` readable downscaled rows for `plane` at `src_stride` (including at least
// `UPSCALE_NORMATIVE_TAPS / 2 + 1` readable right-border samples beyond
// `cm.mi_params.mi_cols << (MI_SIZE_LOG2 - ss_x)` when multiple tile columns exist),
// and `dst` covers `rows` writable upscaled rows at `dst_stride` not aliasing `src`.
// The rows can be longer than `dst_stride`; the last one has to end inside `dst`.
pub unsafe extern "C-unwind" fn av1_upscale_normative_rows(
    cm: *const AV1_COMMON,
    s: *const u8,
    ss: i32,
    d: *mut u8,
    ds: i32,
    p: i32,
    r: i32,
) {
    let mut io = raw_resize::FrameIo::new(raw_resize::f_cm(cm), (s, ss, d, ds, r, p), 3, None);
    upscale_normative_rows_safe(&mut io, p);
}

// SAFETY: caller guarantees `cm`, `unscaled`, and `scaled` are valid pointers
// with `cm.error` initialized for error reporting.
pub unsafe extern "C-unwind" fn av1_realloc_and_scale_if_required(
    cm: *mut AV1_COMMON,
    un: *mut YV12_BUFFER_CONFIG,
    sc: *mut YV12_BUFFER_CONFIG,
    f: InterpFilter,
    ph: i32,
    opt: bool,
    psnr: bool,
    bdr: i32,
    ap: bool,
) -> *mut YV12_BUFFER_CONFIG {
    use raw_resize as rr;
    let mut io = rr::FrameIo::new(rr::f_csd(cm, un, sc), rr::EMPTY_ROWS, 3, None);
    realloc_and_scale_safe(&mut io, f, ph, opt, psnr, bdr, ap)
        .then_some(sc)
        .unwrap_or(un)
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
    use raw_resize as rr;
    let mut io = rr::FrameIo::new(rr::f_cp(cm, pool), rr::EMPTY_ROWS, 3, None);
    superres_upscale_safe(&mut io, alloc_pyramid);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A denominator alone does not scale a frame: widths up to 16 stay as they are.
    #[test]
    fn superres_does_not_scale_a_frame_of_the_minimum_width() {
        for (upscaled, denominator, width) in [
            (64, 8, 64),
            (64, 10, 51),
            (17, 10, 16),
            (16, 10, 16),
            (16, 16, 16),
            (9, 16, 9),
        ] {
            let (mut w, mut h) = (upscaled, 32);
            // SAFETY: both are valid writable `i32` locals.
            unsafe { av1_calculate_scaled_superres_size(&raw mut w, &raw mut h, denominator) };
            assert_eq!((w, h), (width, 32), "{upscaled} / {denominator}");
            assert_eq!(superres_scaled(w, upscaled), width != upscaled);
        }
    }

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
            // and `pad_right = 1` ensure `upscale_normative_rect_safe` does not read past `0..SRC_W`
            // or mutate `src16`.
            unsafe {
                let mut resize_io = raw_resize::PlaneIo::<u16>::new(
                    (
                        src16.as_ptr(),
                        SRC_STRIDE as i32,
                        SRC_W as i32,
                        SRC_H as i32,
                    ),
                    (
                        dst16.as_mut_ptr().cast(),
                        DST_STRIDE as i32,
                        DST_W as i32,
                        DST_H as i32,
                    ),
                    (0, 0),
                    bd,
                );
                assert!(resize_plane_safe(
                    &mut resize_io,
                    SRC_H as i32,
                    SRC_W as i32,
                    DST_H as i32,
                    DST_W as i32,
                    bd,
                ));
                let mut up_io = raw_resize::PlaneIo::<u16>::new(
                    (
                        src16.as_ptr(),
                        SRC_STRIDE as i32,
                        SRC_W as i32,
                        SRC_H as i32,
                    ),
                    (up16.as_mut_ptr().cast(), 24, 24, SRC_H as i32),
                    (0, 0),
                    bd,
                );
                assert!(upscale_normative_rect_safe(
                    &mut up_io,
                    SRC_H as i32,
                    SRC_W as i32,
                    SRC_H as i32,
                    24,
                    x_step_qn,
                    x0_qn,
                    1,
                    1,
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

    #[test]
    #[should_panic]
    fn plane_io_rejects_oob_read_row() {
        let src = [0u8; 16];
        let mut dst = [0u8; 16];
        // SAFETY: `src` and `dst` cover 4x4 with zero border.
        let mut io = unsafe {
            raw_resize::PlaneIo::<u8>::new(
                (src.as_ptr(), 4, 4, 4),
                (dst.as_mut_ptr(), 4, 4, 4),
                (0, 0),
                8,
            )
        };
        let _ = io.exec(raw_resize::PlaneOp::ReadRow {
            y: 0,
            col_off: -1,
            len: 4,
        });
    }

    #[test]
    #[should_panic]
    fn plane_io_rejects_oob_x_step_qn() {
        let src = [0u8; 4 * 16];
        let mut dst = [0u8; 4 * 8];
        // SAFETY: `src` has 4-byte left/right borders around 8x4, `dst` is 8x4.
        let mut io = unsafe {
            raw_resize::PlaneIo::<u8>::new(
                (src.as_ptr().add(4), 16, 8, 4),
                (dst.as_mut_ptr(), 8, 8, 4),
                (4, 4),
                8,
            )
        };
        // Huge `x_step_qn` walks far past `src_w + right_border`.
        let _ = io.exec(raw_resize::PlaneOp::ConvolveAll {
            x0_qn: 0,
            x_step_qn: 1 << 20,
        });
    }

    #[test]
    #[should_panic]
    fn plane_io_rejects_mismatched_heights_in_convolve_all() {
        let src = [0u8; 2 * 16];
        let mut dst = [0u8; 4 * 8];
        // SAFETY: `src` is 8x2 with borders, `dst` is 8x4 (`src_h != dst_h`).
        let mut io = unsafe {
            raw_resize::PlaneIo::<u8>::new(
                (src.as_ptr().add(4), 16, 8, 2),
                (dst.as_mut_ptr(), 8, 8, 4),
                (4, 4),
                8,
            )
        };
        let _ = io.exec(raw_resize::PlaneOp::ConvolveAll {
            x0_qn: 0,
            x_step_qn: 1 << RS_SCALE_SUBPEL_BITS,
        });
    }

    #[test]
    #[should_panic]
    fn frame_io_rejects_null_cm_in_tile_col_range() {
        // SAFETY: null `cm` must panic before dereferencing in `TileColRange`.
        let mut io = unsafe {
            raw_resize::FrameIo::new((nm(), np(), nm(), nm()), (np(), 0, nm(), 0, 0, 0), 3, None)
        };
        let _ = io.ffi(raw_resize::FrameFfi::TileColRange(0));
    }

    #[test]
    #[should_panic]
    fn frame_io_nonnorm_plane_rejects_null_src() {
        // SAFETY: null `src`/`dst` must panic inside `nonnorm_plane`.
        let mut io = unsafe {
            raw_resize::FrameIo::new((nm(), np(), nm(), nm()), (np(), 0, nm(), 0, 0, 0), 3, None)
        };
        let _ = io.nonnorm_plane(0);
    }

    #[test]
    #[should_panic]
    fn plane_io_read_row_rejects_usize_max_len_wraparound() {
        let src = [0u8; 16];
        let mut dst = [0u8; 16];
        // SAFETY: `src` and `dst` cover 4x4 bytes at stride 4.
        let mut io = unsafe {
            raw_resize::PlaneIo::<u8>::new(
                (src.as_ptr(), 4, 4, 4),
                (dst.as_mut_ptr(), 4, 4, 4),
                (0, 0),
                8,
            )
        };
        let _ = io.exec(raw_resize::PlaneOp::ReadRow {
            y: 0,
            col_off: 1,
            len: usize::MAX,
        });
    }

    #[test]
    #[should_panic]
    fn frame_io_scale_tile_rejects_i32_max_dst_x_wraparound() {
        // SAFETY: zeroed POD `YV12_BUFFER_CONFIG` buffers with 8x8 active area.
        unsafe {
            let mut src_px = [0u8; 32 * 32];
            let mut dst_px = [0u8; 16 * 16];
            let mut src = zeroed_yv12_buffer();
            let mut dst = zeroed_yv12_buffer();
            src.c2rust_unnamed_1.crop_widths = [8, 4];
            src.c2rust_unnamed_2.crop_heights = [8, 4];
            src.c2rust_unnamed_3.strides = [32, 16];
            src.c2rust_unnamed_4.buffers[0] = src_px.as_mut_ptr().add(8 * 32 + 8);
            src.border = 8;
            dst.c2rust_unnamed_1.crop_widths = [8, 4];
            dst.c2rust_unnamed_2.crop_heights = [8, 4];
            dst.c2rust_unnamed_3.strides = [16, 8];
            dst.c2rust_unnamed_4.buffers[0] = dst_px.as_mut_ptr();
            let mut io = raw_resize::FrameIo::new(
                (nm(), &raw const src, &raw mut dst, nm()),
                (np(), 0, nm(), 0, 0, 0),
                1,
                None,
            );
            let _ = io.ffi(raw_resize::FrameFfi::ScaleTile(
                ScaleTileCall {
                    plane: 0,
                    src_x: 0,
                    src_y: 0,
                    dst_x: i32::MAX,
                    dst_y: 0,
                    subpixel_x: 0,
                    x_step_q4: 16,
                    subpixel_y: 0,
                    y_step_q4: 16,
                    w: 4,
                    h: 4,
                },
                BILINEAR,
            ));
        }
    }

    #[test]
    #[should_panic]
    fn frame_io_scale_tile_rejects_oob_src_extent() {
        // SAFETY: zeroed POD `YV12_BUFFER_CONFIG` buffers with 8x8 active area and border 4.
        unsafe {
            let mut src_px = [0u8; 32 * 32];
            let mut dst_px = [0u8; 16 * 16];
            let mut src = zeroed_yv12_buffer();
            let mut dst = zeroed_yv12_buffer();
            src.c2rust_unnamed_1.crop_widths = [8, 4];
            src.c2rust_unnamed_2.crop_heights = [8, 4];
            src.c2rust_unnamed_3.strides = [32, 16];
            src.c2rust_unnamed_4.buffers[0] = src_px.as_mut_ptr().add(8 * 32 + 8);
            src.border = 4;
            dst.c2rust_unnamed_1.crop_widths = [8, 4];
            dst.c2rust_unnamed_2.crop_heights = [8, 4];
            dst.c2rust_unnamed_3.strides = [16, 8];
            dst.c2rust_unnamed_4.buffers[0] = dst_px.as_mut_ptr();
            let mut io = raw_resize::FrameIo::new(
                (nm(), &raw const src, &raw mut dst, nm()),
                (np(), 0, nm(), 0, 0, 0),
                1,
                None,
            );
            // `src_x = 12` with `w = 8` reads past `src_cw[0] + border = 12`.
            let _ = io.ffi(raw_resize::FrameFfi::ScaleTile(
                ScaleTileCall {
                    plane: 0,
                    src_x: 12,
                    src_y: 0,
                    dst_x: 0,
                    dst_y: 0,
                    subpixel_x: 0,
                    x_step_q4: 16,
                    subpixel_y: 0,
                    y_step_q4: 16,
                    w: 8,
                    h: 4,
                },
                BILINEAR,
            ));
        }
    }

    /// The stripe boundaries keep their stride when a frame gets wider. Each row then overwrites
    /// the end of the one before it.
    #[test]
    fn upscaled_rows_can_be_longer_than_the_stride() {
        // SAFETY: zeroed POD `AV1_COMMON`/`SequenceHeader`; both rows of `src` and `dst` end inside
        // their buffers.
        unsafe {
            let mut cm: Box<AV1_COMMON> = Box::new_zeroed().assume_init();
            let mut seq: SequenceHeader = core::mem::zeroed();
            seq.bit_depth = AOM_BITS_8;
            seq.mib_size_log2 = 5;
            cm.seq_params = &raw mut seq;
            cm.width = 32;
            cm.mi_params.mi_cols = 8;
            cm.superres_scale_denominator = 16;
            cm.superres_upscaled_width = 64;
            cm.tiles.cols = 1;
            cm.tiles.col_start_sb[1] = 1;
            cm.tiles.log2_cols = 0;
            let src: Vec<u8> = (0..2 * 48).map(|v| (v * 5 % 251) as u8).collect();
            let upscale = |stride: usize| {
                let mut dst = vec![0u8; stride + 64];
                let (s, d) = (src.as_ptr().add(8), dst.as_mut_ptr());
                av1_upscale_normative_rows(&raw const *cm, s, 48, d, stride as i32, 0, 2);
                dst
            };
            let (apart, overlapping) = (upscale(64), upscale(40));
            assert_eq!(overlapping[..40], apart[..40]);
            assert_eq!(overlapping[40..], apart[64..]);
        }
    }

    #[test]
    #[should_panic]
    fn frame_io_upscale_tile_rejects_oob_job_rect() {
        // SAFETY: zeroed POD `AV1_COMMON`/`SequenceHeader` with 8x4 source and 16x4 upscaled row.
        unsafe {
            let mut cm: Box<AV1_COMMON> = Box::new_zeroed().assume_init();
            let mut seq: SequenceHeader = core::mem::zeroed();
            seq.bit_depth = AOM_BITS_8;
            cm.seq_params = &raw mut seq;
            cm.width = 8;
            cm.mi_params.mi_cols = 2;
            cm.superres_upscaled_width = 16;
            let src = [0u8; 4 * 8];
            let mut dst = [0u8; 4 * 16];
            let mut io = raw_resize::FrameIo::new(
                (&raw mut *cm, np(), nm(), nm()),
                (src.as_ptr(), 8, dst.as_mut_ptr(), 16, 4, 0),
                1,
                None,
            );
            // `dst_width = 32` exceeds stored `rows_dst_limit = 16`.
            let _ = io.upscale_tile(UpscaleTileJob {
                downscaled_x0: 0,
                src_width: 8,
                upscaled_x0: 0,
                dst_width: 32,
                x_step_qn: 1 << RS_SCALE_SUBPEL_BITS,
                x0_qn: 0,
                pad_left: 1,
                pad_right: 1,
            });
        }
    }

    #[test]
    fn frame_io_nonnorm_plane_lifetime_ties_to_frame_io() {
        // SAFETY: valid 4x4 source/destination buffers with exclusive `PlaneIo<'_>` borrow.
        unsafe {
            let mut src_px = [10u8; 16];
            let mut dst_px = [0u8; 16];
            let mut src = zeroed_yv12_buffer();
            let mut dst = zeroed_yv12_buffer();
            src.c2rust_unnamed_1.crop_widths = [4, 2];
            src.c2rust_unnamed_2.crop_heights = [4, 2];
            src.c2rust_unnamed_3.strides = [4, 2];
            src.c2rust_unnamed_4.buffers[0] = src_px.as_mut_ptr();
            dst.c2rust_unnamed_1.crop_widths = [4, 2];
            dst.c2rust_unnamed_2.crop_heights = [4, 2];
            dst.c2rust_unnamed_3.strides = [4, 2];
            dst.c2rust_unnamed_4.buffers[0] = dst_px.as_mut_ptr();
            let mut io = raw_resize::FrameIo::new(
                (nm(), &raw const src, &raw mut dst, nm()),
                (np(), 0, nm(), 0, 0, 0),
                1,
                None,
            );
            {
                let raw_resize::FrameRes::Plane8(mut pio, ..) = io.nonnorm_plane(0) else {
                    unreachable!()
                };
                let row = pio
                    .exec(raw_resize::PlaneOp::ReadRow {
                        y: 0,
                        col_off: 0,
                        len: 4,
                    })
                    .expect("row");
                assert_eq!(row, &[10u8; 4]);
            }
            assert_eq!(io.plane_dims(0).src_w, 4);
        }
    }

    #[test]
    fn frame_io_upscale_tile_allows_narrow_trailing_tile_with_right_border() {
        // 264x64 I420 with superres denom 16 -> downscaled 132x64 -> mi_cols = 34 -> chroma width 68.
        // Tile 0 covers chroma x0=0, src_width=64, pad_right=0 (rb=5 -> 69 <= 68 + 5);
        // Tile 1 covers chroma x0=64, src_width=4, pad_left=0 (lb=5), pad_right=1.
        // SAFETY: `src` has stride 100 (>= 68 + 5 right border) and `dst` has stride 160 (>= 132).
        unsafe {
            let mut cm: Box<AV1_COMMON> = Box::new_zeroed().assume_init();
            let mut seq: SequenceHeader = core::mem::zeroed();
            seq.bit_depth = AOM_BITS_8;
            seq.subsampling_x = 1;
            seq.subsampling_y = 1;
            cm.seq_params = &raw mut seq;
            cm.width = 132;
            cm.mi_params.mi_cols = 34;
            cm.superres_upscaled_width = 264;
            let src = vec![64u8; 4 * 100];
            let mut dst = vec![0u8; 4 * 160];
            let mut io = raw_resize::FrameIo::new(
                (&raw mut *cm, np(), nm(), nm()),
                (src.as_ptr(), 100, dst.as_mut_ptr(), 160, 4, 1),
                3,
                None,
            );
            let x_step = av1_get_upscale_convolve_step(66, 132);
            let x0 = get_upscale_convolve_x0(66, 132, x_step);
            let tile0 = UpscaleTileJob {
                downscaled_x0: 0,
                src_width: 64,
                upscaled_x0: 0,
                dst_width: 128,
                x_step_qn: x_step,
                x0_qn: x0,
                pad_left: 1,
                pad_right: 0,
            };
            let raw_resize::FrameRes::Plane8(mut pio0, r, sw, r2, dw) = io.upscale_tile(tile0)
            else {
                unreachable!()
            };
            assert!(upscale_normative_rect_safe(
                &mut pio0,
                r,
                sw,
                r2,
                dw,
                tile0.x_step_qn,
                tile0.x0_qn,
                tile0.pad_left,
                tile0.pad_right,
            ));
            let tile1 = UpscaleTileJob {
                downscaled_x0: 64,
                src_width: 4,
                upscaled_x0: 128,
                dst_width: 4,
                x_step_qn: x_step,
                x0_qn: x0 + 128 * x_step - (64 << RS_SCALE_SUBPEL_BITS),
                pad_left: 0,
                pad_right: 1,
            };
            let raw_resize::FrameRes::Plane8(mut pio1, r, sw, r2, dw) = io.upscale_tile(tile1)
            else {
                unreachable!()
            };
            assert!(upscale_normative_rect_safe(
                &mut pio1,
                r,
                sw,
                r2,
                dw,
                tile1.x_step_qn,
                tile1.x0_qn,
                tile1.pad_left,
                tile1.pad_right,
            ));
        }
    }

    #[cfg(all(feature = "encode", not(miri)))]
    #[test]
    fn superres_narrow_trailing_tile_264x64_i420_encode_and_decode() {
        use crate::aom::aom_encoder::{enc_config_default, enc_encode, enc_next_packet, enc_open};
        use crate::aom::aom_image::{build_frame_image, PlaneRef};
        use crate::api::{Packet, PixelFormat};

        let (w, h) = (264usize, 64usize);
        let mut cfg = enc_config_default(AOM_USAGE_GOOD_QUALITY).expect("default cfg");
        cfg.0.g_w = w as u32;
        cfg.0.g_h = h as u32;
        cfg.0.g_threads = 1;
        cfg.0.rc_end_usage = AOM_Q;
        cfg.0.g_lag_in_frames = 0;
        cfg.0.rc_superres_mode = AOM_SUPERRES_FIXED;
        cfg.0.rc_superres_denominator = 16;
        cfg.0.rc_superres_kf_denominator = 16;
        let mut ctx = enc_open(&cfg.0, 0).expect("open encoder");
        ctx.control_int(AOME_SET_CPUUSED as i32, 8)
            .expect("cpu-used");
        ctx.control_uint(AV1E_SET_TILE_COLUMNS as i32, 1)
            .expect("tile-columns");
        ctx.control_uint(AV1E_SET_SUPERBLOCK_SIZE as i32, AOM_SUPERBLOCK_SIZE_64X64)
            .expect("sb-size");

        let y: Vec<u8> = (0..w * h).map(|i| ((i * 7) & 0xff) as u8).collect();
        let u = vec![120u8; (w / 2) * (h / 2)];
        let v = vec![136u8; (w / 2) * (h / 2)];
        let img = build_frame_image(
            w as u32,
            h as u32,
            false,
            PixelFormat::I420,
            [
                Some(PlaneRef::from_u8(&y, w)),
                Some(PlaneRef::from_u8(&u, w / 2)),
                Some(PlaneRef::from_u8(&v, w / 2)),
            ],
        );

        let mut bitstream = Vec::new();
        enc_encode(&mut ctx, Some(&img), 0, 1, 0).expect("encode");
        while let Some(pkt) = enc_next_packet(&mut ctx) {
            if let Packet::Frame(f) = pkt {
                bitstream.extend_from_slice(f.data);
            }
        }
        enc_encode(&mut ctx, None, 1, 1, 0).expect("flush");
        while let Some(pkt) = enc_next_packet(&mut ctx) {
            if let Packet::Frame(f) = pkt {
                bitstream.extend_from_slice(f.data);
            }
        }
        assert!(!bitstream.is_empty());

        #[cfg(feature = "decode")]
        {
            use crate::api::{DecodeConfig, Decoder};
            for threads in [1u32, 4u32] {
                let mut dec = Decoder::open(DecodeConfig {
                    threads,
                    allow_lowbitdepth: true,
                })
                .expect("open decoder");
                dec.decode(&bitstream).expect("decode superres frame");
                let pic = dec
                    .next_picture()
                    .expect("next_picture")
                    .expect("decoded picture");
                assert_eq!((pic.width(), pic.height()), (w as u32, h as u32));
            }
        }
    }

    #[test]
    #[should_panic]
    fn frame_io_scale_tile_rejects_chroma_oob_with_subsampled_border() {
        // I420 8x8 with luma border 8 -> chroma plane 1 is 4x4 with border 4 (not 8).
        // `src_y = 4, w = 4, h = 4` reaches row 12 > 4 + 4 = 8 and must panic.
        // SAFETY: zeroed POD `YV12_BUFFER_CONFIG` buffers with 4x4 chroma plane and border 4.
        unsafe {
            let mut src_u = [0u8; 16 * 16];
            let mut dst_u = [0u8; 16 * 16];
            let mut src = zeroed_yv12_buffer();
            let mut dst = zeroed_yv12_buffer();
            src.c2rust_unnamed_1.crop_widths = [8, 4];
            src.c2rust_unnamed_2.crop_heights = [8, 4];
            src.c2rust_unnamed_3.strides = [16, 16];
            src.c2rust_unnamed_4.buffers[1] = src_u.as_mut_ptr().add(4 * 16 + 4);
            src.border = 8;
            src.subsampling_x = 1;
            src.subsampling_y = 1;
            dst.c2rust_unnamed_1.crop_widths = [8, 4];
            dst.c2rust_unnamed_2.crop_heights = [8, 4];
            dst.c2rust_unnamed_3.strides = [16, 16];
            dst.c2rust_unnamed_4.buffers[1] = dst_u.as_mut_ptr();
            let mut io = raw_resize::FrameIo::new(
                (nm(), &raw const src, &raw mut dst, nm()),
                (np(), 0, nm(), 0, 0, 0),
                3,
                None,
            );
            let _ = io.ffi(raw_resize::FrameFfi::ScaleTile(
                ScaleTileCall {
                    plane: 1,
                    src_x: 0,
                    src_y: 4,
                    dst_x: 0,
                    dst_y: 0,
                    subpixel_x: 0,
                    x_step_q4: 16,
                    subpixel_y: 0,
                    y_step_q4: 16,
                    w: 4,
                    h: 4,
                },
                BILINEAR,
            ));
        }
    }
}
