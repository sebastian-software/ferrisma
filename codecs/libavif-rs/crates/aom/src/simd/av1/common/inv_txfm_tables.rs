/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Tables of upstream/aom/av1/common/x86/av1_inv_txfm_ssse3.h and
// upstream/aom/av1/common/arm/av1_inv_txfm_neon.h (ADR 0056, ADR 0058). The
// two headers have the same tables, so the Neon and x86 inverse transforms
// share this copy.
//
// The DECLARE_ALIGNED(16, ...) alignment of the eob tables is not needed: they
// are only read element by element.
#![forbid(unsafe_code)]
#![allow(non_camel_case_types, non_upper_case_globals)]

// 1D itx types: `enum { ... } UENUM1BYTE(ITX_TYPE_1D)` is one byte wide.
pub(crate) type ITX_TYPE_1D = u8;
const IDCT_1D: ITX_TYPE_1D = 0;
const IADST_1D: ITX_TYPE_1D = 1;
const IFLIPADST_1D: ITX_TYPE_1D = IADST_1D;
const IIDENTITY_1D: ITX_TYPE_1D = 2;

pub(crate) static vitx_1d_tab: [ITX_TYPE_1D; 16] = [
    IDCT_1D,
    IADST_1D,
    IDCT_1D,
    IADST_1D,
    IFLIPADST_1D,
    IDCT_1D,
    IFLIPADST_1D,
    IADST_1D,
    IFLIPADST_1D,
    IIDENTITY_1D,
    IDCT_1D,
    IIDENTITY_1D,
    IADST_1D,
    IIDENTITY_1D,
    IFLIPADST_1D,
    IIDENTITY_1D,
];

pub(crate) static hitx_1d_tab: [ITX_TYPE_1D; 16] = [
    IDCT_1D,
    IDCT_1D,
    IADST_1D,
    IADST_1D,
    IDCT_1D,
    IFLIPADST_1D,
    IFLIPADST_1D,
    IFLIPADST_1D,
    IADST_1D,
    IIDENTITY_1D,
    IIDENTITY_1D,
    IDCT_1D,
    IIDENTITY_1D,
    IADST_1D,
    IIDENTITY_1D,
    IFLIPADST_1D,
];

static av1_eob_to_eobxy_8x8_default: [i16; 8] = [
    0x0707, 0x0707, 0x0707, 0x0707, 0x0707, 0x0707, 0x0707, 0x0707,
];

static av1_eob_to_eobxy_16x16_default: [i16; 16] = [
    0x0707, 0x0707, 0x0f0f, 0x0f0f, 0x0f0f, 0x0f0f, 0x0f0f, 0x0f0f, 0x0f0f, 0x0f0f, 0x0f0f, 0x0f0f,
    0x0f0f, 0x0f0f, 0x0f0f, 0x0f0f,
];

static av1_eob_to_eobxy_32x32_default: [i16; 32] = [
    0x0707, 0x0f0f, 0x0f0f, 0x0f0f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f,
    0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f,
    0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f, 0x1f1f,
];

static av1_eob_to_eobxy_8x16_default: [i16; 16] = [
    0x0707, 0x0707, 0x0707, 0x0707, 0x0707, 0x0f07, 0x0f07, 0x0f07, 0x0f07, 0x0f07, 0x0f07, 0x0f07,
    0x0f07, 0x0f07, 0x0f07, 0x0f07,
];

static av1_eob_to_eobxy_16x8_default: [i16; 8] = [
    0x0707, 0x0707, 0x070f, 0x070f, 0x070f, 0x070f, 0x070f, 0x070f,
];

static av1_eob_to_eobxy_16x32_default: [i16; 32] = [
    0x0707, 0x0707, 0x0f0f, 0x0f0f, 0x0f0f, 0x0f0f, 0x0f0f, 0x0f0f, 0x0f0f, 0x1f0f, 0x1f0f, 0x1f0f,
    0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f,
    0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f, 0x1f0f,
];

static av1_eob_to_eobxy_32x16_default: [i16; 16] = [
    0x0707, 0x0f0f, 0x0f0f, 0x0f0f, 0x0f1f, 0x0f1f, 0x0f1f, 0x0f1f, 0x0f1f, 0x0f1f, 0x0f1f, 0x0f1f,
    0x0f1f, 0x0f1f, 0x0f1f, 0x0f1f,
];

static av1_eob_to_eobxy_8x32_default: [i16; 32] = [
    0x0707, 0x0707, 0x0707, 0x0707, 0x0707, 0x0f07, 0x0f07, 0x0f07, 0x0f07, 0x0f07, 0x0f07, 0x0f07,
    0x0f07, 0x1f07, 0x1f07, 0x1f07, 0x1f07, 0x1f07, 0x1f07, 0x1f07, 0x1f07, 0x1f07, 0x1f07, 0x1f07,
    0x1f07, 0x1f07, 0x1f07, 0x1f07, 0x1f07, 0x1f07, 0x1f07, 0x1f07,
];

static av1_eob_to_eobxy_32x8_default: [i16; 8] = [
    0x0707, 0x070f, 0x070f, 0x071f, 0x071f, 0x071f, 0x071f, 0x071f,
];

/// The eob tables by transform size, empty for the sizes that have none (NULL
/// in the original).
pub(crate) static av1_eob_to_eobxy_default: [&[i16]; 19] = [
    &[],
    &av1_eob_to_eobxy_8x8_default,
    &av1_eob_to_eobxy_16x16_default,
    &av1_eob_to_eobxy_32x32_default,
    &av1_eob_to_eobxy_32x32_default,
    &[],
    &[],
    &av1_eob_to_eobxy_8x16_default,
    &av1_eob_to_eobxy_16x8_default,
    &av1_eob_to_eobxy_16x32_default,
    &av1_eob_to_eobxy_32x16_default,
    &av1_eob_to_eobxy_32x32_default,
    &av1_eob_to_eobxy_32x32_default,
    &[],
    &[],
    &av1_eob_to_eobxy_8x32_default,
    &av1_eob_to_eobxy_32x8_default,
    &av1_eob_to_eobxy_16x32_default,
    &av1_eob_to_eobxy_32x16_default,
];

pub(crate) static lowbd_txfm_all_1d_zeros_idx: [i32; 32] = [
    0, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
];

// Transform block width in log2 for eob (size of 64 map to 32)
pub(crate) static tx_size_wide_log2_eob: [i32; 19] =
    [2, 3, 4, 5, 5, 2, 3, 3, 4, 4, 5, 5, 5, 2, 4, 3, 5, 4, 5];

pub(crate) static eob_fill: [i32; 32] = [
    0, 7, 7, 7, 7, 7, 7, 7, 15, 15, 15, 15, 15, 15, 15, 15, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31,
    31, 31, 31, 31, 31, 31,
];
