// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/mem.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use libc::{calloc, free, malloc};

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifAlloc")]
pub unsafe extern "C" fn avifAlloc(mut size: usize) -> *mut core::ffi::c_void {
    if size == 0 as usize {
        return core::ptr::null_mut();
    }
    return malloc(size);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCalloc")]
pub unsafe extern "C" fn avifCalloc(
    mut count: usize,
    mut size: usize,
) -> *mut core::ffi::c_void {
    return calloc(count, size);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFree")]
pub unsafe extern "C" fn avifFree(mut p: *mut core::ffi::c_void) {
    free(p);
}
