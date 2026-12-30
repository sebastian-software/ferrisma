/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/common/txb_common.c.

use crate::av1::common::blockd::av1_get_adjusted_tx_size;
use crate::av1::common::common_data::{
    num_pels_log2_lookup, tx_size_high, tx_size_high_log2, tx_size_high_unit, tx_size_wide,
    tx_size_wide_unit, txsize_to_bsize,
};
use crate::av1::common::entropy::get_entropy_context;
use crate::platform::c_assert;
use crate::types::*;

static av1_nz_map_ctx_offset_4x4: [i8; 16] = [0, 1, 6, 6, 1, 6, 6, 21, 6, 6, 21, 21, 6, 21, 21, 21];
static av1_nz_map_ctx_offset_8x8: [i8; 64] = [
    0, 1, 6, 6, 21, 21, 21, 21, 1, 6, 6, 21, 21, 21, 21, 21, 6, 6, 21, 21, 21, 21, 21, 21, 6, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
];
static av1_nz_map_ctx_offset_16x16: [i8; 256] = [
    0, 1, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 1, 6, 6, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 6,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
];
static av1_nz_map_ctx_offset_32x32: [i8; 1024] = [
    0, 1, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 1, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 6, 6, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 6,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
];
static av1_nz_map_ctx_offset_4x8: [i8; 32] = [
    0, 11, 6, 6, 21, 21, 21, 21, 11, 11, 6, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 11,
    11, 21, 21, 21, 21, 21, 21,
];
static av1_nz_map_ctx_offset_8x16: [i8; 128] = [
    0, 11, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 6, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11,
    11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11,
    11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21,
];
static av1_nz_map_ctx_offset_16x32: [i8; 512] = [
    0, 11, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21,
];
static av1_nz_map_ctx_offset_32x16: [i8; 512] = [
    0, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    16, 16, 16, 16, 16, 16, 16, 16, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21,
];
static av1_nz_map_ctx_offset_32x64: [i8; 1024] = [
    0, 11, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
];
static av1_nz_map_ctx_offset_64x32: [i8; 1024] = [
    0, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 6, 6, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
];
static av1_nz_map_ctx_offset_4x16: [i8; 64] = [
    0, 11, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 6, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11,
    11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
];
static av1_nz_map_ctx_offset_16x4: [i8; 64] = [
    0, 16, 16, 16, 16, 16, 16, 16, 6, 6, 21, 21, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
];
static av1_nz_map_ctx_offset_8x32: [i8; 256] = [
    0, 11, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
];
static av1_nz_map_ctx_offset_32x8: [i8; 256] = [
    0, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 6, 6, 21, 21, 21, 21, 21, 21, 6,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
];
pub static av1_nz_map_ctx_offset: [&[i8]; 19] = [
    &av1_nz_map_ctx_offset_4x4,
    &av1_nz_map_ctx_offset_8x8,
    &av1_nz_map_ctx_offset_16x16,
    &av1_nz_map_ctx_offset_32x32,
    &av1_nz_map_ctx_offset_32x32,
    &av1_nz_map_ctx_offset_4x8,
    &av1_nz_map_ctx_offset_16x4,
    &av1_nz_map_ctx_offset_8x16,
    &av1_nz_map_ctx_offset_32x8,
    &av1_nz_map_ctx_offset_16x32,
    &av1_nz_map_ctx_offset_32x16,
    &av1_nz_map_ctx_offset_32x64,
    &av1_nz_map_ctx_offset_64x32,
    &av1_nz_map_ctx_offset_4x16,
    &av1_nz_map_ctx_offset_16x4,
    &av1_nz_map_ctx_offset_8x32,
    &av1_nz_map_ctx_offset_32x8,
    &av1_nz_map_ctx_offset_32x64,
    &av1_nz_map_ctx_offset_32x16,
];
pub static av1_eob_group_start: [i16; 12] = [0, 1, 2, 3, 5, 9, 17, 33, 65, 129, 257, 513];
pub static av1_eob_offset_bits: [i16; 12] = [0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

pub(crate) static clip_max3: [u8; 256] = [
    0, 1, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
];

pub(crate) static kTxbCtxDcSignContexts: [i8; 65] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    0, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    2,
];

