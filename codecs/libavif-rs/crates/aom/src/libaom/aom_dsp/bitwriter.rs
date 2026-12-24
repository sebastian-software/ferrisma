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

// Ported from upstream/aom/aom_dsp/bitwriter.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::entenc::{od_ec_enc_clear, od_ec_enc_done, od_ec_enc_init, od_ec_enc_tell};
use crate::types::*;
use libc::memcpy;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_start_encode")]
pub unsafe extern "C-unwind" fn aom_start_encode(w: *mut aom_writer, source: *mut u8, size: usize) {
    (*w).buffer = source;
    (*w).size = size;
    (*w).pos = 0 as u32;
    od_ec_enc_init(&raw mut (*w).ec, 62025 as u32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_stop_encode")]
pub unsafe extern "C-unwind" fn aom_stop_encode(w: *mut aom_writer) -> i32 {
    let mut nb_bits: i32 = 0;
    let mut bytes: u32 = 0;
    let mut data: *mut u8 = 0 as *mut u8;
    data = od_ec_enc_done(&raw mut (*w).ec, &raw mut bytes);
    if data.is_null() || bytes as usize > (*w).size {
        od_ec_enc_clear(&raw mut (*w).ec);
        return -1;
    }
    nb_bits = od_ec_enc_tell(&raw mut (*w).ec);
    memcpy(
        (*w).buffer as *mut core::ffi::c_void,
        data as *const core::ffi::c_void,
        bytes as usize,
    );
    (*w).pos = bytes as u32;
    od_ec_enc_clear(&raw mut (*w).ec);
    return nb_bits;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_tell_size")]
pub unsafe extern "C-unwind" fn aom_tell_size(w: *mut aom_writer) -> i32 {
    let nb_bits: i32 = od_ec_enc_tell(&raw mut (*w).ec) as i32;
    return nb_bits;
}
