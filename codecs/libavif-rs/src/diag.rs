// Copyright 2021 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/diag.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    fn vsnprintf(
        __str: *mut core::ffi::c_char,
        __size: usize,
        __format: *const core::ffi::c_char,
        _: va_list,
    ) -> i32;
}
pub type __builtin_va_list = *mut core::ffi::c_char;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifDiagnostics {
    pub error: [core::ffi::c_char; 256],
}
pub type va_list<'a> = core::ffi::VaList<'a>;
pub const AVIF_DIAGNOSTICS_ERROR_BUFFER_SIZE: i32 = 256 as i32;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDiagnosticsClearError")]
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
    (*diag)
        .error[(AVIF_DIAGNOSTICS_ERROR_BUFFER_SIZE - 1 as i32) as usize] = '\0'
        as i32 as core::ffi::c_char;
}