pub(crate) static kTxbCtxSigns: [i8; 3] = [0, -1, 1];

pub(crate) static kTxbCtxSkipContexts: [[u8; 5]; 5] = [
    [1, 2, 2, 2, 3],
    [2, 4, 4, 4, 5],
    [2, 4, 4, 4, 5],
    [2, 4, 4, 4, 5],
    [3, 5, 5, 5, 6],
];

pub(crate) static nz_map_ctx_offset_1d: [i32; 32] = [
    NZ_MAP_CTX_0,
    NZ_MAP_CTX_5,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
];

pub(crate) static tx_type_to_class: [TX_CLASS; 16] = [
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_VERT as i32 as TX_CLASS,
    TX_CLASS_HORIZ as i32 as TX_CLASS,
    TX_CLASS_VERT as i32 as TX_CLASS,
    TX_CLASS_HORIZ as i32 as TX_CLASS,
    TX_CLASS_VERT as i32 as TX_CLASS,
    TX_CLASS_HORIZ as i32 as TX_CLASS,
];

/// Computes the base-range (`br_ctx`) context from a padded `levels` slice
/// positioned at the current coefficient (`levels[0]` = current position).
#[inline(always)]
pub(crate) fn get_br_ctx_from_pos(
    levels_at_pos: &[u8],
    c: i32,
    bhl: i32,
    tx_class: TX_CLASS,
) -> i32 {
    let col = c >> bhl;
    let row = c - (col << bhl);
    let stride = ((1 << bhl) + TX_PAD_HOR) as usize;
    let mut mag = i32::from(levels_at_pos[1]) + i32::from(levels_at_pos[stride]);
    match tx_class as u32 {
        TX_CLASS_2D => {
            mag += i32::from(levels_at_pos[stride + 1]);
            mag = ((mag + 1) >> 1).min(6);
            if c == 0 {
                return mag;
            }
            if row < 2 && col < 2 {
                return mag + 7;
            }
        }
        TX_CLASS_HORIZ => {
            mag += i32::from(levels_at_pos[stride << 1]);
            mag = ((mag + 1) >> 1).min(6);
            if c == 0 {
                return mag;
            }
            if col == 0 {
                return mag + 7;
            }
        }
        TX_CLASS_VERT => {
            mag += i32::from(levels_at_pos[2]);
            mag = ((mag + 1) >> 1).min(6);
            if c == 0 {
                return mag;
            }
            if row == 0 {
                return mag + 7;
            }
        }
        _ => {}
    }
    mag + 14
}

// SAFETY: caller guarantees `c >= 0`, `bhl >= 2`, and `levels` points into an
// initialized padded levels buffer (`stride = (1 << bhl) + TX_PAD_HOR`) such
// that from `pos = (c >> bhl) * stride + (c - ((c >> bhl) << bhl))`, at least
// `stride + 2` (2D), `2 * stride + 1` (HORIZ), or `stride + 1` (VERT/other)
// bytes are readable.
#[inline(always)]
pub(crate) unsafe extern "C-unwind" fn get_br_ctx(
    levels: *const u8,
    c: i32,
    bhl: i32,
    tx_class: TX_CLASS,
) -> i32 {
    let col = c >> bhl;
    let row = c - (col << bhl);
    let stride = ((1 << bhl) + TX_PAD_HOR) as usize;
    let pos = (col as usize) * stride + (row as usize);
    let len = match tx_class as u32 {
        TX_CLASS_2D => stride + 2,
        TX_CLASS_HORIZ => (stride << 1) + 1,
        _ => stride + 1,
    };
    let slice = core::slice::from_raw_parts(levels.add(pos), len);
    get_br_ctx_from_pos(slice, c, bhl, tx_class)
}

