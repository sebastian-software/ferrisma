// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/rawdata.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::mem::{avifAlloc, avifFree};
use crate::types::*;
use libc::memcpy;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWDataRealloc")]
pub unsafe extern "C" fn avifRWDataRealloc(
    mut raw: *mut avifRWData,
    mut newSize: usize,
) -> avifResult {
    if (*raw).size != newSize {
        if newSize == 0 as usize {
            avifRWDataFree(raw);
            return AVIF_RESULT_OK;
        }
        let mut newData: *mut u8 = avifAlloc(newSize) as *mut u8;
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
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWDataSet")]
pub unsafe extern "C" fn avifRWDataSet(
    mut raw: *mut avifRWData,
    mut data: *const u8,
    mut len: usize,
) -> avifResult {
    if len != 0 {
        let result__: avifResult = avifRWDataRealloc(raw, len) as avifResult;
        if result__ as u32 != AVIF_RESULT_OK as i32 as u32 {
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
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWDataFree")]
pub unsafe extern "C" fn avifRWDataFree(mut raw: *mut avifRWData) {
    avifFree((*raw).data as *mut core::ffi::c_void);
    (*raw).data = 0 as *mut u8;
    (*raw).size = 0 as usize;
}
