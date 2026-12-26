// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/utils.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::mem::{avifAlloc, avifFree};
use crate::types::*;
use libc::{memcpy, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifArrayInternal {
    pub ptr: *mut u8,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
/// Rounds halves up, as the C source does everywhere.
#[inline]
pub(crate) fn round_half_up(value: f32) -> f32 {
    (value + 0.5).floor()
}
/// An empty vector for `capacity` elements. As in C, an allocation that fails is an
/// error of the caller and does not end the process.
pub(crate) fn vec_with_capacity<T>(capacity: usize) -> Result<Vec<T>, avifResult> {
    let mut vec = Vec::new();
    vec.try_reserve_exact(capacity)
        .map_err(|_| AVIF_RESULT_OUT_OF_MEMORY)?;
    Ok(vec)
}
/// Appends a value. As in `avifArrayPush`, an array has at most 2^31 elements, and an
/// allocation that fails is an error of the caller.
pub(crate) fn push<T>(vec: &mut Vec<T>, value: T) -> Result<&mut T, avifResult> {
    if vec.len() >= 1 << 31 || vec.try_reserve(1).is_err() {
        return Err(AVIF_RESULT_OUT_OF_MEMORY);
    }
    Ok(vec.push_mut(value))
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifArrayCreate")]
pub unsafe extern "C" fn avifArrayCreate(
    arrayStruct: *mut core::ffi::c_void,
    elementSize: u32,
    initialCapacity: u32,
) -> avifBool {
    let arr: *mut avifArrayInternal = arrayStruct as *mut avifArrayInternal;
    (*arr).elementSize = if elementSize != 0 { elementSize } else { 1 };
    (*arr).count = 0;
    (*arr).capacity = initialCapacity;
    if (*arr).capacity as usize > usize::MAX.wrapping_div((*arr).elementSize as usize) {
        (*arr).ptr = core::ptr::null_mut();
        (*arr).capacity = 0;
        return AVIF_FALSE;
    }
    let byteCount: usize = ((*arr).elementSize as usize).wrapping_mul((*arr).capacity as usize);
    (*arr).ptr = avifAlloc(byteCount) as *mut u8;
    if (*arr).ptr.is_null() {
        (*arr).capacity = 0;
        return AVIF_FALSE;
    }
    memset((*arr).ptr as *mut core::ffi::c_void, 0, byteCount);
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifArrayPush")]
pub unsafe extern "C" fn avifArrayPush(
    arrayStruct: *mut core::ffi::c_void,
) -> *mut core::ffi::c_void {
    let arr: *mut avifArrayInternal = arrayStruct as *mut avifArrayInternal;
    if (*arr).count == (*arr).capacity {
        let oldPtr: *mut u8 = (*arr).ptr;
        let oldByteCount: usize =
            ((*arr).elementSize as usize).wrapping_mul((*arr).capacity as usize);
        if oldByteCount > usize::MAX.wrapping_div(2) || (*arr).capacity > u32::MAX.wrapping_div(2) {
            return core::ptr::null_mut();
        }
        let newByteCount: usize = oldByteCount.wrapping_mul(2);
        let newPtr: *mut u8 = avifAlloc(newByteCount) as *mut u8;
        if newPtr.is_null() {
            return core::ptr::null_mut();
        }
        (*arr).ptr = newPtr;
        memset(
            (*arr).ptr.add(oldByteCount) as *mut core::ffi::c_void,
            0,
            oldByteCount,
        );
        memcpy(
            (*arr).ptr as *mut core::ffi::c_void,
            oldPtr as *const core::ffi::c_void,
            oldByteCount,
        );
        (*arr).capacity = (*arr).capacity.wrapping_mul(2);
        avifFree(oldPtr as *mut core::ffi::c_void);
    }
    (*arr).count = (*arr).count.wrapping_add(1);
    (*arr)
        .ptr
        .add(((*arr).count.wrapping_sub(1) as usize).wrapping_mul((*arr).elementSize as usize))
        as *mut core::ffi::c_void
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifArrayPop")]
pub unsafe extern "C" fn avifArrayPop(arrayStruct: *mut core::ffi::c_void) {
    let arr: *mut avifArrayInternal = arrayStruct as *mut avifArrayInternal;
    (*arr).count = (*arr).count.wrapping_sub(1);
    memset(
        (*arr)
            .ptr
            .add(((*arr).count as usize).wrapping_mul((*arr).elementSize as usize))
            as *mut core::ffi::c_void,
        0,
        (*arr).elementSize as usize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifArrayDestroy")]
pub unsafe extern "C" fn avifArrayDestroy(arrayStruct: *mut core::ffi::c_void) {
    let arr: *mut avifArrayInternal = arrayStruct as *mut avifArrayInternal;
    if !(*arr).ptr.is_null() {
        avifFree((*arr).ptr as *mut core::ffi::c_void);
        (*arr).ptr = core::ptr::null_mut();
    }
    memset(
        arr as *mut core::ffi::c_void,
        0,
        size_of::<avifArrayInternal>(),
    );
}
