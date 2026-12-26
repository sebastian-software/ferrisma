// Copyright 2020 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/io.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::mem::{avifCalloc, avifFree};
use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifIOMemoryReader {
    pub io: avifIO,
    pub rodata: avifROData,
}
pub unsafe fn avifIODestroy(io: *mut avifIO) {
    if !io.is_null() && (*io).destroy.is_some() {
        (*io).destroy.expect("non-null function pointer")(io as *mut avifIO);
    }
}
unsafe fn avifIOMemoryReaderRead(
    io: *mut avifIO,
    readFlags: u32,
    offset: u64,
    mut size: usize,
    out: *mut avifROData,
) -> avifResult {
    if readFlags != 0 {
        return AVIF_RESULT_IO_ERROR;
    }
    let reader: *mut avifIOMemoryReader = io as *mut avifIOMemoryReader;
    if offset > (*reader).rodata.size as u64 {
        return AVIF_RESULT_IO_ERROR;
    }
    let availableSize: u64 = ((*reader).rodata.size as u64).wrapping_sub(offset);
    if size as u64 > availableSize {
        size = availableSize as usize;
    }
    (*out).data = if offset != 0 {
        (*reader).rodata.data.offset(offset as isize)
    } else {
        (*reader).rodata.data
    };
    (*out).size = size;
    AVIF_RESULT_OK
}
unsafe fn avifIOMemoryReaderDestroy(io: *mut avifIO) {
    avifFree(io as *mut core::ffi::c_void);
}
pub unsafe fn avifIOCreateMemoryReader(data: *const u8, size: usize) -> *mut avifIO {
    let reader: *mut avifIOMemoryReader =
        avifCalloc(1, size_of::<avifIOMemoryReader>()) as *mut avifIOMemoryReader;
    if reader.is_null() {
        return core::ptr::null_mut();
    }
    (*reader).io.destroy =
        Some(avifIOMemoryReaderDestroy as unsafe fn(*mut avifIO) -> ()) as avifIODestroyFunc;
    (*reader).io.read = Some(
        avifIOMemoryReaderRead
            as unsafe fn(*mut avifIO, u32, u64, usize, *mut avifROData) -> avifResult,
    ) as avifIOReadFunc;
    (*reader).io.sizeHint = size as u64;
    (*reader).io.persistent = AVIF_TRUE;
    (*reader).rodata.data = data;
    (*reader).rodata.size = size;
    reader as *mut avifIO
}
