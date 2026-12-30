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

// Ported from upstream/aom/av1/common/warped_motion.c.

use core::mem::MaybeUninit;

use crate::aom_dsp::aom_dsp_common::{clamp, clamp64, clip_pixel, clip_pixel_highbd};
use crate::aom_ports::bitops::get_msb;
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::common_data::{block_size_high, block_size_wide};
use crate::platform::c_assert;
use crate::types::*;

pub static av1_warped_filter: [[WarpedFilterCoeff; 8]; 193] = [
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        125 as WarpedFilterCoeff,
        11 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        124 as WarpedFilterCoeff,
        13 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        123 as WarpedFilterCoeff,
        15 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        122 as WarpedFilterCoeff,
        18 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        121 as WarpedFilterCoeff,
        20 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        120 as WarpedFilterCoeff,
        22 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        119 as WarpedFilterCoeff,
        25 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        117 as WarpedFilterCoeff,
        27 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        116 as WarpedFilterCoeff,
        29 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        114 as WarpedFilterCoeff,
        32 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        113 as WarpedFilterCoeff,
        35 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        111 as WarpedFilterCoeff,
        37 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        109 as WarpedFilterCoeff,
        40 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        108 as WarpedFilterCoeff,
        42 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        106 as WarpedFilterCoeff,
        45 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        104 as WarpedFilterCoeff,
        47 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        102 as WarpedFilterCoeff,
        50 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        100 as WarpedFilterCoeff,
        52 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        98 as WarpedFilterCoeff,
        55 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        96 as WarpedFilterCoeff,
        58 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        94 as WarpedFilterCoeff,
        60 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        91 as WarpedFilterCoeff,
        63 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        89 as WarpedFilterCoeff,
        65 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        87 as WarpedFilterCoeff,
        68 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        85 as WarpedFilterCoeff,
        70 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        82 as WarpedFilterCoeff,
        73 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        80 as WarpedFilterCoeff,
        75 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        78 as WarpedFilterCoeff,
        78 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        75 as WarpedFilterCoeff,
        80 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        73 as WarpedFilterCoeff,
        82 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        70 as WarpedFilterCoeff,
        85 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        68 as WarpedFilterCoeff,
        87 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        65 as WarpedFilterCoeff,
        89 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        63 as WarpedFilterCoeff,
        91 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        60 as WarpedFilterCoeff,
        94 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        58 as WarpedFilterCoeff,
        96 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        55 as WarpedFilterCoeff,
        98 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        52 as WarpedFilterCoeff,
        100 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        50 as WarpedFilterCoeff,
        102 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        47 as WarpedFilterCoeff,
        104 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        45 as WarpedFilterCoeff,
        106 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        42 as WarpedFilterCoeff,
        108 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        40 as WarpedFilterCoeff,
        109 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        37 as WarpedFilterCoeff,
        111 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        35 as WarpedFilterCoeff,
        113 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        32 as WarpedFilterCoeff,
        114 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        29 as WarpedFilterCoeff,
        116 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        27 as WarpedFilterCoeff,
        117 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        25 as WarpedFilterCoeff,
        119 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        22 as WarpedFilterCoeff,
        120 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        20 as WarpedFilterCoeff,
        121 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        18 as WarpedFilterCoeff,
        122 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        15 as WarpedFilterCoeff,
        123 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        13 as WarpedFilterCoeff,
        124 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        11 as WarpedFilterCoeff,
        125 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        11 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        125 as WarpedFilterCoeff,
        13 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        124 as WarpedFilterCoeff,
        16 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        123 as WarpedFilterCoeff,
        18 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        122 as WarpedFilterCoeff,
        20 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        121 as WarpedFilterCoeff,
        23 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        120 as WarpedFilterCoeff,
        25 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        119 as WarpedFilterCoeff,
        27 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        118 as WarpedFilterCoeff,
        30 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        116 as WarpedFilterCoeff,
        33 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        114 as WarpedFilterCoeff,
        35 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        113 as WarpedFilterCoeff,
        38 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        111 as WarpedFilterCoeff,
        41 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        110 as WarpedFilterCoeff,
        43 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        108 as WarpedFilterCoeff,
        46 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        106 as WarpedFilterCoeff,
        49 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        104 as WarpedFilterCoeff,
        51 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        102 as WarpedFilterCoeff,
        54 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        100 as WarpedFilterCoeff,
        56 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        98 as WarpedFilterCoeff,
        59 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        96 as WarpedFilterCoeff,
        62 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        94 as WarpedFilterCoeff,
        64 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        91 as WarpedFilterCoeff,
        67 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        89 as WarpedFilterCoeff,
        69 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        87 as WarpedFilterCoeff,
        72 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        84 as WarpedFilterCoeff,
        74 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        82 as WarpedFilterCoeff,
        77 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        79 as WarpedFilterCoeff,
        79 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        77 as WarpedFilterCoeff,
        82 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        74 as WarpedFilterCoeff,
        84 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        72 as WarpedFilterCoeff,
        87 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        69 as WarpedFilterCoeff,
        89 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        67 as WarpedFilterCoeff,
        91 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        64 as WarpedFilterCoeff,
        94 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        62 as WarpedFilterCoeff,
        96 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        59 as WarpedFilterCoeff,
        98 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        56 as WarpedFilterCoeff,
        100 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        54 as WarpedFilterCoeff,
        102 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        51 as WarpedFilterCoeff,
        104 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        49 as WarpedFilterCoeff,
        106 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        46 as WarpedFilterCoeff,
        108 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        43 as WarpedFilterCoeff,
        110 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        41 as WarpedFilterCoeff,
        111 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        38 as WarpedFilterCoeff,
        113 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        35 as WarpedFilterCoeff,
        114 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        33 as WarpedFilterCoeff,
        116 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        30 as WarpedFilterCoeff,
        118 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        27 as WarpedFilterCoeff,
        119 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        25 as WarpedFilterCoeff,
        120 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        23 as WarpedFilterCoeff,
        121 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        20 as WarpedFilterCoeff,
        122 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        18 as WarpedFilterCoeff,
        123 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        16 as WarpedFilterCoeff,
        124 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        13 as WarpedFilterCoeff,
        125 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        11 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        125 as WarpedFilterCoeff,
        11 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        124 as WarpedFilterCoeff,
        13 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        123 as WarpedFilterCoeff,
        15 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        122 as WarpedFilterCoeff,
        18 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        121 as WarpedFilterCoeff,
        20 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        120 as WarpedFilterCoeff,
        22 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        119 as WarpedFilterCoeff,
        25 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        117 as WarpedFilterCoeff,
        27 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        116 as WarpedFilterCoeff,
        29 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        114 as WarpedFilterCoeff,
        32 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        113 as WarpedFilterCoeff,
        35 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        111 as WarpedFilterCoeff,
        37 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        109 as WarpedFilterCoeff,
        40 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        108 as WarpedFilterCoeff,
        42 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        106 as WarpedFilterCoeff,
        45 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        104 as WarpedFilterCoeff,
        47 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        102 as WarpedFilterCoeff,
        50 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        100 as WarpedFilterCoeff,
        52 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        98 as WarpedFilterCoeff,
        55 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        96 as WarpedFilterCoeff,
        58 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        94 as WarpedFilterCoeff,
        60 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        91 as WarpedFilterCoeff,
        63 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        89 as WarpedFilterCoeff,
        65 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        87 as WarpedFilterCoeff,
        68 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        85 as WarpedFilterCoeff,
        70 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        82 as WarpedFilterCoeff,
        73 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        80 as WarpedFilterCoeff,
        75 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        78 as WarpedFilterCoeff,
        78 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        75 as WarpedFilterCoeff,
        80 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        73 as WarpedFilterCoeff,
        82 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        70 as WarpedFilterCoeff,
        85 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        68 as WarpedFilterCoeff,
        87 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        65 as WarpedFilterCoeff,
        89 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        63 as WarpedFilterCoeff,
        91 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        60 as WarpedFilterCoeff,
        94 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        58 as WarpedFilterCoeff,
        96 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        55 as WarpedFilterCoeff,
        98 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        52 as WarpedFilterCoeff,
        100 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        50 as WarpedFilterCoeff,
        102 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        47 as WarpedFilterCoeff,
        104 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        45 as WarpedFilterCoeff,
        106 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        42 as WarpedFilterCoeff,
        108 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        40 as WarpedFilterCoeff,
        109 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        37 as WarpedFilterCoeff,
        111 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        35 as WarpedFilterCoeff,
        113 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        32 as WarpedFilterCoeff,
        114 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        29 as WarpedFilterCoeff,
        116 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        27 as WarpedFilterCoeff,
        117 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        25 as WarpedFilterCoeff,
        119 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        22 as WarpedFilterCoeff,
        120 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        20 as WarpedFilterCoeff,
        121 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        18 as WarpedFilterCoeff,
        122 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        15 as WarpedFilterCoeff,
        123 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        13 as WarpedFilterCoeff,
        124 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        11 as WarpedFilterCoeff,
        125 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
];
pub const DIV_LUT_PREC_BITS: i32 = 14;
pub const DIV_LUT_BITS: i32 = 8;
static div_lut: [u16; 257] = [
    16384, 16320, 16257, 16194, 16132, 16070, 16009, 15948, 15888, 15828, 15768, 15709, 15650,
    15592, 15534, 15477, 15420, 15364, 15308, 15252, 15197, 15142, 15087, 15033, 14980, 14926,
    14873, 14821, 14769, 14717, 14665, 14614, 14564, 14513, 14463, 14413, 14364, 14315, 14266,
    14218, 14170, 14122, 14075, 14028, 13981, 13935, 13888, 13843, 13797, 13752, 13707, 13662,
    13618, 13574, 13530, 13487, 13443, 13400, 13358, 13315, 13273, 13231, 13190, 13148, 13107,
    13066, 13026, 12985, 12945, 12906, 12866, 12827, 12788, 12749, 12710, 12672, 12633, 12596,
    12558, 12520, 12483, 12446, 12409, 12373, 12336, 12300, 12264, 12228, 12193, 12157, 12122,
    12087, 12053, 12018, 11984, 11950, 11916, 11882, 11848, 11815, 11782, 11749, 11716, 11683,
    11651, 11619, 11586, 11555, 11523, 11491, 11460, 11429, 11398, 11367, 11336, 11305, 11275,
    11245, 11215, 11185, 11155, 11125, 11096, 11067, 11038, 11009, 10980, 10951, 10923, 10894,
    10866, 10838, 10810, 10782, 10755, 10727, 10700, 10673, 10645, 10618, 10592, 10565, 10538,
    10512, 10486, 10460, 10434, 10408, 10382, 10356, 10331, 10305, 10280, 10255, 10230, 10205,
    10180, 10156, 10131, 10107, 10082, 10058, 10034, 10010, 9986, 9963, 9939, 9916, 9892, 9869,
    9846, 9823, 9800, 9777, 9754, 9732, 9709, 9687, 9664, 9642, 9620, 9598, 9576, 9554, 9533, 9511,
    9489, 9468, 9447, 9425, 9404, 9383, 9362, 9341, 9321, 9300, 9279, 9259, 9239, 9218, 9198, 9178,
    9158, 9138, 9118, 9098, 9079, 9059, 9039, 9020, 9001, 8981, 8962, 8943, 8924, 8905, 8886, 8867,
    8849, 8830, 8812, 8793, 8775, 8756, 8738, 8720, 8702, 8684, 8666, 8648, 8630, 8613, 8595, 8577,
    8560, 8542, 8525, 8508, 8490, 8473, 8456, 8439, 8422, 8405, 8389, 8372, 8355, 8339, 8322, 8306,
    8289, 8273, 8257, 8240, 8224, 8208, 8192,
];
#[inline]
fn resolve_divisor_64(d: u64) -> (i16, i16) {
    let shift_msb = if d >> 32 != 0 {
        get_msb((d >> 32) as u32) + 32
    } else {
        get_msb(d as u32)
    };
    let e = d.wrapping_sub(1u64 << shift_msb) as i64;
    let f = if shift_msb > DIV_LUT_BITS {
        (e + ((1i64 << (shift_msb - DIV_LUT_BITS)) >> 1)) >> (shift_msb - DIV_LUT_BITS)
    } else {
        e << (DIV_LUT_BITS - shift_msb)
    };
    c_assert!(
        f <= (1 << 8) as i64,
        c"f <= DIV_LUT_NUM",
        c"upstream/aom/av1/common/warped_motion.c",
        183,
        c"resolve_divisor_64"
    );
    (
        div_lut[f as usize] as i16,
        (shift_msb + DIV_LUT_PREC_BITS) as i16,
    )
}

