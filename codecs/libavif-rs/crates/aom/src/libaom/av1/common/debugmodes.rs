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

// Ported from upstream/aom/av1/common/debugmodes.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::{fclose, fopen, fprintf, fseek, fwrite};

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_print_uncompressed_frame_header"
)]
pub unsafe extern "C-unwind" fn av1_print_uncompressed_frame_header(
    data: *const u8,
    size: i32,
    filename: *const core::ffi::c_char,
) {
    let hdrFile: *mut FILE =
        fopen(filename, b"w\0" as *const u8 as *const core::ffi::c_char) as *mut FILE;
    if hdrFile.is_null() {
        return;
    }
    fwrite(
        data as *const core::ffi::c_void,
        size as usize,
        ::core::mem::size_of::<u8>() as usize,
        hdrFile,
    );
    let mut zero: u8 = 0 as u8;
    fseek(hdrFile, 1 as core::ffi::c_long, libc::SEEK_SET);
    fwrite(
        &raw mut zero as *mut u8 as *const core::ffi::c_void,
        1 as usize,
        ::core::mem::size_of::<u8>() as usize,
        hdrFile,
    );
    fclose(hdrFile);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_print_frame_contexts"
)]
pub unsafe extern "C-unwind" fn av1_print_frame_contexts(
    fc: *const FRAME_CONTEXT,
    filename: *const core::ffi::c_char,
) {
    let fcFile: *mut FILE =
        fopen(filename, b"w\0" as *const u8 as *const core::ffi::c_char) as *mut FILE;
    if fcFile.is_null() {
        return;
    }
    let mut fcp: *const u16 = fc as *mut u16;
    let n_contexts: u32 = (::core::mem::size_of::<FRAME_CONTEXT>() as usize)
        .wrapping_div(::core::mem::size_of::<u16>() as usize) as u32;
    let mut i: u32 = 0;
    i = 0 as u32;
    while i < n_contexts {
        let fresh0 = fcp;
        fcp = fcp.offset(1);
        fprintf(
            fcFile,
            b"%d \0" as *const u8 as *const core::ffi::c_char,
            *fresh0 as i32,
        );
        i = i.wrapping_add(1);
    }
    fclose(fcFile);
}