#[inline(always)]
pub(crate) fn get_br_ctx_eob(c: i32, bhl: i32, tx_class: TX_CLASS) -> i32 {
    let col = c >> bhl;
    let row = c - (col << bhl);
    if c == 0 {
        return 0;
    }
    if (tx_class as u32 == TX_CLASS_2D && row < 2 && col < 2)
        || (tx_class as u32 == TX_CLASS_HORIZ && col == 0)
        || (tx_class as u32 == TX_CLASS_VERT && row == 0)
    {
        return 7;
    }
    14
}

// SAFETY: caller guarantees `coeff_idx >= 0`, `bhl >= 2`, `tx_size < TX_SIZES_ALL`,
// and `levels` points into an initialized padded levels buffer with sufficient
// padding from `get_padded_idx(coeff_idx, bhl)` as required by `get_nz_mag`.
#[inline(always)]
pub(crate) unsafe extern "C-unwind" fn get_lower_levels_ctx(
    levels: *const u8,
    coeff_idx: i32,
    bhl: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
) -> i32 {
    let stats = get_nz_mag(
        levels.offset(get_padded_idx(coeff_idx, bhl) as isize),
        bhl,
        tx_class,
    );
    get_nz_map_ctx_from_stats(stats, coeff_idx, bhl, tx_size, tx_class)
}

#[inline]
pub(crate) fn get_lower_levels_ctx_eob(bhl: i32, width: i32, scan_idx: i32) -> i32 {
    if scan_idx == 0 {
        return 0;
    }
    if scan_idx <= (width << bhl) / 8 {
        return 1;
    }
    if scan_idx <= (width << bhl) / 4 {
        return 2;
    }
    3
}

/// Sums clipped neighbor magnitudes (`clip_max3`) around the current padded
/// coefficient position (`levels_at_pos[0]`).
#[inline(always)]
pub(crate) fn get_nz_mag_slice(levels_at_pos: &[u8], bhl: i32, tx_class: TX_CLASS) -> i32 {
    let stride = ((1 << bhl) + TX_PAD_HOR) as usize;
    let mut mag = i32::from(clip_max3[usize::from(levels_at_pos[stride])])
        + i32::from(clip_max3[usize::from(levels_at_pos[1])]);
    if tx_class as u32 == TX_CLASS_2D {
        mag += i32::from(clip_max3[usize::from(levels_at_pos[stride + 1])]);
        mag += i32::from(clip_max3[usize::from(levels_at_pos[2 * stride])]);
        mag += i32::from(clip_max3[usize::from(levels_at_pos[2])]);
    } else if tx_class as u32 == TX_CLASS_VERT {
        mag += i32::from(clip_max3[usize::from(levels_at_pos[2])]);
        mag += i32::from(clip_max3[usize::from(levels_at_pos[3])]);
        mag += i32::from(clip_max3[usize::from(levels_at_pos[4])]);
    } else {
        mag += i32::from(clip_max3[usize::from(levels_at_pos[2 * stride])]);
        mag += i32::from(clip_max3[usize::from(levels_at_pos[3 * stride])]);
        mag += i32::from(clip_max3[usize::from(levels_at_pos[4 * stride])]);
    }
    mag
}

// SAFETY: caller guarantees `bhl >= 2` and `levels` points into an initialized
// padded levels buffer (`stride = (1 << bhl) + TX_PAD_HOR`) with at least
// `2 * stride + 1` (2D), `stride + 1` (VERT), or `4 * stride + 1` (HORIZ)
// readable bytes starting at `levels`.
#[inline(always)]
pub(crate) unsafe extern "C-unwind" fn get_nz_mag(
    levels: *const u8,
    bhl: i32,
    tx_class: TX_CLASS,
) -> i32 {
    let stride = ((1 << bhl) + TX_PAD_HOR) as usize;
    let len = if tx_class as u32 == TX_CLASS_2D {
        2 * stride + 1
    } else if tx_class as u32 == TX_CLASS_VERT {
        stride + 1
    } else {
        4 * stride + 1
    };
    let slice = core::slice::from_raw_parts(levels, len);
    get_nz_mag_slice(slice, bhl, tx_class)
}