#[inline]
fn resolve_divisor_32(d: u32) -> (i16, i16) {
    let shift_msb = get_msb(d);
    let e = d.wrapping_sub(1u32 << shift_msb) as i32;
    let f = if shift_msb > DIV_LUT_BITS {
        (e + ((1i32 << (shift_msb - DIV_LUT_BITS)) >> 1)) >> (shift_msb - DIV_LUT_BITS)
    } else {
        e << (DIV_LUT_BITS - shift_msb)
    };
    c_assert!(
        f <= 1 << 8,
        c"f <= DIV_LUT_NUM",
        c"upstream/aom/av1/common/warped_motion.c",
        199,
        c"resolve_divisor_32"
    );
    (
        div_lut[f as usize] as i16,
        (shift_msb + DIV_LUT_PREC_BITS) as i16,
    )
}

#[inline]
fn round_power_of_two_signed_i64(v: i64, shift: i32) -> i64 {
    if v < 0 {
        -((-v + ((1i64 << shift) >> 1)) >> shift)
    } else {
        (v + ((1i64 << shift) >> 1)) >> shift
    }
}

#[inline]
fn round_power_of_two_signed_i32(v: i32, shift: i32) -> i32 {
    if v < 0 {
        -((-v + ((1i32 << shift) >> 1)) >> shift)
    } else {
        (v + ((1i32 << shift) >> 1)) >> shift
    }
}

#[inline]
fn is_affine_valid(wm: &WarpedMotionParams) -> bool {
    wm.wmmat[2] > 0
}

#[inline]
fn is_affine_shear_allowed(alpha: i16, beta: i16, gamma: i16, delta: i16) -> bool {
    let a = i32::from(alpha).abs();
    let b = i32::from(beta).abs();
    let g = i32::from(gamma).abs();
    let d = i32::from(delta).abs();
    !(4 * a + 7 * b >= (1 << WARPEDMODEL_PREC_BITS)
        || 4 * g + 4 * d >= (1 << WARPEDMODEL_PREC_BITS))
}

