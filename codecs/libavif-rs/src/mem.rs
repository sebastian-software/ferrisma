// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/mem.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use std::alloc::{alloc, Layout};

use libc::{calloc, free, malloc};

/// A box, or `None` if the allocation fails. `Box::new` would end the process.
pub(crate) fn try_box<T>(value: T) -> Option<Box<T>> {
    const { assert!(size_of::<T>() != 0) };
    // SAFETY: the layout has a size. The memory is new and has this layout, so the box can
    // own it as soon as it has a value.
    unsafe {
        let memory = alloc(Layout::new::<T>()).cast::<T>();
        if memory.is_null() {
            return None;
        }
        memory.write(value);
        Some(Box::from_raw(memory))
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifAlloc")]
pub unsafe extern "C" fn avifAlloc(size: usize) -> *mut core::ffi::c_void {
    if size == 0 {
        return core::ptr::null_mut();
    }
    malloc(size)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCalloc")]
pub unsafe extern "C" fn avifCalloc(count: usize, size: usize) -> *mut core::ffi::c_void {
    calloc(count, size)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFree")]
pub unsafe extern "C" fn avifFree(p: *mut core::ffi::c_void) {
    free(p);
}
