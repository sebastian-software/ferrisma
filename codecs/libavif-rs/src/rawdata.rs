// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/rawdata.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::mem::{avifAlloc, avifFree};
use crate::stream::Buffer;
use crate::types::*;
use libc::memcpy;

/// Like `slice::from_raw_parts`, but accepts null for no data, as C does.
///
/// # Safety
///
/// Unless `len` is zero, `data` must be valid for reads of `len` initialized
/// elements, and nothing may write to them during `'a`.
pub(crate) unsafe fn slice_from_raw<'a, T>(data: *const T, len: usize) -> &'a [T] {
    if len == 0 {
        return &[];
    }
    // SAFETY: the caller guarantees it.
    unsafe { core::slice::from_raw_parts(data, len) }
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

/// A [`GrowableBuffer`] grows in steps of this size.
const BUFFER_INCREMENT: usize = 1024 * 1024;

/// A buffer of the C allocator that a [`Writer`](crate::stream::Writer) fills.
pub(crate) struct GrowableBuffer<'a>(&'a mut avifRWData);

impl<'a> GrowableBuffer<'a> {
    /// # Safety
    ///
    /// `raw` must be empty or own an allocation of `avifAlloc` with `raw.size` bytes
    /// that have values.
    pub unsafe fn new(raw: &'a mut avifRWData) -> Self {
        Self(raw)
    }
}

impl Buffer for GrowableBuffer<'_> {
    fn as_slice(&self) -> &[u8] {
        // SAFETY: `new` and `grow` guarantee that all bytes have values.
        unsafe { self.0.as_slice() }
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        if self.0.size == 0 {
            return &mut [];
        }
        // SAFETY: as for `as_slice`. The buffer is borrowed mutably.
        unsafe { core::slice::from_raw_parts_mut(self.0.data, self.0.size) }
    }

    fn grow(&mut self, size: usize) -> Result<(), avifResult> {
        let old_size = self.0.size;
        let size = size
            .max(old_size)
            .checked_next_multiple_of(BUFFER_INCREMENT)
            .ok_or(AVIF_RESULT_OUT_OF_MEMORY)?;
        // SAFETY: `new` guarantees that the allocation belongs to `raw`. The new bytes get
        // values before anything can use them.
        unsafe {
            match avifRWDataRealloc(self.0, size) {
                AVIF_RESULT_OK => {
                    let added = self.0.data.add(old_size);
                    added.write_bytes(0, size - old_size);
                    Ok(())
                }
                error => Err(error),
            }
        }
    }

    /// An empty buffer has no allocation.
    fn truncate(&mut self, size: usize) {
        if size >= self.0.size {
            return;
        }
        if size == 0 {
            // SAFETY: `new` guarantees that the allocation belongs to `raw`.
            unsafe { avifRWDataFree(self.0) };
        } else {
            self.0.size = size;
        }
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