#[inline(always)]
pub(crate) fn get_nz_map_ctx_from_stats(
    stats: i32,
    coeff_idx: i32,
    bhl: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
) -> i32 {
    if (tx_class as i32 | coeff_idx) == 0 {
        return 0;
    }
    let ctx = ((stats + 1) >> 1).min(4);
    match tx_class as u32 {
        TX_CLASS_2D => ctx + i32::from(av1_nz_map_ctx_offset[tx_size as usize][coeff_idx as usize]),
        TX_CLASS_HORIZ => {
            let col = coeff_idx >> bhl;
            ctx + nz_map_ctx_offset_1d[col as usize]
        }
        TX_CLASS_VERT => {
            let col = coeff_idx >> bhl;
            let row = coeff_idx - (col << bhl);
            ctx + nz_map_ctx_offset_1d[row as usize]
        }
        _ => 0,
    }
}

#[inline]
pub(crate) fn get_padded_idx(idx: i32, bhl: i32) -> i32 {
    idx + ((idx >> bhl) << TX_PAD_HOR_LOG2)
}

#[inline]
pub(crate) fn get_txb_bhl(tx_size: TX_SIZE) -> i32 {
    let adjusted = av1_get_adjusted_tx_size(tx_size);
    tx_size_high_log2[adjusted as usize]
}

