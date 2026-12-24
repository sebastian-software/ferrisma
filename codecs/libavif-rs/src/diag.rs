// Copyright 2021 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/diag.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

extern "C" {
    fn vsnprintf(
        __str: *mut core::ffi::c_char,
        __size: usize,
        __format: *const core::ffi::c_char,
        _: core::ffi::VaList,
    ) -> i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifDiagnosticsClearError"
)]
pub unsafe extern "C" fn avifDiagnosticsClearError(mut diag: *mut avifDiagnostics) {
    *((*diag).error).as_mut_ptr() = '\0' as i32 as core::ffi::c_char;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDiagnosticsPrintf")]
pub unsafe extern "C" fn avifDiagnosticsPrintf(
    mut diag: *mut avifDiagnostics,
    mut format: *const core::ffi::c_char,
    mut args: ...
) {
    if diag.is_null() {
        return;
    }
    if *((*diag).error).as_mut_ptr() != 0 {
        return;
    }
    let args_0 = args.clone();
    vsnprintf(
        ((*diag).error).as_mut_ptr(),
        AVIF_DIAGNOSTICS_ERROR_BUFFER_SIZE as usize,
        format,
        args_0,
    );
    (*diag).error[(AVIF_DIAGNOSTICS_ERROR_BUFFER_SIZE - 1 as i32) as usize] =
        '\0' as i32 as core::ffi::c_char;
}
