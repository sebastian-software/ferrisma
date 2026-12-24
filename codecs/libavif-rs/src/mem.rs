// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/mem.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    fn malloc(__size: usize) -> *mut core::ffi::c_void;
    fn calloc(__count: usize, __size: usize) -> *mut core::ffi::c_void;
    fn free(_: *mut core::ffi::c_void);
}
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifAlloc")]
pub unsafe extern "C" fn avifAlloc(mut size: usize) -> *mut core::ffi::c_void {
    if size == 0 as usize {
        return NULL;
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
