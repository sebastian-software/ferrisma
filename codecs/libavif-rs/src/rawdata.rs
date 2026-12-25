// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/rawdata.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::mem::{avifAlloc, avifFree};
use crate::types::*;
use libc::memcpy;

/// Like `slice::from_raw_parts`, but accepts null for no data, as C does.
///
/// # Safety
///
/// Unless `size` is zero, `data` must be valid for reads of `size` initialized
/// bytes, and nothing may write to them during `'a`.
pub(crate) unsafe fn slice_from_raw<'a>(data: *const u8, size: usize) -> &'a [u8] {
    if size == 0 {
        return &[];
    }
    // SAFETY: the caller guarantees it.
    unsafe { core::slice::from_raw_parts(data, size) }
}

impl avifROData {
    /// The bytes that the structure points to.
    ///
    /// # Safety
    ///
    /// As for [`slice_from_raw`], for as long as `self` is borrowed.
    pub(crate) unsafe fn as_slice(&self) -> &[u8] {
        // SAFETY: the caller guarantees it.
        unsafe { slice_from_raw(self.data, self.size) }
    }
}

impl avifRWData {
    /// The bytes that the structure points to.
    ///
    /// # Safety
    ///
    /// As for [`slice_from_raw`], for as long as `self` is borrowed.
    pub(crate) unsafe fn as_slice(&self) -> &[u8] {
        // SAFETY: the caller guarantees it.
        unsafe { slice_from_raw(self.data, self.size) }
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWDataRealloc")]
pub unsafe extern "C" fn avifRWDataRealloc(raw: *mut avifRWData, newSize: usize) -> avifResult {
    if (*raw).size != newSize {
        if newSize == 0 {
            avifRWDataFree(raw);
            return AVIF_RESULT_OK;
        }
        let newData: *mut u8 = avifAlloc(newSize) as *mut u8;
        if newData.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if (*raw).size != 0 {
            memcpy(
                newData as *mut core::ffi::c_void,
                (*raw).data as *const core::ffi::c_void,
                if (*raw).size < newSize {
                    (*raw).size
                } else {
                    newSize
                },
            );
        }
        avifFree((*raw).data as *mut core::ffi::c_void);
        (*raw).data = newData;
        (*raw).size = newSize;
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWDataSet")]
pub unsafe extern "C" fn avifRWDataSet(
    raw: *mut avifRWData,
    data: *const u8,
    len: usize,
) -> avifResult {
    if len != 0 {
        let result__: avifResult = avifRWDataRealloc(raw, len);
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        memcpy(
            (*raw).data as *mut core::ffi::c_void,
            data as *const core::ffi::c_void,
            len,
        );
    } else {
        avifRWDataFree(raw);
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWDataFree")]
pub unsafe extern "C" fn avifRWDataFree(raw: *mut avifRWData) {
    avifFree((*raw).data as *mut core::ffi::c_void);
    (*raw).data = core::ptr::null_mut();
    (*raw).size = 0;
}
