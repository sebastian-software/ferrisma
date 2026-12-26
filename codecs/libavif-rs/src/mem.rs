// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/mem.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use std::alloc::{alloc, alloc_zeroed, Layout};

use libc::{calloc, free, malloc};

use crate::types::{avifResult, AVIF_RESULT_OUT_OF_MEMORY};

/// A type of samples.
///
/// # Safety
///
/// A value of zeros must be valid.
pub(crate) unsafe trait Sample: Copy {}

// SAFETY: all values are valid.
unsafe impl Sample for u8 {}
// SAFETY: all values are valid.
unsafe impl Sample for u16 {}

/// A vector of zeros. For a large one, this is faster than to store them, because new pages of
/// the system are already zero.
pub(crate) fn zeroed_vec<T: Sample>(len: usize) -> Result<Vec<T>, avifResult> {
    let layout = Layout::array::<T>(len).map_err(|_| AVIF_RESULT_OUT_OF_MEMORY)?;
    if layout.size() == 0 {
        return Ok(Vec::new());
    }
    // SAFETY: the layout has a size, and it is the one that a vector with this capacity has. All
    // values are zero, which is valid for `T`.
    unsafe {
        let memory = alloc_zeroed(layout).cast::<T>();
        if memory.is_null() {
            return Err(AVIF_RESULT_OUT_OF_MEMORY);
        }
        Ok(Vec::from_raw_parts(memory, len, len))
    }
}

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

pub unsafe fn avifAlloc(size: usize) -> *mut core::ffi::c_void {
    if size == 0 {
        return core::ptr::null_mut();
    }
    malloc(size)
}
pub unsafe fn avifCalloc(count: usize, size: usize) -> *mut core::ffi::c_void {
    calloc(count, size)
}
pub unsafe fn avifFree(p: *mut core::ffi::c_void) {
    free(p);
}