#[inline(always)]
fn compute_txb_ctx_inner(
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    plane: i32,
    a: &[ENTROPY_CONTEXT],
    l: &[ENTROPY_CONTEXT],
) -> TXB_CTX {
    let txb_w_unit = tx_size_wide_unit[tx_size as usize] as usize;
    let txb_h_unit = tx_size_high_unit[tx_size as usize] as usize;
    let mut dc_sign = 0i32;
    for &entry in &a[..txb_w_unit] {
        let sign = (entry as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        c_assert!(
            sign <= 2,
            c"sign <= 2",
            c"upstream/aom/av1/common/txb_common.h",
            320,
            c"get_txb_ctx_general"
        );
        dc_sign += i32::from(kTxbCtxSigns[sign as usize]);
    }
    for &entry in &l[..txb_h_unit] {
        let sign = (entry as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        c_assert!(
            sign <= 2,
            c"sign <= 2",
            c"upstream/aom/av1/common/txb_common.h",
            327,
            c"get_txb_ctx_general"
        );
        dc_sign += i32::from(kTxbCtxSigns[sign as usize]);
    }
    let dc_sign_ctx = i32::from(kTxbCtxDcSignContexts[(dc_sign + 2 * MAX_TX_SIZE_UNIT) as usize]);

    let txb_skip_ctx = if plane == 0 {
        if plane_bsize == txsize_to_bsize[tx_size as usize] {
            0
        } else {
            let mut top = 0i32;
            for &entry in &a[..txb_w_unit] {
                top |= i32::from(entry as u8);
            }
            top = (top & COEFF_CONTEXT_MASK).min(4);

            let mut left = 0i32;
            for &entry in &l[..txb_h_unit] {
                left |= i32::from(entry as u8);
            }
            left = (left & COEFF_CONTEXT_MASK).min(4);

            i32::from(kTxbCtxSkipContexts[top as usize][left as usize])
        }
    } else {
        let ctx_base = get_entropy_context(tx_size, a, l);
        let ctx_offset = if num_pels_log2_lookup[plane_bsize as usize]
            > num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize]
        {
            10
        } else {
            7
        };
        ctx_base + ctx_offset
    };

    TXB_CTX {
        txb_skip_ctx,
        dc_sign_ctx,
    }
}

/// Computes `txb_skip_ctx` and `dc_sign_ctx` for a transform block from its
/// above (`a`) and left (`l`) entropy-context slices.
#[inline]
pub(crate) fn compute_txb_ctx(
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    plane: i32,
    a: &[ENTROPY_CONTEXT],
    l: &[ENTROPY_CONTEXT],
) -> TXB_CTX {
    match tx_size as u32 {
        TX_4X4 => compute_txb_ctx_inner(plane_bsize, TX_4X4 as TX_SIZE, plane, &a[..1], &l[..1]),
        TX_8X8 => compute_txb_ctx_inner(plane_bsize, TX_8X8 as TX_SIZE, plane, &a[..2], &l[..2]),
        TX_16X16 => {
            compute_txb_ctx_inner(plane_bsize, TX_16X16 as TX_SIZE, plane, &a[..4], &l[..4])
        }
        TX_32X32 => {
            compute_txb_ctx_inner(plane_bsize, TX_32X32 as TX_SIZE, plane, &a[..8], &l[..8])
        }
        _ => compute_txb_ctx_inner(plane_bsize, tx_size, plane, a, l),
    }
}

// SAFETY: caller guarantees `tx_size < TX_SIZES_ALL`, `a` points to at least
// `tx_size_wide_unit[tx_size]` initialized `ENTROPY_CONTEXT` entries, `l`
// points to at least `tx_size_high_unit[tx_size]` initialized `ENTROPY_CONTEXT`
// entries, and `txb_ctx` is valid for writing a `TXB_CTX` (it may be
// uninitialized).
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_txb_ctx(
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    plane: i32,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
    txb_ctx: *mut TXB_CTX,
) {
    let w = tx_size_wide_unit[tx_size as usize] as usize;
    let h = tx_size_high_unit[tx_size as usize] as usize;
    let a_slice = core::slice::from_raw_parts(a, w);
    let l_slice = core::slice::from_raw_parts(l, h);
    txb_ctx.write(compute_txb_ctx(
        plane_bsize,
        tx_size,
        plane,
        a_slice,
        l_slice,
    ));
}

#[inline]
pub(crate) fn get_txb_high(tx_size: TX_SIZE) -> i32 {
    let adjusted = av1_get_adjusted_tx_size(tx_size);
    tx_size_high[adjusted as usize]
}

#[inline]
pub(crate) fn get_txb_wide(tx_size: TX_SIZE) -> i32 {
    let adjusted = av1_get_adjusted_tx_size(tx_size);
    tx_size_wide[adjusted as usize]
}

#[inline]
pub(crate) fn set_dc_sign(cul_level: &mut i32, dc_val: i32) {
    if dc_val < 0 {
        *cul_level |= 1 << COEFF_CONTEXT_BITS;
    } else if dc_val > 0 {
        *cul_level += 2 << COEFF_CONTEXT_BITS;
    }
}

/// Byte offset from the start of a padded `levels_buf` to the first active
/// coefficient entry for a transform block of `height`.
#[inline]
pub(crate) const fn levels_offset(height: usize) -> usize {
    (TX_PAD_TOP as usize) * (height + TX_PAD_HOR as usize)
}

// SAFETY: caller guarantees `levels_buf` points to an allocation large enough
// that offsetting by `TX_PAD_TOP * (height + TX_PAD_HOR)` stays within the
// same allocated object.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_levels(levels_buf: *mut u8, height: i32) -> *mut u8 {
    levels_buf.add(levels_offset(height as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn txb_ctx_luma_and_chroma_skip_and_dc_sign_derivations() {
        // Encode neighbor signs using `set_dc_sign`.
        let mut neg_ctx = 3i32;
        set_dc_sign(&mut neg_ctx, -5);
        let mut pos_ctx = 5i32;
        set_dc_sign(&mut pos_ctx, 7);
        let mut zero_ctx = 0i32;
        set_dc_sign(&mut zero_ctx, 0);

        assert_eq!(neg_ctx >> COEFF_CONTEXT_BITS, 1);
        assert_eq!(pos_ctx >> COEFF_CONTEXT_BITS, 2);
        assert_eq!(zero_ctx >> COEFF_CONTEXT_BITS, 0);

        // Luma equal block & tx size: skip ctx = 0; net DC sign negative -> dc_sign_ctx = 1.
        let a = [neg_ctx as ENTROPY_CONTEXT; 2];
        let l = [zero_ctx as ENTROPY_CONTEXT; 2];
        let ctx = compute_txb_ctx(BLOCK_8X8, TX_8X8 as TX_SIZE, 0, &a, &l);
        assert_eq!(ctx.txb_skip_ctx, 0);
        assert_eq!(ctx.dc_sign_ctx, 1);

        // Luma sub-block (BLOCK_16X16 with TX_8X8): top = min(3, 4) = 3, left = min(5, 4) = 4.
        // Net DC sign = -2 + 2 = 0 -> dc_sign_ctx = 0.
        let l_pos = [pos_ctx as ENTROPY_CONTEXT; 2];
        let ctx_sub = compute_txb_ctx(BLOCK_16X16, TX_8X8 as TX_SIZE, 0, &a, &l_pos);
        assert_eq!(ctx_sub.txb_skip_ctx, i32::from(kTxbCtxSkipContexts[3][4]));
        assert_eq!(ctx_sub.dc_sign_ctx, 0);

        // Chroma: same size -> offset 7, larger plane_bsize -> offset 10.
        let chroma_same = compute_txb_ctx(BLOCK_8X8, TX_8X8 as TX_SIZE, 1, &a, &l_pos);
        assert_eq!(chroma_same.txb_skip_ctx, 2 + 7);
        let chroma_sub = compute_txb_ctx(BLOCK_16X16, TX_8X8 as TX_SIZE, 1, &a, &l);
        assert_eq!(chroma_sub.txb_skip_ctx, 1 + 10);

        // Raw-pointer `get_txb_ctx` shim writes identical results even into uninit storage.
        let mut raw_out = core::mem::MaybeUninit::<TXB_CTX>::uninit();
        // SAFETY: `a` and `l_pos` have 2 initialized entries for TX_8X8 and
        // `raw_out` is valid for writing a `TXB_CTX`.
        let raw_ctx = unsafe {
            get_txb_ctx(
                BLOCK_16X16,
                TX_8X8 as TX_SIZE,
                0,
                a.as_ptr(),
                l_pos.as_ptr(),
                raw_out.as_mut_ptr(),
            );
            raw_out.assume_init()
        };
        assert_eq!(raw_ctx.txb_skip_ctx, ctx_sub.txb_skip_ctx);
        assert_eq!(raw_ctx.dc_sign_ctx, ctx_sub.dc_sign_ctx);
    }

    #[test]
    fn nz_map_and_br_ctx_derivations_for_2d_horiz_and_vert() {
        let tx_size = TX_4X4 as TX_SIZE;
        let bhl = get_txb_bhl(tx_size);
        assert_eq!(bhl, 2);
        assert_eq!(get_txb_wide(tx_size), 4);
        assert_eq!(get_txb_high(tx_size), 4);
        assert_eq!(levels_offset(4), 0);

        let stride = ((1 << bhl) + TX_PAD_HOR) as usize; // 8
        let mut levels = [0u8; 64];
        // Populate neighbors around c = 0 (pos = 0).
        levels[1] = 2;
        levels[2] = 5; // clipped to 3 in get_nz_mag, unclipped in get_br_ctx
        levels[3] = 1;
        levels[4] = 4; // clipped to 3
        levels[stride] = 3;
        levels[stride + 1] = 4;
        levels[2 * stride] = 2;
        levels[3 * stride] = 1;
        levels[4 * stride] = 6; // clipped to 3

        // 2D: clip(3) + clip(2) + clip(4) + clip(2) + clip(5) = 3+2+3+2+3 = 13.
        assert_eq!(get_nz_mag_slice(&levels, bhl, TX_CLASS_2D as TX_CLASS), 13);
        // VERT: clip(3) + clip(2) + clip(5) + clip(1) + clip(4) = 3+2+3+1+3 = 12.
        assert_eq!(
            get_nz_mag_slice(&levels, bhl, TX_CLASS_VERT as TX_CLASS),
            12
        );
        // HORIZ: clip(3) + clip(2) + clip(2) + clip(1) + clip(6) = 3+2+2+1+3 = 11.
        assert_eq!(
            get_nz_mag_slice(&levels, bhl, TX_CLASS_HORIZ as TX_CLASS),
            11
        );

        // `get_nz_map_ctx_from_stats` DC shortcut for 2D class.
        assert_eq!(
            get_nz_map_ctx_from_stats(13, 0, bhl, tx_size, TX_CLASS_2D as TX_CLASS),
            0
        );
        // Non-DC 2D: min((5 + 1) >> 1, 4) + offset[1] (= 1) = 3 + 1 = 4.
        assert_eq!(
            get_nz_map_ctx_from_stats(5, 1, bhl, tx_size, TX_CLASS_2D as TX_CLASS),
            4
        );
        // HORIZ at col = 1 (coeff_idx = 4): min((6 + 1) >> 1, 4) + NZ_MAP_CTX_5.
        assert_eq!(
            get_nz_map_ctx_from_stats(6, 4, bhl, tx_size, TX_CLASS_HORIZ as TX_CLASS),
            3 + NZ_MAP_CTX_5
        );
        // VERT at row = 2 (coeff_idx = 2): min((10 + 1) >> 1, 4) + NZ_MAP_CTX_10.
        assert_eq!(
            get_nz_map_ctx_from_stats(10, 2, bhl, tx_size, TX_CLASS_VERT as TX_CLASS),
            4 + NZ_MAP_CTX_10
        );

        // `get_br_ctx_from_pos` at c = 0:
        // 2D: mag = 2 + 3 + 4 = 9 -> min((9+1)>>1, 6) = 5.
        assert_eq!(
            get_br_ctx_from_pos(&levels, 0, bhl, TX_CLASS_2D as TX_CLASS),
            5
        );
        // HORIZ: mag = 2 + 3 + 2 = 7 -> min((7+1)>>1, 6) = 4.
        assert_eq!(
            get_br_ctx_from_pos(&levels, 0, bhl, TX_CLASS_HORIZ as TX_CLASS),
            4
        );
        // VERT: mag = 2 + 3 + 5 = 10 -> min((10+1)>>1, 6) = 5.
        assert_eq!(
            get_br_ctx_from_pos(&levels, 0, bhl, TX_CLASS_VERT as TX_CLASS),
            5
        );

        // EOB helpers & padded index.
        assert_eq!(get_br_ctx_eob(0, bhl, TX_CLASS_2D as TX_CLASS), 0);
        assert_eq!(get_br_ctx_eob(5, bhl, TX_CLASS_2D as TX_CLASS), 7); // col=1, row=1
        assert_eq!(get_br_ctx_eob(10, bhl, TX_CLASS_2D as TX_CLASS), 14); // col=2, row=2
        assert_eq!(get_lower_levels_ctx_eob(bhl, 4, 0), 0);
        assert_eq!(get_lower_levels_ctx_eob(bhl, 4, 2), 1);
        assert_eq!(get_lower_levels_ctx_eob(bhl, 4, 4), 2);
        assert_eq!(get_lower_levels_ctx_eob(bhl, 4, 5), 3);
        assert_eq!(get_padded_idx(5, bhl), 5 + (1 << TX_PAD_HOR_LOG2));
    }
}
