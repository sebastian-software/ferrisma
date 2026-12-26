// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/rawdata.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::c_api::check;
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
pub(crate) struct GrowableBuffer<'a> {
    raw: &'a mut avifRWData,
    /// How many bytes at the start of `raw` have values. The caller of the C API can have
    /// allocated the others without setting them.
    initialized: usize,
}

impl<'a> GrowableBuffer<'a> {
    /// # Safety
    ///
    /// `raw` must be empty or own an allocation of `avifAlloc` with `raw.size` bytes. The
    /// first `initialized` bytes must exist and have values.
    pub unsafe fn new(raw: &'a mut avifRWData, initialized: usize) -> Self {
        Self { raw, initialized }
    }
}

impl Buffer for GrowableBuffer<'_> {
    fn as_slice(&self) -> &[u8] {
        // SAFETY: `new` and `grow` guarantee that these bytes have values.
        unsafe { slice_from_raw(self.raw.data, self.initialized) }
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        if self.initialized == 0 {
            return &mut [];
        }
        // SAFETY: as for `as_slice`. The buffer is borrowed mutably.
        unsafe { core::slice::from_raw_parts_mut(self.raw.data, self.initialized) }
    }

    fn grow(&mut self, size: usize) -> Result<(), avifResult> {
        if size <= self.initialized {
            return Ok(());
        }
        let mut size = size;
        if size > self.raw.size {
            size = size
                .checked_next_multiple_of(BUFFER_INCREMENT)
                .ok_or(AVIF_RESULT_OUT_OF_MEMORY)?;
            // SAFETY: `new` guarantees that the allocation belongs to `raw`.
            check(unsafe { avifRWDataRealloc(self.raw, size) })?;
        }
        // All bytes of a new allocation get values, because the C API can skip some.
        // SAFETY: the allocation has at least `size` bytes, which are more than the ones with
        // values.
        unsafe {
            let added = self.raw.data.add(self.initialized);
            added.write_bytes(0, size - self.initialized);
        }
        self.initialized = size;
        Ok(())
    }

    /// An empty buffer has no allocation.
    fn truncate(&mut self, size: usize) {
        if size >= self.raw.size {
            return;
        }
        self.initialized = self.initialized.min(size);
        if size == 0 {
            // SAFETY: `new` guarantees that the allocation belongs to `raw`.
            unsafe { avifRWDataFree(self.raw) };
        } else {
            self.raw.size = size;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream::Writer;

    #[test]
    fn writers_accept_buffers_without_values() {
        let mut raw = avifRWData {
            data: core::ptr::null_mut(),
            size: 0,
        };
        unsafe {
            assert_eq!(avifRWDataRealloc(&mut raw, 5), AVIF_RESULT_OK);
            let mut writer = Writer::new(GrowableBuffer::new(&mut raw, 0));
            writer.write_bits(0b101, 3).unwrap();
            writer.write(b"abc").unwrap();
            assert_eq!(writer.written(), b"\xa0abc");
            writer.finish();
            assert_eq!(raw.as_slice(), b"\xa0abc");

            // The next bytes do not fit into the allocation.
            let mut writer = Writer::new(GrowableBuffer::new(&mut raw, 0));
            writer.write(b"123456").unwrap();
            writer.finish();
            assert_eq!(raw.as_slice(), b"123456");

            // Only the bytes that are written change.
            let mut writer = Writer::new(GrowableBuffer::new(&mut raw, 0));
            writer.write(b"xy").unwrap();
            assert_eq!(raw.as_slice(), b"xy3456");

            let mut writer = Writer::new(GrowableBuffer::new(&mut raw, 0));
            writer.reserve(0).unwrap();
            writer.finish();
        }
        assert!(raw.data.is_null());
    }
}
