// Copyright 2020 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/io.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::mem::{avifCalloc, avifFree};
use crate::rawdata::{avifRWDataFree, avifRWDataRealloc};
use crate::types::*;
use libc::{fclose, ferror, fopen, fread, FILE, SEEK_END, SEEK_SET};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifIOMemoryReader {
    pub io: avifIO,
    pub rodata: avifROData,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifIOFileReader {
    pub io: avifIO,
    pub buffer: avifRWData,
    pub f: *mut FILE,
}
pub const AVIF_OFF_MAX: i64 = i64::MAX;
unsafe extern "C" fn avif_fseeko(stream: *mut FILE, offset: i64, whence: i32) -> i32 {
    crate::platform::fseeko(stream, offset, whence)
}
unsafe extern "C" fn avif_ftello(stream: *mut FILE) -> i64 {
    crate::platform::ftello(stream)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifIODestroy")]
pub unsafe extern "C" fn avifIODestroy(io: *mut avifIO) {
    if !io.is_null() && (*io).destroy.is_some() {
        (*io).destroy.expect("non-null function pointer")(io as *mut avifIO);
    }
}
unsafe extern "C" fn avifIOMemoryReaderRead(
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
unsafe extern "C" fn avifIOMemoryReaderDestroy(io: *mut avifIO) {
    avifFree(io as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifIOCreateMemoryReader"
)]
pub unsafe extern "C" fn avifIOCreateMemoryReader(data: *const u8, size: usize) -> *mut avifIO {
    let reader: *mut avifIOMemoryReader =
        avifCalloc(1, size_of::<avifIOMemoryReader>()) as *mut avifIOMemoryReader;
    if reader.is_null() {
        return core::ptr::null_mut();
    }
    (*reader).io.destroy =
        Some(avifIOMemoryReaderDestroy as unsafe extern "C" fn(*mut avifIO) -> ())
            as avifIODestroyFunc;
    (*reader).io.read = Some(
        avifIOMemoryReaderRead
            as unsafe extern "C" fn(*mut avifIO, u32, u64, usize, *mut avifROData) -> avifResult,
    ) as avifIOReadFunc;
    (*reader).io.sizeHint = size as u64;
    (*reader).io.persistent = AVIF_TRUE;
    (*reader).rodata.data = data;
    (*reader).rodata.size = size;
    reader as *mut avifIO
}
unsafe extern "C" fn avifIOFileReaderRead(
    io: *mut avifIO,
    readFlags: u32,
    offset: u64,
    mut size: usize,
    out: *mut avifROData,
) -> avifResult {
    if readFlags != 0 {
        return AVIF_RESULT_IO_ERROR;
    }
    let reader: *mut avifIOFileReader = io as *mut avifIOFileReader;
    if offset > (*reader).io.sizeHint {
        return AVIF_RESULT_IO_ERROR;
    }
    let availableSize: u64 = (*reader).io.sizeHint.wrapping_sub(offset);
    if size as u64 > availableSize {
        size = availableSize as usize;
    }
    if size > 0 {
        if offset > AVIF_OFF_MAX as u64 {
            return AVIF_RESULT_IO_ERROR;
        }
        if (*reader).buffer.size < size {
            let result__: avifResult = avifRWDataRealloc(&mut (*reader).buffer, size);
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
        }
        if avif_fseeko((*reader).f, offset as i64, SEEK_SET) != 0 {
            return AVIF_RESULT_IO_ERROR;
        }
        let bytesRead: usize = fread(
            (*reader).buffer.data as *mut core::ffi::c_void,
            1,
            size,
            (*reader).f,
        );
        if size != bytesRead {
            if ferror((*reader).f) != 0 {
                return AVIF_RESULT_IO_ERROR;
            }
            size = bytesRead;
        }
    }
    (*out).data = (*reader).buffer.data;
    (*out).size = size;
    AVIF_RESULT_OK
}
unsafe extern "C" fn avifIOFileReaderDestroy(io: *mut avifIO) {
    let reader: *mut avifIOFileReader = io as *mut avifIOFileReader;
    fclose((*reader).f);
    avifRWDataFree(&mut (*reader).buffer);
    avifFree(io as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifIOCreateFileReader"
)]
pub unsafe extern "C" fn avifIOCreateFileReader(filename: *const core::ffi::c_char) -> *mut avifIO {
    let f: *mut FILE = fopen(filename, c"rb".as_ptr()) as *mut FILE;
    if f.is_null() {
        return core::ptr::null_mut();
    }
    if avif_fseeko(f, 0, SEEK_END) != 0 {
        fclose(f);
        return core::ptr::null_mut();
    }
    let fileSize: i64 = avif_ftello(f);
    if fileSize < 0 {
        fclose(f);
        return core::ptr::null_mut();
    }
    if avif_fseeko(f, 0, SEEK_SET) != 0 {
        fclose(f);
        return core::ptr::null_mut();
    }
    let reader: *mut avifIOFileReader =
        avifCalloc(1, size_of::<avifIOFileReader>()) as *mut avifIOFileReader;
    if reader.is_null() {
        fclose(f);
        return core::ptr::null_mut();
    }
    (*reader).f = f;
    (*reader).io.destroy = Some(avifIOFileReaderDestroy as unsafe extern "C" fn(*mut avifIO) -> ())
        as avifIODestroyFunc;
    (*reader).io.read = Some(
        avifIOFileReaderRead
            as unsafe extern "C" fn(*mut avifIO, u32, u64, usize, *mut avifROData) -> avifResult,
    ) as avifIOReadFunc;
    (*reader).io.sizeHint = fileSize as u64;
    (*reader).io.persistent = AVIF_FALSE;
    if avifRWDataRealloc(&mut (*reader).buffer, 1024) != AVIF_RESULT_OK {
        avifFree(reader as *mut core::ffi::c_void);
        fclose(f);
        return core::ptr::null_mut();
    }
    reader as *mut avifIO
}