#[cfg(debug_assertions)]
fn check_model_consistency(wm: &WarpedMotionParams) {
    match wm.wmtype as i32 {
        0 => {
            c_assert!(
                wm.wmmat[0] == 0,
                c"wm->wmmat[0] == 0",
                c"upstream/aom/av1/common/warped_motion.c",
                225,
                c"check_model_consistency"
            );
            c_assert!(
                wm.wmmat[1] == 0,
                c"wm->wmmat[1] == 0",
                c"upstream/aom/av1/common/warped_motion.c",
                226,
                c"check_model_consistency"
            );
            c_assert!(
                wm.wmmat[2] == 1 << 16,
                c"wm->wmmat[2] == 1 << WARPEDMODEL_PREC_BITS",
                c"upstream/aom/av1/common/warped_motion.c",
                229,
                c"check_model_consistency"
            );
            c_assert!(
                wm.wmmat[3] == 0,
                c"wm->wmmat[3] == 0",
                c"upstream/aom/av1/common/warped_motion.c",
                230,
                c"check_model_consistency"
            );
            c_assert!(
                wm.wmmat[4] == -wm.wmmat[3],
                c"wm->wmmat[4] == -wm->wmmat[3]",
                c"upstream/aom/av1/common/warped_motion.c",
                233,
                c"check_model_consistency"
            );
            c_assert!(
                wm.wmmat[5] == wm.wmmat[2],
                c"wm->wmmat[5] == wm->wmmat[2]",
                c"upstream/aom/av1/common/warped_motion.c",
                234,
                c"check_model_consistency"
            );
        }
        1 => {
            c_assert!(
                wm.wmmat[2] == 1 << 16,
                c"wm->wmmat[2] == 1 << WARPEDMODEL_PREC_BITS",
                c"upstream/aom/av1/common/warped_motion.c",
                229,
                c"check_model_consistency"
            );
            c_assert!(
                wm.wmmat[3] == 0,
                c"wm->wmmat[3] == 0",
                c"upstream/aom/av1/common/warped_motion.c",
                230,
                c"check_model_consistency"
            );
            c_assert!(
                wm.wmmat[4] == -wm.wmmat[3],
                c"wm->wmmat[4] == -wm->wmmat[3]",
                c"upstream/aom/av1/common/warped_motion.c",
                233,
                c"check_model_consistency"
            );
            c_assert!(
                wm.wmmat[5] == wm.wmmat[2],
                c"wm->wmmat[5] == wm->wmmat[2]",
                c"upstream/aom/av1/common/warped_motion.c",
                234,
                c"check_model_consistency"
            );
        }
        2 => {
            c_assert!(
                wm.wmmat[4] == -wm.wmmat[3],
                c"wm->wmmat[4] == -wm->wmmat[3]",
                c"upstream/aom/av1/common/warped_motion.c",
                233,
                c"check_model_consistency"
            );
            c_assert!(
                wm.wmmat[5] == wm.wmmat[2],
                c"wm->wmmat[5] == wm->wmmat[2]",
                c"upstream/aom/av1/common/warped_motion.c",
                234,
                c"check_model_consistency"
            );
        }
        3 => {}
        _ => {
            c_assert!(
                false,
                c"0 && \"Bad wmtype\"",
                c"upstream/aom/av1/common/warped_motion.c",
                237,
                c"check_model_consistency"
            );
        }
    }
}

