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

/// A buffer of the C allocator that a [`Writer`](crate::stream::Writer) fills.
pub(crate) struct GrowableBuffer<'a>(&'a mut avifRWData);

impl<'a> GrowableBuffer<'a> {
    /// # Safety
    ///
    /// `raw` must be empty or own an allocation of `avifAlloc` with `raw.size` bytes.
    /// The bytes need no value, except the one before the offset of a writer that is
    /// in the middle of a byte.
    pub unsafe fn new(raw: &'a mut avifRWData) -> Self {
        Self(raw)
    }

    pub fn len(&self) -> usize {
        self.0.size
    }

    /// Changes the size to a larger one. The new bytes are zero.
    pub fn grow(&mut self, size: usize) -> Result<(), avifResult> {
        let old_size = self.len();
        debug_assert!(size >= old_size);
        // SAFETY: `new` guarantees that the allocation belongs to `raw`.
        match unsafe { avifRWDataRealloc(self.0, size) } {
            AVIF_RESULT_OK => {
                self.write_zeros(old_size, size - old_size);
                Ok(())
            }
            error => Err(error),
        }
    }

    /// Changes the size to a smaller one. An empty buffer has no allocation.
    pub fn truncate(&mut self, size: usize) {
        if size >= self.len() {
            return;
        }
        if size == 0 {
            // SAFETY: `new` guarantees that the allocation belongs to `raw`.
            unsafe { avifRWDataFree(self.0) };
        } else {
            self.0.size = size;
        }
    }

    pub fn write(&mut self, offset: usize, bytes: &[u8]) {
        let target = self.range(offset, bytes.len());
        // SAFETY: `range` checked the target. `bytes` cannot overlap it, because the
        // buffer is borrowed mutably.
        unsafe { target.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) };
    }

    pub fn write_zeros(&mut self, offset: usize, count: usize) {
        let target = self.range(offset, count);
        // SAFETY: `range` checked the target.
        unsafe { target.write_bytes(0, count) };
    }

    /// The byte before the offset of a writer.
    pub fn byte_mut(&mut self, offset: usize) -> &mut u8 {
        // SAFETY: `range` checked the byte. It has a value: the writer calls this only
        // for the byte before its offset, which it wrote before or which `new`
        // guarantees.
        unsafe { &mut *self.range(offset, 1) }
    }

    /// The address of `count` bytes in the buffer.
    fn range(&mut self, offset: usize, count: usize) -> *mut u8 {
        assert!(offset <= self.len() && count <= self.len() - offset);
        self.0.data.wrapping_add(offset)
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
