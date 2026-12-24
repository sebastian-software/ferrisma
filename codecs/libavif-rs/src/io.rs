// Copyright 2020 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/io.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use crate::mem::{avifCalloc, avifFree};
use crate::rawdata::{avifRWDataFree, avifRWDataRealloc};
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
unsafe extern "C" fn avif_fseeko(
    mut stream: *mut FILE,
    mut offset: i64,
    mut whence: i32,
) -> i32 {
    return crate::platform::fseeko(stream, offset, whence);
}
unsafe extern "C" fn avif_ftello(mut stream: *mut FILE) -> i64 {
    return crate::platform::ftello(stream) as i64;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifIODestroy")]
pub unsafe extern "C" fn avifIODestroy(mut io: *mut avifIO) {
    if !io.is_null() && ((*io).destroy).is_some() {
        ((*io).destroy).expect("non-null function pointer")(io as *mut avifIO);
    }
}
unsafe extern "C" fn avifIOMemoryReaderRead(
    mut io: *mut avifIO,
    mut readFlags: u32,
    mut offset: u64,
    mut size: usize,
    mut out: *mut avifROData,
) -> avifResult {
    if readFlags != 0 as u32 {
        return AVIF_RESULT_IO_ERROR;
    }
    let mut reader: *mut avifIOMemoryReader = io as *mut avifIOMemoryReader;
    if offset > (*reader).rodata.size as u64 {
        return AVIF_RESULT_IO_ERROR;
    }
    let mut availableSize: u64 = ((*reader).rodata.size as u64)
        .wrapping_sub(offset);
    if size as u64 > availableSize {
        size = availableSize as usize;
    }
    (*out).data = if offset != 0 {
        ((*reader).rodata.data).offset(offset as isize)
    } else {
        (*reader).rodata.data
    };
    (*out).size = size;
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifIOMemoryReaderDestroy(mut io: *mut avifIO) {
    avifFree(io as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifIOCreateMemoryReader")]
pub unsafe extern "C" fn avifIOCreateMemoryReader(
    mut data: *const u8,
    mut size: usize,
) -> *mut avifIO {
    let mut reader: *mut avifIOMemoryReader = avifCalloc(
        1 as usize,
        ::core::mem::size_of::<avifIOMemoryReader>() as usize,
    ) as *mut avifIOMemoryReader;
    if reader.is_null() {
        return 0 as *mut avifIO;
    }
    (*reader).io.destroy = Some(
        avifIOMemoryReaderDestroy as unsafe extern "C" fn(*mut avifIO) -> (),
    ) as avifIODestroyFunc;
    (*reader).io.read = Some(
        avifIOMemoryReaderRead
            as unsafe extern "C" fn(
                *mut avifIO,
                u32,
                u64,
                usize,
                *mut avifROData,
            ) -> avifResult,
    ) as avifIOReadFunc;
    (*reader).io.sizeHint = size as u64;
    (*reader).io.persistent = AVIF_TRUE;
    (*reader).rodata.data = data;
    (*reader).rodata.size = size;
    return reader as *mut avifIO;
}
unsafe extern "C" fn avifIOFileReaderRead(
    mut io: *mut avifIO,
    mut readFlags: u32,
    mut offset: u64,
    mut size: usize,
    mut out: *mut avifROData,
) -> avifResult {
    if readFlags != 0 as u32 {
        return AVIF_RESULT_IO_ERROR;
    }
    let mut reader: *mut avifIOFileReader = io as *mut avifIOFileReader;
    if offset > (*reader).io.sizeHint {
        return AVIF_RESULT_IO_ERROR;
    }
    let mut availableSize: u64 = ((*reader).io.sizeHint).wrapping_sub(offset);
    if size as u64 > availableSize {
        size = availableSize as usize;
    }
    if size > 0 as usize {
        if offset > AVIF_OFF_MAX as u64 {
            return AVIF_RESULT_IO_ERROR;
        }
        if (*reader).buffer.size < size {
            let result__: avifResult = avifRWDataRealloc(&mut (*reader).buffer, size)
                as avifResult;
            if result__ as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result__;
            }
        }
        if avif_fseeko((*reader).f, offset as i64, SEEK_SET)
            != 0 as i32
        {
            return AVIF_RESULT_IO_ERROR;
        }
        let mut bytesRead: usize = fread(
            (*reader).buffer.data as *mut core::ffi::c_void,
            1 as usize,
            size,
            (*reader).f,
        ) as usize;
        if size != bytesRead {
            if ferror((*reader).f) != 0 {
                return AVIF_RESULT_IO_ERROR;
            }
            size = bytesRead;
        }
    }
    (*out).data = (*reader).buffer.data;
    (*out).size = size;
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifIOFileReaderDestroy(mut io: *mut avifIO) {
    let mut reader: *mut avifIOFileReader = io as *mut avifIOFileReader;
    fclose((*reader).f);
    avifRWDataFree(&mut (*reader).buffer);
    avifFree(io as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifIOCreateFileReader")]
pub unsafe extern "C" fn avifIOCreateFileReader(
    mut filename: *const core::ffi::c_char,
) -> *mut avifIO {
    let mut f: *mut FILE = fopen(
        filename,
        b"rb\0" as *const u8 as *const core::ffi::c_char,
    ) as *mut FILE;
    if f.is_null() {
        return 0 as *mut avifIO;
    }
    if avif_fseeko(f, 0 as i64, SEEK_END) != 0 as i32 {
        fclose(f);
        return 0 as *mut avifIO;
    }
    let mut fileSize: i64 = avif_ftello(f);
    if fileSize < 0 as i64 {
        fclose(f);
        return 0 as *mut avifIO;
    }
    if avif_fseeko(f, 0 as i64, SEEK_SET) != 0 as i32 {
        fclose(f);
        return 0 as *mut avifIO;
    }
    let mut reader: *mut avifIOFileReader = avifCalloc(
        1 as usize,
        ::core::mem::size_of::<avifIOFileReader>() as usize,
    ) as *mut avifIOFileReader;
    if reader.is_null() {
        fclose(f);
        return 0 as *mut avifIO;
    }
    (*reader).f = f;
    (*reader).io.destroy = Some(
        avifIOFileReaderDestroy as unsafe extern "C" fn(*mut avifIO) -> (),
    ) as avifIODestroyFunc;
    (*reader).io.read = Some(
        avifIOFileReaderRead
            as unsafe extern "C" fn(
                *mut avifIO,
                u32,
                u64,
                usize,
                *mut avifROData,
            ) -> avifResult,
    ) as avifIOReadFunc;
    (*reader).io.sizeHint = fileSize as u64;
    (*reader).io.persistent = AVIF_FALSE;
    if avifRWDataRealloc(&mut (*reader).buffer, 1024 as usize) as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        avifFree(reader as *mut core::ffi::c_void);
        fclose(f);
        return 0 as *mut avifIO;
    }
    return reader as *mut avifIO;
}
