// Copyright 2020 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/io.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifFree")]
    fn avifFree(p: *mut core::ffi::c_void);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWDataRealloc")]
    fn avifRWDataRealloc(raw: *mut avifRWData, newSize: usize) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWDataFree")]
    fn avifRWDataFree(raw: *mut avifRWData);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCalloc")]
    fn avifCalloc(count: usize, size: usize) -> *mut core::ffi::c_void;
    fn fclose(_: *mut FILE) -> i32;
    fn ferror(_: *mut FILE) -> i32;
    fn fopen(
        __filename: *const core::ffi::c_char,
        __mode: *const core::ffi::c_char,
    ) -> *mut FILE;
    fn fread(
        __ptr: *mut core::ffi::c_void,
        __size: usize,
        __nitems: usize,
        __stream: *mut FILE,
    ) -> usize;
}
pub type __darwin_off_t = i64;
pub type avifBool = i32;
pub type avifResult = u32;
pub const AVIF_RESULT_NO_AV1_ITEMS_FOUND: avifResult = 10;
pub const AVIF_RESULT_DECODE_SAMPLE_TRANSFORM_FAILED: avifResult = 34;
pub const AVIF_RESULT_ENCODE_SAMPLE_TRANSFORM_FAILED: avifResult = 33;
pub const AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE: avifResult = 32;
pub const AVIF_RESULT_DECODE_GAIN_MAP_FAILED: avifResult = 31;
pub const AVIF_RESULT_ENCODE_GAIN_MAP_FAILED: avifResult = 30;
pub const AVIF_RESULT_INTERNAL_ERROR: avifResult = 29;
pub const AVIF_RESULT_INCOMPATIBLE_IMAGE: avifResult = 28;
pub const AVIF_RESULT_CANNOT_CHANGE_SETTING: avifResult = 27;
pub const AVIF_RESULT_OUT_OF_MEMORY: avifResult = 26;
pub const AVIF_RESULT_NOT_IMPLEMENTED: avifResult = 25;
pub const AVIF_RESULT_INVALID_ARGUMENT: avifResult = 24;
pub const AVIF_RESULT_WAITING_ON_IO: avifResult = 23;
pub const AVIF_RESULT_IO_ERROR: avifResult = 22;
pub const AVIF_RESULT_IO_NOT_SET: avifResult = 21;
pub const AVIF_RESULT_TRUNCATED_DATA: avifResult = 20;
pub const AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION: avifResult = 19;
pub const AVIF_RESULT_INVALID_IMAGE_GRID: avifResult = 18;
pub const AVIF_RESULT_INVALID_EXIF_PAYLOAD: avifResult = 17;
pub const AVIF_RESULT_NO_IMAGES_REMAINING: avifResult = 16;
pub const AVIF_RESULT_NO_CODEC_AVAILABLE: avifResult = 15;
pub const AVIF_RESULT_ISPE_SIZE_MISMATCH: avifResult = 14;
pub const AVIF_RESULT_COLOR_ALPHA_SIZE_MISMATCH: avifResult = 13;
pub const AVIF_RESULT_DECODE_ALPHA_FAILED: avifResult = 12;
pub const AVIF_RESULT_DECODE_COLOR_FAILED: avifResult = 11;
pub const AVIF_RESULT_MISSING_IMAGE_ITEM: avifResult = 10;
pub const AVIF_RESULT_BMFF_PARSE_FAILED: avifResult = 9;
pub const AVIF_RESULT_ENCODE_ALPHA_FAILED: avifResult = 8;
pub const AVIF_RESULT_ENCODE_COLOR_FAILED: avifResult = 7;
pub const AVIF_RESULT_UNSUPPORTED_DEPTH: avifResult = 6;
pub const AVIF_RESULT_REFORMAT_FAILED: avifResult = 5;
pub const AVIF_RESULT_NO_YUV_FORMAT_SELECTED: avifResult = 4;
pub const AVIF_RESULT_NO_CONTENT: avifResult = 3;
pub const AVIF_RESULT_INVALID_FTYP: avifResult = 2;
pub const AVIF_RESULT_UNKNOWN_ERROR: avifResult = 1;
pub const AVIF_RESULT_OK: avifResult = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifROData {
    pub data: *const u8,
    pub size: usize,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifRWData {
    pub data: *mut u8,
    pub size: usize,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifIO {
    pub destroy: avifIODestroyFunc,
    pub read: avifIOReadFunc,
    pub write: avifIOWriteFunc,
    pub sizeHint: u64,
    pub persistent: avifBool,
    pub data: *mut core::ffi::c_void,
}
pub type avifIOWriteFunc = Option<
    unsafe extern "C" fn(
        *mut avifIO,
        u32,
        u64,
        *const u8,
        usize,
    ) -> avifResult,
>;
pub type avifIOReadFunc = Option<
    unsafe extern "C" fn(
        *mut avifIO,
        u32,
        u64,
        usize,
        *mut avifROData,
    ) -> avifResult,
>;
pub type avifIODestroyFunc = Option<unsafe extern "C" fn(*mut avifIO) -> ()>;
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
pub type FILE = libc::FILE;
pub type fpos_t = __darwin_off_t;
pub type avif_off_t = i64;
pub type off_t = libc::off_t;
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const INT64_MAX: i64 = 9223372036854775807
    as i64;
pub const AVIF_TRUE: i32 = 1 as i32;
pub const AVIF_FALSE: i32 = 0 as i32;
pub const SEEK_SET: i32 = 0 as i32;
pub const SEEK_END: i32 = 2 as i32;
pub const AVIF_OFF_MAX: i64 = INT64_MAX;
unsafe extern "C" fn avif_fseeko(
    mut stream: *mut FILE,
    mut offset: avif_off_t,
    mut whence: i32,
) -> i32 {
    return crate::platform::fseeko(stream, offset, whence);
}
unsafe extern "C" fn avif_ftello(mut stream: *mut FILE) -> avif_off_t {
    return crate::platform::ftello(stream) as avif_off_t;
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
    (*reader).io.persistent = AVIF_TRUE as avifBool;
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
        if avif_fseeko((*reader).f, offset as avif_off_t, SEEK_SET)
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
    if avif_fseeko(f, 0 as avif_off_t, SEEK_END) != 0 as i32 {
        fclose(f);
        return 0 as *mut avifIO;
    }
    let mut fileSize: avif_off_t = avif_ftello(f);
    if fileSize < 0 as avif_off_t {
        fclose(f);
        return 0 as *mut avifIO;
    }
    if avif_fseeko(f, 0 as avif_off_t, SEEK_SET) != 0 as i32 {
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
    (*reader).io.persistent = AVIF_FALSE as avifBool;
    if avifRWDataRealloc(&mut (*reader).buffer, 1024 as usize) as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        avifFree(reader as *mut core::ffi::c_void);
        fclose(f);
        return 0 as *mut avifIO;
    }
    return reader as *mut avifIO;
}