fn get_shear_params(wm: &mut WarpedMotionParams) -> i32 {
    #[cfg(debug_assertions)]
    check_model_consistency(wm);

    if !is_affine_valid(wm) {
        return 0;
    }
    let mat = wm.wmmat;
    wm.alpha = clamp(
        mat[2] - (1 << WARPEDMODEL_PREC_BITS),
        i32::from(i16::MIN),
        i32::from(i16::MAX),
    ) as i16;
    wm.beta = clamp(mat[3], i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
    let (inv, shift) = resolve_divisor_32(mat[2].unsigned_abs());
    let y = (i32::from(inv) * if mat[2] < 0 { -1 } else { 1 }) as i16;

    let v_gamma = i64::from(mat[4]) * i64::from(1 << WARPEDMODEL_PREC_BITS) * i64::from(y);
    wm.gamma = clamp(
        round_power_of_two_signed_i64(v_gamma, i32::from(shift)) as i32,
        i32::from(i16::MIN),
        i32::from(i16::MAX),
    ) as i16;

    let v_delta = i64::from(mat[3]) * i64::from(mat[4]) * i64::from(y);
    wm.delta = clamp(
        mat[5]
            - round_power_of_two_signed_i64(v_delta, i32::from(shift)) as i32
            - (1 << WARPEDMODEL_PREC_BITS),
        i32::from(i16::MIN),
        i32::from(i16::MAX),
    ) as i16;

    let reduce_scale = 1 << WARP_PARAM_REDUCE_BITS;
    wm.alpha = (round_power_of_two_signed_i32(i32::from(wm.alpha), 6) * reduce_scale) as i16;
    wm.beta = (round_power_of_two_signed_i32(i32::from(wm.beta), 6) * reduce_scale) as i16;
    wm.gamma = (round_power_of_two_signed_i32(i32::from(wm.gamma), 6) * reduce_scale) as i16;
    wm.delta = (round_power_of_two_signed_i32(i32::from(wm.delta), 6) * reduce_scale) as i16;

    i32::from(is_affine_shear_allowed(
        wm.alpha, wm.beta, wm.gamma, wm.delta,
    ))
}

// SAFETY: caller guarantees `wm` points to an initialized, writable
// `WarpedMotionParams`.
pub unsafe extern "C-unwind" fn av1_get_shear_params(wm: *mut WarpedMotionParams) -> i32 {
    get_shear_params(&mut *wm)
}

trait WarpPixel: Copy {
    fn to_i32(self) -> i32;
    fn clip(v: i32, bd: i32) -> Self;
    fn validate_params(bd: i32, conv_params: &ConvolveParams);
}

impl WarpPixel for u8 {
    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn clip(v: i32, _bd: i32) -> Self {
        clip_pixel(v)
    }

    #[inline]
    fn validate_params(_bd: i32, conv_params: &ConvolveParams) {
        c_assert!(
            conv_params.is_compound == 0 || !conv_params.dst.is_null(),
            c"IMPLIES(conv_params->is_compound, conv_params->dst != NULL)",
            c"upstream/aom/av1/common/warped_motion.c",
            537,
            c"av1_warp_affine_c"
        );
        c_assert!(
            conv_params.do_average == 0 || conv_params.is_compound != 0,
            c"IMPLIES(conv_params->do_average, conv_params->is_compound)",
            c"upstream/aom/av1/common/warped_motion.c",
            538,
            c"av1_warp_affine_c"
        );
    }
}

impl WarpPixel for u16 {
    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn clip(v: i32, bd: i32) -> Self {
        clip_pixel_highbd(v, bd)
    }

    #[inline]
    fn validate_params(bd: i32, conv_params: &ConvolveParams) {
        c_assert!(
            conv_params.is_compound == 0 || !conv_params.dst.is_null(),
            c"IMPLIES(conv_params->is_compound, conv_params->dst != NULL)",
            c"upstream/aom/av1/common/warped_motion.c",
            306,
            c"av1_highbd_warp_affine_c"
        );
        c_assert!(
            bd + 7 + 2 - conv_params.round_0 <= 16,
            c"bd + FILTER_BITS + 2 - conv_params->round_0 <= 16",
            c"upstream/aom/av1/common/warped_motion.c",
            310,
            c"av1_highbd_warp_affine_c"
        );
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn warp_horiz_row<T: WarpPixel>(
    ref_row: &[T],
    ix4: i32,
    sx_start: i32,
    alpha: i16,
    offset_bits_horiz: i32,
    reduce_bits_horiz: i32,
    max_bits_horiz: i32,
    tmp_row: &mut [i32; 8],
) {
    let width = ref_row.len() as i32;
    let mut sx = sx_start;
    let round_add = (1 << reduce_bits_horiz) >> 1;
    let init_sum = 1 << offset_bits_horiz;
    for (idx, dst) in tmp_row.iter_mut().enumerate() {
        let l = idx as i32 - 4;
        let ix = ix4 + l - 3;
        let offs = ((sx + ((1 << (16 - 6)) >> 1)) >> (16 - 6)) + WARPEDPIXEL_PREC_SHIFTS;
        c_assert!(
            offs >= 0 && offs <= (1 << 6) * 3,
            c"offs >= 0 && offs <= WARPEDPIXEL_PREC_SHIFTS * 3",
            c"upstream/aom/av1/common/warped_motion.c",
            347,
            c"warp_horiz_row"
        );
        let coeffs = &av1_warped_filter[offs as usize];
        let mut sum = init_sum;
        if ix >= 0 && ix + 7 < width {
            let win = &ref_row[ix as usize..ix as usize + 8];
            for (&px, &c) in win.iter().zip(coeffs.iter()) {
                sum += px.to_i32() * i32::from(c);
            }
        } else {
            for (m, &c) in coeffs.iter().enumerate() {
                let sample_x = clamp(ix + m as i32, 0, width - 1) as usize;
                sum += ref_row[sample_x].to_i32() * i32::from(c);
            }
        }
        sum = (sum + round_add) >> reduce_bits_horiz;
        c_assert!(
            0 <= sum && sum < (1 << max_bits_horiz),
            c"0 <= sum && sum < (1 << max_bits_horiz)",
            c"upstream/aom/av1/common/warped_motion.c",
            356,
            c"warp_horiz_row"
        );
        *dst = sum;
        sx += i32::from(alpha);
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn warp_vert_row_sums(
    tmp: &[[i32; 8]; 15],
    rk: usize,
    tile_w: usize,
    sy_start: i32,
    gamma: i16,
    offset_bits_vert: i32,
    reduce_bits_vert: i32,
    out_sums: &mut [i32; 8],
) {
    let mut sy = sy_start;
    let init_sum = 1 << offset_bits_vert;
    let round_add = (1 << reduce_bits_vert) >> 1;
    for rl in 0..tile_w {
        let offs = ((sy + ((1 << (16 - 6)) >> 1)) >> (16 - 6)) + WARPEDPIXEL_PREC_SHIFTS;
        c_assert!(
            offs >= 0 && offs <= (1 << 6) * 3,
            c"offs >= 0 && offs <= WARPEDPIXEL_PREC_SHIFTS * 3",
            c"upstream/aom/av1/common/warped_motion.c",
            368,
            c"warp_vert_row_sums"
        );
        let coeffs = &av1_warped_filter[offs as usize];
        let mut sum = init_sum;
        for (m, &c) in coeffs.iter().enumerate() {
            sum += tmp[rk + m][rl] * i32::from(c);
        }
        out_sums[rl] = (sum + round_add) >> reduce_bits_vert;
        sy += i32::from(gamma);
    }
}

#[inline]
fn warp_store_single<T: WarpPixel>(sums: &[i32], pred_row: &mut [MaybeUninit<T>], bd: i32) {
    let bias = (1 << (bd - 1)) + (1 << bd);
    for (dst, &sum) in pred_row.iter_mut().zip(sums) {
        c_assert!(
            0 <= sum && sum < (1 << (bd + 2)),
            c"0 <= sum && sum < (1 << (bd + 2))",
            c"upstream/aom/av1/common/warped_motion.c",
            405,
            c"warp_store_single"
        );
        dst.write(T::clip(sum - bias, bd));
    }
}

#[inline]
fn warp_store_compound_first(sums: &[i32], conv_row: &mut [MaybeUninit<CONV_BUF_TYPE>]) {
    for (dst, &sum) in conv_row.iter_mut().zip(sums) {
        dst.write(sum as CONV_BUF_TYPE);
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn warp_store_compound_avg<T: WarpPixel>(
    sums: &[i32],
    conv_row: &[CONV_BUF_TYPE],
    pred_row: &mut [MaybeUninit<T>],
    conv_params: &ConvolveParams,
    offset_bits: i32,
    round_bits: i32,
    bd: i32,
) {
    let bias =
        (1 << (offset_bits - conv_params.round_1)) + (1 << (offset_bits - conv_params.round_1 - 1));
    let round_add = (1 << round_bits) >> 1;
    let use_dist_wtd = conv_params.use_dist_wtd_comp_avg != 0;
    let fwd = i32::from(conv_params.fwd_offset);
    let bck = i32::from(conv_params.bck_offset);
    for ((dst, &prev), &sum) in pred_row.iter_mut().zip(conv_row).zip(sums) {
        let mut tmp32 = i32::from(prev);
        if use_dist_wtd {
            tmp32 = (tmp32 * fwd + sum * bck) >> DIST_PRECISION_BITS;
        } else {
            tmp32 = (tmp32 + sum) >> 1;
        }
        tmp32 -= bias;
        dst.write(T::clip((tmp32 + round_add) >> round_bits, bd));
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn warp_tile_origin(
    mat: &[i32; 6],
    i: i32,
    j: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    alpha: i16,
    beta: i16,
    gamma: i16,
    delta: i16,
) -> (i32, i32, i32, i32) {
    let src_x = (j + 4) << subsampling_x;
    let src_y = (i + 4) << subsampling_y;
    let dst_x = i64::from(mat[2]) * i64::from(src_x)
        + i64::from(mat[3]) * i64::from(src_y)
        + i64::from(mat[0]);
    let dst_y = i64::from(mat[4]) * i64::from(src_x)
        + i64::from(mat[5]) * i64::from(src_y)
        + i64::from(mat[1]);
    let x4 = dst_x >> subsampling_x;
    let y4 = dst_y >> subsampling_y;
    let ix4 = (x4 >> WARPEDMODEL_PREC_BITS) as i32;
    let mut sx4 = (x4 & ((1i64 << WARPEDMODEL_PREC_BITS) - 1)) as i32;
    let iy4 = (y4 >> WARPEDMODEL_PREC_BITS) as i32;
    let mut sy4 = (y4 & ((1i64 << WARPEDMODEL_PREC_BITS) - 1)) as i32;
    sx4 += i32::from(alpha) * -4 + i32::from(beta) * -4;
    sy4 += i32::from(gamma) * -4 + i32::from(delta) * -4;
    sx4 &= !((1 << WARP_PARAM_REDUCE_BITS) - 1);
    sy4 &= !((1 << WARP_PARAM_REDUCE_BITS) - 1);
    (ix4, sx4, iy4, sy4)
}

// SAFETY: caller guarantees `mat` points to 6 readable `i32` affine matrix
// entries, `ref_0` is aligned for `T` and points to `height` readable
// initialized rows of `width` `T` samples at `stride`, `conv_params` points to
// an initialized `ConvolveParams`, `pred` (when single-reference or
// `do_average != 0`) is aligned for `T` and covers `p_height` writable
// (possibly uninitialized) rows of `p_width` `T` samples at `p_stride`, and
// `conv_params.dst` (when `is_compound != 0`) covers `p_height` rows of
// `p_width` `CONV_BUF_TYPE` entries at `conv_params.dst_stride` (initialized
// when `do_average != 0`, writable when `do_average == 0`), none aliasing each
// other.
#[allow(clippy::too_many_arguments)]
unsafe fn warp_affine_raw<T: WarpPixel>(
    mat: *const i32,
    ref_0: *const T,
    width: i32,
    height: i32,
    stride: i32,
    pred: *mut T,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    p_stride: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    bd: i32,
    conv_params: *mut ConvolveParams,
    alpha: i16,
    beta: i16,
    gamma: i16,
    delta: i16,
) {
    let cp = *conv_params;
    T::validate_params(bd, &cp);
    if p_width <= 0 || p_height <= 0 || width <= 0 || height <= 0 {
        return;
    }

    let mat_arr: [i32; 6] = core::array::from_fn(|idx| *mat.add(idx));
    let reduce_bits_horiz = cp.round_0;
    let reduce_bits_vert = if cp.is_compound != 0 {
        cp.round_1
    } else {
        2 * FILTER_BITS - reduce_bits_horiz
    };
    let max_bits_horiz = bd + FILTER_BITS + 1 - reduce_bits_horiz;
    let offset_bits_horiz = bd + FILTER_BITS - 1;
    let offset_bits_vert = bd + 2 * FILTER_BITS - reduce_bits_horiz;
    let round_bits = 2 * FILTER_BITS - cp.round_0 - cp.round_1;
    let offset_bits = bd + 2 * FILTER_BITS - cp.round_0;

    let stride_isize = stride as isize;
    let p_stride_isize = p_stride as isize;
    let dst16_stride_isize = cp.dst_stride as isize;
    let width_usize = width as usize;

    let mut tmp = [[0i32; 8]; 15];
    let mut row_sums = [0i32; 8];

    let mut i = p_row;
    while i < p_row + p_height {
        let tile_h = (p_row + p_height - i).min(8) as usize;
        let mut j = p_col;
        while j < p_col + p_width {
            let tile_w = (p_col + p_width - j).min(8) as usize;
            let (ix4, sx4, iy4, sy4) = warp_tile_origin(
                &mat_arr,
                i,
                j,
                subsampling_x,
                subsampling_y,
                alpha,
                beta,
                gamma,
                delta,
            );

            for (row_idx, tmp_row) in tmp.iter_mut().enumerate() {
                let k = row_idx as i32 - 7;
                let iy = clamp(iy4 + k, 0, height - 1);
                let ref_row = core::slice::from_raw_parts(
                    ref_0.offset(iy as isize * stride_isize),
                    width_usize,
                );
                warp_horiz_row(
                    ref_row,
                    ix4,
                    sx4 + i32::from(beta) * (k + 4),
                    alpha,
                    offset_bits_horiz,
                    reduce_bits_horiz,
                    max_bits_horiz,
                    tmp_row,
                );
            }

            let base_y = (i - p_row) as isize;
            let base_x = (j - p_col) as isize;
            for rk in 0..tile_h {
                let out_y = base_y + rk as isize;
                warp_vert_row_sums(
                    &tmp,
                    rk,
                    tile_w,
                    sy4 + i32::from(delta) * (rk as i32),
                    gamma,
                    offset_bits_vert,
                    reduce_bits_vert,
                    &mut row_sums,
                );
                let sums = &row_sums[..tile_w];
                if cp.is_compound != 0 {
                    let conv_ptr = cp.dst.offset(out_y * dst16_stride_isize + base_x);
                    if cp.do_average != 0 {
                        let conv_row = core::slice::from_raw_parts(conv_ptr, tile_w);
                        let pred_row = core::slice::from_raw_parts_mut(
                            pred.offset(out_y * p_stride_isize + base_x)
                                .cast::<MaybeUninit<T>>(),
                            tile_w,
                        );
                        warp_store_compound_avg(
                            sums,
                            conv_row,
                            pred_row,
                            &cp,
                            offset_bits,
                            round_bits,
                            bd,
                        );
                    } else {
                        let conv_row = core::slice::from_raw_parts_mut(
                            conv_ptr.cast::<MaybeUninit<CONV_BUF_TYPE>>(),
                            tile_w,
                        );
                        warp_store_compound_first(sums, conv_row);
                    }
                } else {
                    let pred_row = core::slice::from_raw_parts_mut(
                        pred.offset(out_y * p_stride_isize + base_x)
                            .cast::<MaybeUninit<T>>(),
                        tile_w,
                    );
                    warp_store_single(sums, pred_row, bd);
                }
            }
            j += 8;
        }
        i += 8;
    }
}

// SAFETY: caller guarantees `mat`, `ref_0`, `pred`, and `conv_params` satisfy
// the `warp_affine_raw::<u16>` preconditions for the specified dimensions and
// bit depth `bd`.
pub unsafe extern "C-unwind" fn av1_highbd_warp_affine_c(
    mat: *const i32,
    ref_0: *const u16,
    width: i32,
    height: i32,
    stride: i32,
    pred: *mut u16,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    p_stride: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    bd: i32,
    conv_params: *mut ConvolveParams,
    alpha: i16,
    beta: i16,
    gamma: i16,
    delta: i16,
) {
    warp_affine_raw::<u16>(
        mat,
        ref_0,
        width,
        height,
        stride,
        pred,
        p_col,
        p_row,
        p_width,
        p_height,
        p_stride,
        subsampling_x,
        subsampling_y,
        bd,
        conv_params,
        alpha,
        beta,
        gamma,
        delta,
    );
}

// SAFETY: caller guarantees `wm` points to an initialized `WarpedMotionParams`
// and `ref_0`, `pred`, and `conv_params` satisfy `av1_highbd_warp_affine_c`.
pub unsafe extern "C-unwind" fn highbd_warp_plane(
    wm: *mut WarpedMotionParams,
    ref_0: *const u16,
    width: i32,
    height: i32,
    stride: i32,
    pred: *mut u16,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    p_stride: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    bd: i32,
    conv_params: *mut ConvolveParams,
) {
    let mat = (&raw const (*wm).wmmat).cast::<i32>();
    let alpha = (*wm).alpha;
    let beta = (*wm).beta;
    let gamma = (*wm).gamma;
    let delta = (*wm).delta;
    av1_highbd_warp_affine_c(
        mat,
        ref_0,
        width,
        height,
        stride,
        pred,
        p_col,
        p_row,
        p_width,
        p_height,
        p_stride,
        subsampling_x,
        subsampling_y,
        bd,
        conv_params,
        alpha,
        beta,
        gamma,
        delta,
    );
}

// SAFETY: caller guarantees `mat`, `ref_0`, `pred`, and `conv_params` satisfy
// the `warp_affine_raw::<u8>` preconditions for the specified dimensions.
pub unsafe extern "C-unwind" fn av1_warp_affine_c(
    mat: *const i32,
    ref_0: *const u8,
    width: i32,
    height: i32,
    stride: i32,
    pred: *mut u8,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    p_stride: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    conv_params: *mut ConvolveParams,
    alpha: i16,
    beta: i16,
    gamma: i16,
    delta: i16,
) {
    warp_affine_raw::<u8>(
        mat,
        ref_0,
        width,
        height,
        stride,
        pred,
        p_col,
        p_row,
        p_width,
        p_height,
        p_stride,
        subsampling_x,
        subsampling_y,
        8,
        conv_params,
        alpha,
        beta,
        gamma,
        delta,
    );
}

// SAFETY: caller guarantees `wm` points to an initialized `WarpedMotionParams`
// and `ref_0`, `pred`, and `conv_params` satisfy `av1_warp_affine_c`.
pub unsafe extern "C-unwind" fn warp_plane(
    wm: *mut WarpedMotionParams,
    ref_0: *const u8,
    width: i32,
    height: i32,
    stride: i32,
    pred: *mut u8,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    p_stride: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    conv_params: *mut ConvolveParams,
) {
    let mat = (&raw const (*wm).wmmat).cast::<i32>();
    let alpha = (*wm).alpha;
    let beta = (*wm).beta;
    let gamma = (*wm).gamma;
    let delta = (*wm).delta;
    av1_warp_affine_c(
        mat,
        ref_0,
        width,
        height,
        stride,
        pred,
        p_col,
        p_row,
        p_width,
        p_height,
        p_stride,
        subsampling_x,
        subsampling_y,
        conv_params,
        alpha,
        beta,
        gamma,
        delta,
    );
}

// SAFETY: caller guarantees `wm` points to an initialized `WarpedMotionParams`
// and `ref_0`/`pred` (raw `u8` when `use_hbd == 0`, `CONVERT_TO_BYTEPTR`-
// encoded `u16` when `use_hbd != 0`) and `conv_params` satisfy the respective
// lowbd or highbd warp preconditions.
pub unsafe extern "C-unwind" fn av1_warp_plane(
    wm: *mut WarpedMotionParams,
    use_hbd: i32,
    bd: i32,
    ref_0: *const u8,
    width: i32,
    height: i32,
    stride: i32,
    pred: *mut u8,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    p_stride: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    conv_params: *mut ConvolveParams,
) {
    if use_hbd != 0 {
        highbd_warp_plane(
            wm,
            CONVERT_TO_SHORTPTR(ref_0),
            width,
            height,
            stride,
            CONVERT_TO_SHORTPTR(pred),
            p_col,
            p_row,
            p_width,
            p_height,
            p_stride,
            subsampling_x,
            subsampling_y,
            bd,
            conv_params,
        );
    } else {
        warp_plane(
            wm,
            ref_0,
            width,
            height,
            stride,
            pred,
            p_col,
            p_row,
            p_width,
            p_height,
            p_stride,
            subsampling_x,
            subsampling_y,
            conv_params,
        );
    }
}

pub const LS_MV_MAX: i32 = 256;
pub const LS_STEP: i32 = 8;
pub const LS_MAT_DOWN_BITS: i32 = 2;

#[inline]
fn get_mult_shift_ndiag(px: i64, i_det: i16, shift: i32) -> i32 {
    let v = px * i64::from(i_det);
    clamp64(
        round_power_of_two_signed_i64(v, shift),
        i64::from(-WARPEDMODEL_NONDIAGAFFINE_CLAMP + 1),
        i64::from(WARPEDMODEL_NONDIAGAFFINE_CLAMP - 1),
    ) as i32
}

#[inline]
fn get_mult_shift_diag(px: i64, i_det: i16, shift: i32) -> i32 {
    let v = px * i64::from(i_det);
    clamp64(
        round_power_of_two_signed_i64(v, shift),
        i64::from((1 << WARPEDMODEL_PREC_BITS) - WARPEDMODEL_NONDIAGAFFINE_CLAMP + 1),
        i64::from((1 << WARPEDMODEL_PREC_BITS) + WARPEDMODEL_NONDIAGAFFINE_CLAMP - 1),
    ) as i32
}

fn find_affine_int_safe(
    pts1: &[i32],
    pts2: &[i32],
    bsize: BLOCK_SIZE,
    mvy: i32,
    mvx: i32,
    wm: &mut WarpedMotionParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let mut a = [[0i32; 2]; 2];
    let mut bx = [0i32; 2];
    let mut by = [0i32; 2];
    let bw = i32::from(block_size_wide[bsize as usize]);
    let bh = i32::from(block_size_high[bsize as usize]);
    let rsuy = bh / 2 - 1;
    let rsux = bw / 2 - 1;
    let suy = rsuy * 8;
    let sux = rsux * 8;
    let duy = suy + mvy;
    let dux = sux + mvx;
    let shift_down = 2 + LS_MAT_DOWN_BITS;

    for (p1, p2) in pts1.chunks_exact(2).zip(pts2.chunks_exact(2)) {
        let sx = p1[0] - sux;
        let sy = p1[1] - suy;
        let dx = p2[0] - dux;
        let dy = p2[1] - duy;
        if (sx - dx).abs() < LS_MV_MAX && (sy - dy).abs() < LS_MV_MAX {
            a[0][0] += (sx * sx * 4 + sx * 4 * LS_STEP + LS_STEP * LS_STEP * 2) >> shift_down;
            a[0][1] += (sx * sy * 4 + (sx + sy) * 2 * LS_STEP + LS_STEP * LS_STEP) >> shift_down;
            a[1][1] += (sy * sy * 4 + sy * 4 * LS_STEP + LS_STEP * LS_STEP * 2) >> shift_down;
            bx[0] += (sx * dx * 4 + (sx + dx) * 2 * LS_STEP + LS_STEP * LS_STEP * 2) >> shift_down;
            bx[1] += (sy * dx * 4 + (sy + dx) * 2 * LS_STEP + LS_STEP * LS_STEP) >> shift_down;
            by[0] += (sx * dy * 4 + (sx + dy) * 2 * LS_STEP + LS_STEP * LS_STEP) >> shift_down;
            by[1] += (sy * dy * 4 + (sy + dy) * 2 * LS_STEP + LS_STEP * LS_STEP * 2) >> shift_down;
        }
    }

    const LS_MAT_MIN: i32 = -(1 << ((7 + 4) * 2 + 3 - 2 - 1));
    const LS_MAT_MAX: i32 = (1 << ((7 + 4) * 2 + 3 - 2 - 1)) - 1;
    c_assert!(
        a[0][0] >= LS_MAT_MIN && a[0][0] <= LS_MAT_MAX,
        c"A[0][0] >= LS_MAT_MIN && A[0][0] <= LS_MAT_MAX",
        c"upstream/aom/av1/common/warped_motion.c",
        855,
        c"find_affine_int"
    );
    c_assert!(
        a[0][1] >= LS_MAT_MIN && a[0][1] <= LS_MAT_MAX,
        c"A[0][1] >= LS_MAT_MIN && A[0][1] <= LS_MAT_MAX",
        c"upstream/aom/av1/common/warped_motion.c",
        856,
        c"find_affine_int"
    );
    c_assert!(
        a[1][1] >= LS_MAT_MIN && a[1][1] <= LS_MAT_MAX,
        c"A[1][1] >= LS_MAT_MIN && A[1][1] <= LS_MAT_MAX",
        c"upstream/aom/av1/common/warped_motion.c",
        857,
        c"find_affine_int"
    );
    c_assert!(
        bx[0] >= LS_MAT_MIN && bx[0] <= LS_MAT_MAX,
        c"Bx[0] >= LS_MAT_MIN && Bx[0] <= LS_MAT_MAX",
        c"upstream/aom/av1/common/warped_motion.c",
        858,
        c"find_affine_int"
    );
    c_assert!(
        bx[1] >= LS_MAT_MIN && bx[1] <= LS_MAT_MAX,
        c"Bx[1] >= LS_MAT_MIN && Bx[1] <= LS_MAT_MAX",
        c"upstream/aom/av1/common/warped_motion.c",
        859,
        c"find_affine_int"
    );
    c_assert!(
        by[0] >= LS_MAT_MIN && by[0] <= LS_MAT_MAX,
        c"By[0] >= LS_MAT_MIN && By[0] <= LS_MAT_MAX",
        c"upstream/aom/av1/common/warped_motion.c",
        860,
        c"find_affine_int"
    );
    c_assert!(
        by[1] >= LS_MAT_MIN && by[1] <= LS_MAT_MAX,
        c"By[1] >= LS_MAT_MIN && By[1] <= LS_MAT_MAX",
        c"upstream/aom/av1/common/warped_motion.c",
        861,
        c"find_affine_int"
    );

    let det = i64::from(a[0][0]) * i64::from(a[1][1]) - i64::from(a[0][1]) * i64::from(a[0][1]);
    if det == 0 {
        return 1;
    }
    let (inv_det, raw_shift) = resolve_divisor_64(det.unsigned_abs());
    let mut i_det = (i32::from(inv_det) * if det < 0 { -1 } else { 1 }) as i16;
    let mut shift = i32::from(raw_shift) - WARPEDMODEL_PREC_BITS;
    if shift < 0 {
        i_det = (i32::from(i_det) << -shift) as i16;
        shift = 0;
    }

    let px = [
        i64::from(a[1][1]) * i64::from(bx[0]) - i64::from(a[0][1]) * i64::from(bx[1]),
        -i64::from(a[0][1]) * i64::from(bx[0]) + i64::from(a[0][0]) * i64::from(bx[1]),
    ];
    let py = [
        i64::from(a[1][1]) * i64::from(by[0]) - i64::from(a[0][1]) * i64::from(by[1]),
        -i64::from(a[0][1]) * i64::from(by[0]) + i64::from(a[0][0]) * i64::from(by[1]),
    ];

    wm.wmmat[2] = get_mult_shift_diag(px[0], i_det, shift);
    wm.wmmat[3] = get_mult_shift_ndiag(px[1], i_det, shift);
    wm.wmmat[4] = get_mult_shift_ndiag(py[0], i_det, shift);
    wm.wmmat[5] = get_mult_shift_diag(py[1], i_det, shift);

    let isuy = mi_row * MI_SIZE + rsuy;
    let isux = mi_col * MI_SIZE + rsux;
    let vx = mvx * (1 << (WARPEDMODEL_PREC_BITS - 3))
        - (isux * (wm.wmmat[2] - (1 << WARPEDMODEL_PREC_BITS)) + isuy * wm.wmmat[3]);
    let vy = mvy * (1 << (WARPEDMODEL_PREC_BITS - 3))
        - (isux * wm.wmmat[4] + isuy * (wm.wmmat[5] - (1 << WARPEDMODEL_PREC_BITS)));
    wm.wmmat[0] = clamp(vx, -WARPEDMODEL_TRANS_CLAMP, WARPEDMODEL_TRANS_CLAMP - 1);
    wm.wmmat[1] = clamp(vy, -WARPEDMODEL_TRANS_CLAMP, WARPEDMODEL_TRANS_CLAMP - 1);
    0
}

// SAFETY: caller guarantees `wm_params` points to an initialized, writable
// `WarpedMotionParams` with `wmtype == AFFINE`, and when `np > 0`, `pts1` and
// `pts2` each point to `2 * np` readable initialized `i32` coordinates.
pub unsafe extern "C-unwind" fn av1_find_projection(
    np: i32,
    pts1: *const i32,
    pts2: *const i32,
    bsize: BLOCK_SIZE,
    mvy: i32,
    mvx: i32,
    wm_params: *mut WarpedMotionParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let wm = &mut *wm_params;
    c_assert!(
        wm.wmtype as i32 == AFFINE as i32,
        c"wm_params->wmtype == AFFINE",
        c"upstream/aom/av1/common/warped_motion.c",
        909,
        c"av1_find_projection"
    );
    let (p1, p2) = if np > 0 {
        let len = (np as usize) * 2;
        (
            core::slice::from_raw_parts(pts1, len),
            core::slice::from_raw_parts(pts2, len),
        )
    } else {
        (&[][..], &[][..])
    };
    if find_affine_int_safe(p1, p2, bsize, mvy, mvx, wm, mi_row, mi_col) != 0 {
        return 1;
    }
    if get_shear_params(wm) == 0 {
        return 1;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shear_params_and_find_projection_validate_models() {
        let mut wm = WarpedMotionParams {
            wmtype: AFFINE as TransformationType,
            wmmat: [
                2 << WARPEDMODEL_PREC_BITS,
                -3 << WARPEDMODEL_PREC_BITS,
                1 << WARPEDMODEL_PREC_BITS,
                128,
                -64,
                1 << WARPEDMODEL_PREC_BITS,
            ],
            alpha: 0,
            beta: 0,
            gamma: 0,
            delta: 0,
            invalid: 0,
        };
        // SAFETY: `wm` is a valid initialized `WarpedMotionParams`.
        assert_eq!(unsafe { av1_get_shear_params(&raw mut wm) }, 1);
        assert_eq!(wm.invalid, 0);

        // Excessive shear must be rejected.
        wm.wmmat[3] = 1 << (WARPEDMODEL_PREC_BITS - 1);
        // SAFETY: `wm` is valid.
        assert_eq!(unsafe { av1_get_shear_params(&raw mut wm) }, 0);

        // Pure translation point correspondences (1/8-pel units around block center 56,56)
        // recover an identity linear matrix (within div_lut precision) with zero shear.
        let pts1 = [0, 0, 112, 0, 0, 112, 112, 112];
        let pts2 = [8, -4, 120, -4, 8, 108, 120, 108];
        let mut proj = WarpedMotionParams {
            wmtype: AFFINE as TransformationType,
            wmmat: [0; 6],
            alpha: 0,
            beta: 0,
            gamma: 0,
            delta: 0,
            invalid: 0,
        };
        // SAFETY: `pts1` and `pts2` each hold `2 * 4` valid `i32` coordinates and `proj` is valid.
        let err = unsafe {
            av1_find_projection(
                4,
                pts1.as_ptr(),
                pts2.as_ptr(),
                BLOCK_16X16 as BLOCK_SIZE,
                -4,
                8,
                &raw mut proj,
                0,
                0,
            )
        };
        assert_eq!(err, 0);
        assert!((proj.wmmat[2] - (1 << WARPEDMODEL_PREC_BITS)).abs() <= 128);
        assert_eq!(proj.wmmat[3], 0);
        assert_eq!(proj.wmmat[4], 0);
        assert!((proj.wmmat[5] - (1 << WARPEDMODEL_PREC_BITS)).abs() <= 128);
    }

    #[test]
    fn warp_affine_8bit_and_highbd_single_compound_and_negative_stride() {
        const W: usize = 24;
        const H: usize = 24;
        const PW: usize = 12;
        const PH: usize = 10;
        const PSTRIDE: usize = 16;

        let mut wm = WarpedMotionParams {
            wmtype: AFFINE as TransformationType,
            wmmat: [
                1 << (WARPEDMODEL_PREC_BITS - 1),
                1 << (WARPEDMODEL_PREC_BITS - 2),
                (1 << WARPEDMODEL_PREC_BITS) + 256,
                192,
                -128,
                (1 << WARPEDMODEL_PREC_BITS) - 128,
            ],
            alpha: 0,
            beta: 0,
            gamma: 0,
            delta: 0,
            invalid: 0,
        };
        // SAFETY: `wm` is valid.
        assert_eq!(unsafe { av1_get_shear_params(&raw mut wm) }, 1);

        let mut ref8 = [0u8; W * H];
        for r in 0..H {
            for c in 0..W {
                ref8[r * W + c] = ((r * 17 + c * 11 + 29) & 0xff) as u8;
            }
        }
        let mut pred_pos8 = [MaybeUninit::<u8>::uninit(); PH * PSTRIDE];
        let mut pred_neg8 = [MaybeUninit::<u8>::uninit(); PH * PSTRIDE];
        let mut cp_single = ConvolveParams {
            do_average: 0,
            dst: core::ptr::null_mut(),
            dst_stride: 0,
            round_0: ROUND0_BITS,
            round_1: 2 * FILTER_BITS - ROUND0_BITS,
            plane: 0,
            is_compound: 0,
            use_dist_wtd_comp_avg: 0,
            fwd_offset: 0,
            bck_offset: 0,
        };
        // SAFETY: `ref8` is `W x H` initialized `u8`, `pred_pos8`/`pred_neg8` cover `PH x PW`
        // writable `u8` at stride +/-`PSTRIDE`, and `wm.wmmat` has 8 elements.
        unsafe {
            av1_warp_affine_c(
                wm.wmmat.as_ptr(),
                ref8.as_ptr(),
                W as i32,
                H as i32,
                W as i32,
                pred_pos8.as_mut_ptr().cast(),
                4,
                4,
                PW as i32,
                PH as i32,
                PSTRIDE as i32,
                0,
                0,
                &raw mut cp_single,
                wm.alpha,
                wm.beta,
                wm.gamma,
                wm.delta,
            );
            av1_warp_affine_c(
                wm.wmmat.as_ptr(),
                ref8.as_ptr(),
                W as i32,
                H as i32,
                W as i32,
                pred_neg8.as_mut_ptr().add((PH - 1) * PSTRIDE).cast(),
                4,
                4,
                PW as i32,
                PH as i32,
                -(PSTRIDE as i32),
                0,
                0,
                &raw mut cp_single,
                wm.alpha,
                wm.beta,
                wm.gamma,
                wm.delta,
            );
        }
        for r in 0..PH {
            for c in 0..PW {
                // SAFETY: initialized by `av1_warp_affine_c`.
                let p = unsafe { pred_pos8[r * PSTRIDE + c].assume_init() };
                let n = unsafe { pred_neg8[(PH - 1 - r) * PSTRIDE + c].assume_init() };
                assert_eq!(p, n, "8-bit r={r} c={c}");
            }
        }

        // High-bitdepth 8/10/12-bit single + compound (dist-weighted) checks.
        for bd in [8, 10, 12] {
            let max_val = (1u32 << bd) - 1;
            let mut ref16 = [0u16; W * H];
            for r in 0..H {
                for c in 0..W {
                    ref16[r * W + c] = (((r * 97 + c * 53 + 13) as u32) & max_val) as u16;
                }
            }
            let mut pred_pos16 = [MaybeUninit::<u16>::uninit(); PH * PSTRIDE];
            let mut pred_neg16 = [MaybeUninit::<u16>::uninit(); PH * PSTRIDE];
            let mut cp_hbd = ConvolveParams {
                do_average: 0,
                dst: core::ptr::null_mut(),
                dst_stride: 0,
                round_0: ROUND0_BITS + i32::from(bd == 12) * 2,
                round_1: 2 * FILTER_BITS - (ROUND0_BITS + i32::from(bd == 12) * 2),
                plane: 0,
                is_compound: 0,
                use_dist_wtd_comp_avg: 0,
                fwd_offset: 0,
                bck_offset: 0,
            };
            // SAFETY: `ref16` is `W x H` initialized `u16`, `pred_pos16`/`pred_neg16` cover
            // `PH x PW` writable `u16` at stride +/-`PSTRIDE`.
            unsafe {
                av1_highbd_warp_affine_c(
                    wm.wmmat.as_ptr(),
                    ref16.as_ptr(),
                    W as i32,
                    H as i32,
                    W as i32,
                    pred_pos16.as_mut_ptr().cast(),
                    4,
                    4,
                    PW as i32,
                    PH as i32,
                    PSTRIDE as i32,
                    0,
                    0,
                    bd,
                    &raw mut cp_hbd,
                    wm.alpha,
                    wm.beta,
                    wm.gamma,
                    wm.delta,
                );
                av1_highbd_warp_affine_c(
                    wm.wmmat.as_ptr(),
                    ref16.as_ptr(),
                    W as i32,
                    H as i32,
                    W as i32,
                    pred_neg16.as_mut_ptr().add((PH - 1) * PSTRIDE).cast(),
                    4,
                    4,
                    PW as i32,
                    PH as i32,
                    -(PSTRIDE as i32),
                    0,
                    0,
                    bd,
                    &raw mut cp_hbd,
                    wm.alpha,
                    wm.beta,
                    wm.gamma,
                    wm.delta,
                );
            }
            for r in 0..PH {
                for c in 0..PW {
                    // SAFETY: initialized by `av1_highbd_warp_affine_c`.
                    let p = unsafe { pred_pos16[r * PSTRIDE + c].assume_init() };
                    let n = unsafe { pred_neg16[(PH - 1 - r) * PSTRIDE + c].assume_init() };
                    assert_eq!(p, n, "bd={bd} r={r} c={c}");
                    assert!(u32::from(p) <= max_val);
                }
            }

            // Compound pass: first write to uninit `conv_buf`, then average into `comp_out`.
            let mut conv_buf = [MaybeUninit::<CONV_BUF_TYPE>::uninit(); PH * PSTRIDE];
            let mut comp_out = [MaybeUninit::<u16>::uninit(); PH * PSTRIDE];
            let mut cp_comp = ConvolveParams {
                do_average: 0,
                dst: conv_buf.as_mut_ptr().cast(),
                dst_stride: PSTRIDE as i32,
                round_0: ROUND0_BITS + i32::from(bd == 12) * 2,
                round_1: COMPOUND_ROUND1_BITS,
                plane: 0,
                is_compound: 1,
                use_dist_wtd_comp_avg: 1,
                fwd_offset: 9,
                bck_offset: 7,
            };
            // SAFETY: `conv_buf` and `comp_out` cover `PH x PW` at `PSTRIDE`.
            unsafe {
                av1_highbd_warp_affine_c(
                    wm.wmmat.as_ptr(),
                    ref16.as_ptr(),
                    W as i32,
                    H as i32,
                    W as i32,
                    comp_out.as_mut_ptr().cast(),
                    4,
                    4,
                    PW as i32,
                    PH as i32,
                    PSTRIDE as i32,
                    0,
                    0,
                    bd,
                    &raw mut cp_comp,
                    wm.alpha,
                    wm.beta,
                    wm.gamma,
                    wm.delta,
                );
                cp_comp.do_average = 1;
                av1_highbd_warp_affine_c(
                    wm.wmmat.as_ptr(),
                    ref16.as_ptr(),
                    W as i32,
                    H as i32,
                    W as i32,
                    comp_out.as_mut_ptr().cast(),
                    4,
                    4,
                    PW as i32,
                    PH as i32,
                    PSTRIDE as i32,
                    0,
                    0,
                    bd,
                    &raw mut cp_comp,
                    wm.alpha,
                    wm.beta,
                    wm.gamma,
                    wm.delta,
                );
            }
            for r in 0..PH {
                for c in 0..PW {
                    // SAFETY: averaging identical predictions recovers the single-pass output.
                    let single = unsafe { pred_pos16[r * PSTRIDE + c].assume_init() };
                    let comp = unsafe { comp_out[r * PSTRIDE + c].assume_init() };
                    assert!(
                        (i32::from(single) - i32::from(comp)).abs() <= 1,
                        "bd={bd} r={r} c={c} single={single} comp={comp}"
                    );
                }
            }
        }
    }
}
