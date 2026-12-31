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

// Translated by hand from upstream/aom/av1/common/x86/av1_inv_txfm_ssse3.h
// (ADR 0056, ADR 0058). Only the items that the high-bitdepth inverse
// transforms (highbd_inv_txfm_sse4.c, highbd_inv_txfm_avx2.c) use are
// translated: the eob helpers; the tables are in inv_txfm_tables.rs. The
// btf_16_* macros, round_shift_16bit_ssse3, and the prototypes of
// av1_inv_txfm_ssse3.c belong to the low-bitdepth transforms and are left out.
//
// Translation notes:
// - The helpers use no intrinsics; they carry `ssse3`, the flag of the
//   header's own translation unit, and inline into SSE4.1 and AVX2 callers.
// - `int *` out-parameters stay raw pointers.
#![allow(non_upper_case_globals, dead_code)]

// From av1/common/enums.h.
type TX_SIZE = u8;

// 1D itx types
pub const ITX_TYPES_1D: i32 = 3;

#[inline]
#[target_feature(enable = "ssse3")]
pub(crate) fn get_eobx_eoby_scan_default_val(tx_size: TX_SIZE, eob: i32) -> (i32, i32) {
    if eob == 1 {
        return (0, 0);
    }
    let tx_w_log2: i32 = tx_size_wide_log2_eob[tx_size as usize];
    let eob_row: i32 = (eob - 1) >> tx_w_log2;
    let eobxy: i32 = av1_eob_to_eobxy_default[tx_size as usize][eob_row as usize] as i32;
    (eobxy & 0xFF, eobxy >> 8)
}

#[inline]
#[target_feature(enable = "ssse3")]
pub unsafe fn get_eobx_eoby_scan_default(eobx: *mut i32, eoby: *mut i32, tx_size: TX_SIZE,
                                         eob: i32) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and `eobx` and `eoby`
    // are valid, writable `i32` pointers.
    let (x, y) = get_eobx_eoby_scan_default_val(tx_size, eob);
    *eobx = x;
    *eoby = y;
}

#[inline]
#[target_feature(enable = "ssse3")]
pub(crate) fn get_eobx_eoby_scan_h_identity_val(tx_size: TX_SIZE, mut eob: i32) -> (i32, i32) {
    eob -= 1;
    let txfm_size_col: i32 = tx_size_wide[tx_size as usize];
    let eobx_max: i32 = AOMMIN(32, txfm_size_col) - 1;
    let x = if eob >= eobx_max { eobx_max } else { eob_fill[eob as usize] };
    let temp_eoby: i32 = eob / (eobx_max + 1);
    debug_assert!(temp_eoby < 32);
    (x, eob_fill[temp_eoby as usize])
}

#[inline]
#[target_feature(enable = "ssse3")]
pub unsafe fn get_eobx_eoby_scan_h_identity(eobx: *mut i32, eoby: *mut i32, tx_size: TX_SIZE,
                                            eob: i32) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and `eobx` and `eoby`
    // are valid, writable `i32` pointers.
    let (x, y) = get_eobx_eoby_scan_h_identity_val(tx_size, eob);
    *eobx = x;
    *eoby = y;
}

#[inline]
#[target_feature(enable = "ssse3")]
pub(crate) fn get_eobx_eoby_scan_v_identity_val(tx_size: TX_SIZE, mut eob: i32) -> (i32, i32) {
    eob -= 1;
    let txfm_size_row: i32 = tx_size_high[tx_size as usize];
    let eoby_max: i32 = AOMMIN(32, txfm_size_row) - 1;
    let x = eob_fill[(eob / (eoby_max + 1)) as usize];
    let y = if eob >= eoby_max { eoby_max } else { eob_fill[eob as usize] };
    (x, y)
}

#[inline]
#[target_feature(enable = "ssse3")]
pub unsafe fn get_eobx_eoby_scan_v_identity(eobx: *mut i32, eoby: *mut i32, tx_size: TX_SIZE,
                                            eob: i32) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and `eobx` and `eoby`
    // are valid, writable `i32` pointers.
    let (x, y) = get_eobx_eoby_scan_v_identity_val(tx_size, eob);
    *eobx = x;
    *eoby = y;
}
