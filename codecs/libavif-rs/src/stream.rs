// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/stream.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use crate::diag::avifDiagnosticsPrintf;
use crate::rawdata::{avifRWDataFree, avifRWDataRealloc};
use crate::utils::{avifCTOHL, avifCTOHS, avifHTON64, avifHTONL, avifHTONS, avifNTOH64, avifNTOHL, avifNTOHS};
use libc::{memcmp, memcpy, memset, strlen};

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamCurrent")]
pub unsafe extern "C" fn avifROStreamCurrent(
    mut stream: *mut avifROStream,
) -> *const u8 {
    return ((*(*stream).raw).data).offset((*stream).offset as isize);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamStart")]
pub unsafe extern "C" fn avifROStreamStart(
    mut stream: *mut avifROStream,
    mut raw: *mut avifROData,
    mut diag: *mut avifDiagnostics,
    mut diagContext: *const core::ffi::c_char,
) {
    (*stream).raw = raw;
    (*stream).offset = 0 as usize;
    (*stream).numUsedBitsInPartialByte = 0 as usize;
    (*stream).diag = diag;
    (*stream).diagContext = diagContext;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamHasBytesLeft")]
pub unsafe extern "C" fn avifROStreamHasBytesLeft(
    mut stream: *const avifROStream,
    mut byteCount: usize,
) -> avifBool {
    return (byteCount <= ((*(*stream).raw).size).wrapping_sub((*stream).offset))
        as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamRemainingBytes")]
pub unsafe extern "C" fn avifROStreamRemainingBytes(
    mut stream: *const avifROStream,
) -> usize {
    return ((*(*stream).raw).size).wrapping_sub((*stream).offset);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamOffset")]
pub unsafe extern "C" fn avifROStreamOffset(mut stream: *const avifROStream) -> usize {
    return (*stream).offset;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamSetOffset")]
pub unsafe extern "C" fn avifROStreamSetOffset(
    mut stream: *mut avifROStream,
    mut offset: usize,
) {
    (*stream).offset = offset;
    if (*stream).offset > (*(*stream).raw).size {
        (*stream).offset = (*(*stream).raw).size;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamSkip")]
pub unsafe extern "C" fn avifROStreamSkip(
    mut stream: *mut avifROStream,
    mut byteCount: usize,
) -> avifBool {
    if avifROStreamHasBytesLeft(stream, byteCount) == 0 {
        avifDiagnosticsPrintf(
            (*stream).diag,
            b"%s: Failed to skip %zu bytes, truncated data?\0" as *const u8
                as *const core::ffi::c_char,
            (*stream).diagContext,
            byteCount,
        );
        return AVIF_FALSE;
    }
    (*stream).offset = ((*stream).offset).wrapping_add(byteCount);
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamRead")]
pub unsafe extern "C" fn avifROStreamRead(
    mut stream: *mut avifROStream,
    mut data: *mut u8,
    mut size: usize,
) -> avifBool {
    if avifROStreamHasBytesLeft(stream, size) == 0 {
        avifDiagnosticsPrintf(
            (*stream).diag,
            b"%s: Failed to read %zu bytes, truncated data?\0" as *const u8
                as *const core::ffi::c_char,
            (*stream).diagContext,
            size,
        );
        return AVIF_FALSE;
    }
    memcpy(
        data as *mut core::ffi::c_void,
        ((*(*stream).raw).data).offset((*stream).offset as isize)
            as *const core::ffi::c_void,
        size,
    );
    (*stream).offset = ((*stream).offset).wrapping_add(size);
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadUX8")]
pub unsafe extern "C" fn avifROStreamReadUX8(
    mut stream: *mut avifROStream,
    mut v: *mut u64,
    mut factor: u64,
) -> avifBool {
    if factor == 0 as u64 {
        *v = 0 as u64;
    } else if factor == 1 as u64 {
        let mut tmp: u8 = 0;
        if avifROStreamRead(stream, &mut tmp, 1 as usize) == 0 {
            return AVIF_FALSE;
        }
        *v = tmp as u64;
    } else if factor == 2 as u64 {
        let mut tmp_0: u16 = 0;
        if avifROStreamReadU16(stream, &mut tmp_0) == 0 {
            return AVIF_FALSE;
        }
        *v = tmp_0 as u64;
    } else if factor == 4 as u64 {
        let mut tmp_1: u32 = 0;
        if avifROStreamReadU32(stream, &mut tmp_1) == 0 {
            return AVIF_FALSE;
        }
        *v = tmp_1 as u64;
    } else if factor == 8 as u64 {
        let mut tmp_2: u64 = 0;
        if avifROStreamReadU64(stream, &mut tmp_2) == 0 {
            return AVIF_FALSE;
        }
        *v = tmp_2;
    } else {
        avifDiagnosticsPrintf(
            (*stream).diag,
            b"%s: Failed to read UX8 value; Unsupported UX8 factor [%llu]\0" as *const u8
                as *const core::ffi::c_char,
            (*stream).diagContext,
            factor,
        );
        return AVIF_FALSE;
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadU16")]
pub unsafe extern "C" fn avifROStreamReadU16(
    mut stream: *mut avifROStream,
    mut v: *mut u16,
) -> avifBool {
    if avifROStreamRead(
        stream,
        v as *mut u8,
        ::core::mem::size_of::<u16>() as usize,
    ) == 0
    {
        return AVIF_FALSE;
    }
    *v = avifNTOHS(*v);
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadU16Endianness")]
pub unsafe extern "C" fn avifROStreamReadU16Endianness(
    mut stream: *mut avifROStream,
    mut v: *mut u16,
    mut littleEndian: avifBool,
) -> avifBool {
    if avifROStreamRead(
        stream,
        v as *mut u8,
        ::core::mem::size_of::<u16>() as usize,
    ) == 0
    {
        return AVIF_FALSE;
    }
    *v = (if littleEndian != 0 {
        avifCTOHS(*v) as i32
    } else {
        avifNTOHS(*v) as i32
    }) as u16;
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadU32")]
pub unsafe extern "C" fn avifROStreamReadU32(
    mut stream: *mut avifROStream,
    mut v: *mut u32,
) -> avifBool {
    if avifROStreamRead(
        stream,
        v as *mut u8,
        ::core::mem::size_of::<u32>() as usize,
    ) == 0
    {
        return AVIF_FALSE;
    }
    *v = avifNTOHL(*v);
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadU32Endianness")]
pub unsafe extern "C" fn avifROStreamReadU32Endianness(
    mut stream: *mut avifROStream,
    mut v: *mut u32,
    mut littleEndian: avifBool,
) -> avifBool {
    if avifROStreamRead(
        stream,
        v as *mut u8,
        ::core::mem::size_of::<u32>() as usize,
    ) == 0
    {
        return AVIF_FALSE;
    }
    *v = if littleEndian != 0 { avifCTOHL(*v) } else { avifNTOHL(*v) };
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadU64")]
pub unsafe extern "C" fn avifROStreamReadU64(
    mut stream: *mut avifROStream,
    mut v: *mut u64,
) -> avifBool {
    if avifROStreamRead(
        stream,
        v as *mut u8,
        ::core::mem::size_of::<u64>() as usize,
    ) == 0
    {
        return AVIF_FALSE;
    }
    *v = avifNTOH64(*v);
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamSkipBits")]
pub unsafe extern "C" fn avifROStreamSkipBits(
    mut stream: *mut avifROStream,
    mut bitCount: usize,
) -> avifBool {
    if (*stream).numUsedBitsInPartialByte != 0 as usize {
        let padding: usize = if (8 as usize)
            .wrapping_sub((*stream).numUsedBitsInPartialByte) < bitCount
        {
            (8 as usize).wrapping_sub((*stream).numUsedBitsInPartialByte)
        } else {
            bitCount
        };
        (*stream).numUsedBitsInPartialByte = ((*stream).numUsedBitsInPartialByte)
            .wrapping_add(padding)
            .wrapping_rem(8 as usize);
        bitCount = bitCount.wrapping_sub(padding);
        if bitCount == 0 as usize {
            return AVIF_TRUE;
        }
    }
    let num_bytes: usize = bitCount.wrapping_add(7 as usize).wrapping_div(8 as usize);
    if avifROStreamSkip(stream, num_bytes) == 0 {
        return AVIF_FALSE;
    }
    (*stream).numUsedBitsInPartialByte = bitCount.wrapping_rem(8 as usize);
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadBitsU8")]
pub unsafe extern "C" fn avifROStreamReadBitsU8(
    mut stream: *mut avifROStream,
    mut v: *mut u8,
    mut bitCount: usize,
) -> avifBool {
    if !(bitCount
        <= (::core::mem::size_of::<u8>() as usize).wrapping_mul(8 as usize))
    {
        return AVIF_FALSE;
    }
    let mut vU32: u32 = 0;
    if avifROStreamReadBitsU32(stream, &mut vU32, bitCount) == 0 {
        return AVIF_FALSE;
    }
    *v = vU32 as u8;
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadBitsU16")]
pub unsafe extern "C" fn avifROStreamReadBitsU16(
    mut stream: *mut avifROStream,
    mut v: *mut u16,
    mut bitCount: usize,
) -> avifBool {
    if !(bitCount
        <= (::core::mem::size_of::<u16>() as usize).wrapping_mul(8 as usize))
    {
        return AVIF_FALSE;
    }
    let mut vU32: u32 = 0;
    if avifROStreamReadBitsU32(stream, &mut vU32, bitCount) == 0 {
        return AVIF_FALSE;
    }
    *v = vU32 as u16;
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadBitsU32")]
pub unsafe extern "C" fn avifROStreamReadBitsU32(
    mut stream: *mut avifROStream,
    mut v: *mut u32,
    mut bitCount: usize,
) -> avifBool {
    if !(bitCount
        <= (::core::mem::size_of::<u32>() as usize).wrapping_mul(8 as usize))
    {
        return AVIF_FALSE;
    }
    *v = 0 as u32;
    while bitCount != 0 {
        if (*stream).numUsedBitsInPartialByte == 0 as usize {
            if avifROStreamSkip(stream, ::core::mem::size_of::<u8>() as usize) == 0
            {
                return AVIF_FALSE;
            }
        }
        let mut packedBits: *const u8 = ((*(*stream).raw).data)
            .offset((*stream).offset as isize)
            .offset(-(1 as i32 as isize));
        let numBits: usize = if bitCount
            < (8 as usize).wrapping_sub((*stream).numUsedBitsInPartialByte)
        {
            bitCount
        } else {
            (8 as usize).wrapping_sub((*stream).numUsedBitsInPartialByte)
        };
        (*stream).numUsedBitsInPartialByte = ((*stream).numUsedBitsInPartialByte)
            .wrapping_add(numBits);
        bitCount = bitCount.wrapping_sub(numBits);
        let bits: u32 = (*packedBits as i32
            >> (8 as usize).wrapping_sub((*stream).numUsedBitsInPartialByte)
            & ((1 as i32) << numBits) - 1 as i32) as u32;
        *v |= bits << bitCount;
        if (*stream).numUsedBitsInPartialByte == 8 as usize {
            (*stream).numUsedBitsInPartialByte = 0 as usize;
        }
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadString")]
pub unsafe extern "C" fn avifROStreamReadString(
    mut stream: *mut avifROStream,
    mut output: *mut core::ffi::c_char,
    mut outputSize: usize,
) -> avifBool {
    let mut remainingBytes: usize = avifROStreamRemainingBytes(stream);
    let mut p: *const u8 = avifROStreamCurrent(stream);
    let mut foundNullTerminator: avifBool = AVIF_FALSE;
    let mut i: usize = 0 as usize;
    while i < remainingBytes {
        if *p.offset(i as isize) as i32 == 0 as i32 {
            foundNullTerminator = AVIF_TRUE;
            break;
        } else {
            i = i.wrapping_add(1);
        }
    }
    if foundNullTerminator == 0 {
        avifDiagnosticsPrintf(
            (*stream).diag,
            b"%s: Failed to find a NULL terminator when reading a string\0" as *const u8
                as *const core::ffi::c_char,
            (*stream).diagContext,
        );
        return AVIF_FALSE;
    }
    let mut streamString: *const core::ffi::c_char = p as *const core::ffi::c_char;
    let mut stringLen: usize = strlen(streamString);
    (*stream).offset = ((*stream).offset)
        .wrapping_add(stringLen.wrapping_add(1 as usize));
    if !output.is_null() && outputSize != 0 {
        if stringLen >= outputSize {
            stringLen = outputSize.wrapping_sub(1 as usize);
        }
        memcpy(
            output as *mut core::ffi::c_void,
            streamString as *const core::ffi::c_void,
            stringLen,
        );
        *output.offset(stringLen as isize) = 0 as core::ffi::c_char;
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadBoxHeaderPartial")]
pub unsafe extern "C" fn avifROStreamReadBoxHeaderPartial(
    mut stream: *mut avifROStream,
    mut header: *mut avifBoxHeader,
    mut topLevel: avifBool,
) -> avifBool {
    let mut startOffset: usize = (*stream).offset;
    let mut smallSize: u32 = 0;
    if avifROStreamReadU32(stream, &mut smallSize) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamRead(stream, ((*header).type_0).as_mut_ptr(), 4 as usize) == 0 {
        return AVIF_FALSE;
    }
    let mut size: u64 = smallSize as u64;
    if size == 1 as u64 {
        if avifROStreamReadU64(stream, &mut size) == 0 {
            return AVIF_FALSE;
        }
    }
    if memcmp(
        ((*header).type_0).as_mut_ptr() as *const core::ffi::c_void,
        b"uuid\0" as *const u8 as *const core::ffi::c_char as *const core::ffi::c_void,
        4 as usize,
    ) == 0
    {
        if avifROStreamRead(stream, ((*header).usertype).as_mut_ptr(), 16 as usize) == 0
        {
            return AVIF_FALSE;
        }
    } else {
        memset(
            ((*header).usertype).as_mut_ptr() as *mut core::ffi::c_void,
            0 as i32,
            ::core::mem::size_of::<[u8; 16]>() as usize,
        );
    }
    let mut bytesRead: usize = ((*stream).offset).wrapping_sub(startOffset);
    if size == 0 as u64 {
        if topLevel == 0 {
            avifDiagnosticsPrintf(
                (*stream).diag,
                b"%s: Non-top-level box with size 0\0" as *const u8
                    as *const core::ffi::c_char,
                (*stream).diagContext,
            );
            return AVIF_FALSE;
        }
        (*header).isSizeZeroBox = AVIF_TRUE;
        (*header).size = 0 as usize;
        return AVIF_TRUE;
    }
    if size < bytesRead as u64
        || size.wrapping_sub(bytesRead as u64) > usize::MAX as u64
    {
        avifDiagnosticsPrintf(
            (*stream).diag,
            b"%s: Header size overflow check failure\0" as *const u8
                as *const core::ffi::c_char,
            (*stream).diagContext,
        );
        return AVIF_FALSE;
    }
    (*header).isSizeZeroBox = AVIF_FALSE;
    (*header).size = size.wrapping_sub(bytesRead as u64) as usize;
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadBoxHeader")]
pub unsafe extern "C" fn avifROStreamReadBoxHeader(
    mut stream: *mut avifROStream,
    mut header: *mut avifBoxHeader,
) -> avifBool {
    if avifROStreamReadBoxHeaderPartial(stream, header, 0 as avifBool) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamHasBytesLeft(stream, (*header).size) == 0 {
        avifDiagnosticsPrintf(
            (*stream).diag,
            b"%s: Child box too large, possibly truncated data\0" as *const u8
                as *const core::ffi::c_char,
            (*stream).diagContext,
        );
        return AVIF_FALSE;
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadVersionAndFlags")]
pub unsafe extern "C" fn avifROStreamReadVersionAndFlags(
    mut stream: *mut avifROStream,
    mut version: *mut u8,
    mut flags: *mut u32,
) -> avifBool {
    let mut versionAndFlags: [u8; 4] = [0; 4];
    if avifROStreamRead(stream, versionAndFlags.as_mut_ptr(), 4 as usize) == 0 {
        return AVIF_FALSE;
    }
    if !version.is_null() {
        *version = versionAndFlags[0 as i32 as usize];
    }
    if !flags.is_null() {
        *flags = (((versionAndFlags[1 as i32 as usize] as i32)
            << 16 as i32)
            + ((versionAndFlags[2 as i32 as usize] as i32)
                << 8 as i32)
            + ((versionAndFlags[3 as i32 as usize] as i32)
                << 0 as i32)) as u32;
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadAndEnforceVersion")]
pub unsafe extern "C" fn avifROStreamReadAndEnforceVersion(
    mut stream: *mut avifROStream,
    mut enforcedVersion: u8,
    mut flags: *mut u32,
) -> avifBool {
    let mut version: u8 = 0;
    if avifROStreamReadVersionAndFlags(stream, &mut version, flags) == 0 {
        return AVIF_FALSE;
    }
    if version as i32 != enforcedVersion as i32 {
        avifDiagnosticsPrintf(
            (*stream).diag,
            b"%s: Expecting box version %u, got version %u\0" as *const u8
                as *const core::ffi::c_char,
            (*stream).diagContext,
            enforcedVersion as i32,
            version as i32,
        );
        return AVIF_FALSE;
    }
    return AVIF_TRUE;
}
pub const AVIF_STREAM_BUFFER_INCREMENT: i32 = 1024 as i32
    * 1024 as i32;
unsafe extern "C" fn makeRoom(
    mut stream: *mut avifRWStream,
    mut size: usize,
) -> avifResult {
    if !(size <= (18446744073709551615 as usize).wrapping_sub((*stream).offset)) {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let mut newSize: usize = ((*stream).offset).wrapping_add(size);
    if newSize <= (*(*stream).raw).size {
        return AVIF_RESULT_OK;
    }
    let mut rem: usize = newSize.wrapping_rem(AVIF_STREAM_BUFFER_INCREMENT as usize);
    let mut padding: usize = if rem == 0 as usize {
        0 as usize
    } else {
        (AVIF_STREAM_BUFFER_INCREMENT as usize).wrapping_sub(rem)
    };
    if !(newSize <= (18446744073709551615 as usize).wrapping_sub(padding)) {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    newSize = newSize.wrapping_add(padding);
    return avifRWDataRealloc((*stream).raw, newSize);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamStart")]
pub unsafe extern "C" fn avifRWStreamStart(
    mut stream: *mut avifRWStream,
    mut raw: *mut avifRWData,
) {
    (*stream).raw = raw;
    (*stream).offset = 0 as usize;
    (*stream).numUsedBitsInPartialByte = 0 as usize;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamOffset")]
pub unsafe extern "C" fn avifRWStreamOffset(mut stream: *const avifRWStream) -> usize {
    return (*stream).offset;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamSetOffset")]
pub unsafe extern "C" fn avifRWStreamSetOffset(
    mut stream: *mut avifRWStream,
    mut offset: usize,
) {
    (*stream).offset = offset;
    if (*stream).offset > (*(*stream).raw).size {
        (*stream).offset = (*(*stream).raw).size;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamFinishWrite")]
pub unsafe extern "C" fn avifRWStreamFinishWrite(mut stream: *mut avifRWStream) {
    if (*(*stream).raw).size != (*stream).offset {
        if (*stream).offset != 0 {
            (*(*stream).raw).size = (*stream).offset;
        } else {
            avifRWDataFree((*stream).raw);
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWrite")]
pub unsafe extern "C" fn avifRWStreamWrite(
    mut stream: *mut avifRWStream,
    mut data: *const core::ffi::c_void,
    mut size: usize,
) -> avifResult {
    if size != 0 {
        let result__: avifResult = makeRoom(stream, size) as avifResult;
        if result__ as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result__;
        }
        memcpy(
            ((*(*stream).raw).data).offset((*stream).offset as isize)
                as *mut core::ffi::c_void,
            data,
            size,
        );
        (*stream).offset = ((*stream).offset).wrapping_add(size);
    }
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteChars")]
pub unsafe extern "C" fn avifRWStreamWriteChars(
    mut stream: *mut avifRWStream,
    mut chars: *const core::ffi::c_char,
    mut size: usize,
) -> avifResult {
    return avifRWStreamWrite(stream, chars as *const core::ffi::c_void, size);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteFullBox")]
pub unsafe extern "C" fn avifRWStreamWriteFullBox(
    mut stream: *mut avifRWStream,
    mut type_0: *const core::ffi::c_char,
    mut contentSize: usize,
    mut version: i32,
    mut flags: u32,
    mut marker: *mut avifBoxMarker,
) -> avifResult {
    if !marker.is_null() {
        *marker = (*stream).offset as avifBoxMarker;
    }
    let mut headerSize: usize = (::core::mem::size_of::<u32>() as usize)
        .wrapping_add(4 as usize);
    if version != -(1 as i32) {
        headerSize = headerSize.wrapping_add(4 as usize);
    }
    let result__: avifResult = makeRoom(stream, headerSize) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    memset(
        ((*(*stream).raw).data).offset((*stream).offset as isize)
            as *mut core::ffi::c_void,
        0 as i32,
        headerSize,
    );
    let mut noSize: u32 = avifHTONL(
        headerSize.wrapping_add(contentSize) as u32,
    );
    memcpy(
        ((*(*stream).raw).data).offset((*stream).offset as isize)
            as *mut core::ffi::c_void,
        &mut noSize as *mut u32 as *const core::ffi::c_void,
        ::core::mem::size_of::<u32>() as usize,
    );
    memcpy(
        ((*(*stream).raw).data)
            .offset((*stream).offset as isize)
            .offset(4 as i32 as isize) as *mut core::ffi::c_void,
        type_0 as *const core::ffi::c_void,
        4 as usize,
    );
    if version != -(1 as i32) {
        *((*(*stream).raw).data)
            .offset(((*stream).offset).wrapping_add(8 as usize) as isize) = version
            as u8;
        *((*(*stream).raw).data)
            .offset(((*stream).offset).wrapping_add(9 as usize) as isize) = (flags
            >> 16 as i32 & 0xff as u32) as u8;
        *((*(*stream).raw).data)
            .offset(((*stream).offset).wrapping_add(10 as usize) as isize) = (flags
            >> 8 as i32 & 0xff as u32) as u8;
        *((*(*stream).raw).data)
            .offset(((*stream).offset).wrapping_add(11 as usize) as isize) = (flags
            >> 0 as i32 & 0xff as u32) as u8;
    }
    (*stream).offset = ((*stream).offset).wrapping_add(headerSize);
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteBox")]
pub unsafe extern "C" fn avifRWStreamWriteBox(
    mut stream: *mut avifRWStream,
    mut type_0: *const core::ffi::c_char,
    mut contentSize: usize,
    mut marker: *mut avifBoxMarker,
) -> avifResult {
    return avifRWStreamWriteFullBox(
        stream,
        type_0,
        contentSize,
        -(1 as i32),
        0 as u32,
        marker,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamFinishBox")]
pub unsafe extern "C" fn avifRWStreamFinishBox(
    mut stream: *mut avifRWStream,
    mut marker: avifBoxMarker,
) -> avifResult {
    let mut boxSize: usize = ((*stream).offset).wrapping_sub(marker as usize);
    if !(boxSize
        >= (::core::mem::size_of::<u32>() as usize).wrapping_add(4 as usize))
    {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if !(boxSize <= 4294967295 as usize) {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let mut noSize: u32 = avifHTONL(boxSize as u32);
    memcpy(
        ((*(*stream).raw).data).offset(marker as isize) as *mut core::ffi::c_void,
        &mut noSize as *mut u32 as *const core::ffi::c_void,
        ::core::mem::size_of::<u32>() as usize,
    );
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteU8")]
pub unsafe extern "C" fn avifRWStreamWriteU8(
    mut stream: *mut avifRWStream,
    mut v: u8,
) -> avifResult {
    let result__: avifResult = makeRoom(stream, 1 as usize) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    *((*(*stream).raw).data).offset((*stream).offset as isize) = v;
    (*stream).offset = ((*stream).offset).wrapping_add(1 as usize);
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteU16")]
pub unsafe extern "C" fn avifRWStreamWriteU16(
    mut stream: *mut avifRWStream,
    mut v: u16,
) -> avifResult {
    let size: usize = ::core::mem::size_of::<u16>() as usize;
    let result__: avifResult = makeRoom(stream, size) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    v = avifHTONS(v);
    memcpy(
        ((*(*stream).raw).data).offset((*stream).offset as isize)
            as *mut core::ffi::c_void,
        &mut v as *mut u16 as *const core::ffi::c_void,
        size,
    );
    (*stream).offset = ((*stream).offset).wrapping_add(size);
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteU32")]
pub unsafe extern "C" fn avifRWStreamWriteU32(
    mut stream: *mut avifRWStream,
    mut v: u32,
) -> avifResult {
    let size: usize = ::core::mem::size_of::<u32>() as usize;
    let result__: avifResult = makeRoom(stream, size) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    v = avifHTONL(v);
    memcpy(
        ((*(*stream).raw).data).offset((*stream).offset as isize)
            as *mut core::ffi::c_void,
        &mut v as *mut u32 as *const core::ffi::c_void,
        size,
    );
    (*stream).offset = ((*stream).offset).wrapping_add(size);
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteU64")]
pub unsafe extern "C" fn avifRWStreamWriteU64(
    mut stream: *mut avifRWStream,
    mut v: u64,
) -> avifResult {
    let size: usize = ::core::mem::size_of::<u64>() as usize;
    let result__: avifResult = makeRoom(stream, size) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    v = avifHTON64(v);
    memcpy(
        ((*(*stream).raw).data).offset((*stream).offset as isize)
            as *mut core::ffi::c_void,
        &mut v as *mut u64 as *const core::ffi::c_void,
        size,
    );
    (*stream).offset = ((*stream).offset).wrapping_add(size);
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteZeros")]
pub unsafe extern "C" fn avifRWStreamWriteZeros(
    mut stream: *mut avifRWStream,
    mut byteCount: usize,
) -> avifResult {
    let result__: avifResult = makeRoom(stream, byteCount) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    memset(
        ((*(*stream).raw).data).offset((*stream).offset as isize)
            as *mut core::ffi::c_void,
        0 as i32,
        byteCount,
    );
    (*stream).offset = ((*stream).offset).wrapping_add(byteCount);
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteBits")]
pub unsafe extern "C" fn avifRWStreamWriteBits(
    mut stream: *mut avifRWStream,
    mut v: u32,
    mut bitCount: usize,
) -> avifResult {
    if !(bitCount >= 32 as usize || v >> bitCount == 0 as u32) {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    while bitCount != 0 {
        if (*stream).numUsedBitsInPartialByte == 0 as usize {
            let result__: avifResult = makeRoom(stream, 1 as usize) as avifResult;
            if result__ as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result__;
            }
            *((*(*stream).raw).data).offset((*stream).offset as isize) = 0 as u8;
            (*stream).offset = ((*stream).offset).wrapping_add(1 as usize);
        }
        let mut packedBits: *mut u8 = ((*(*stream).raw).data)
            .offset((*stream).offset as isize)
            .offset(-(1 as i32 as isize));
        let numBits: usize = if bitCount
            < (8 as usize).wrapping_sub((*stream).numUsedBitsInPartialByte)
        {
            bitCount
        } else {
            (8 as usize).wrapping_sub((*stream).numUsedBitsInPartialByte)
        };
        (*stream).numUsedBitsInPartialByte = ((*stream).numUsedBitsInPartialByte)
            .wrapping_add(numBits);
        bitCount = bitCount.wrapping_sub(numBits);
        let bits: u32 = v >> bitCount
            & (((1 as i32) << numBits) - 1 as i32) as u32;
        *packedBits = (*packedBits as u32
            | bits << (8 as usize).wrapping_sub((*stream).numUsedBitsInPartialByte))
            as u8;
        if (*stream).numUsedBitsInPartialByte == 8 as usize {
            (*stream).numUsedBitsInPartialByte = 0 as usize;
        }
    }
    return AVIF_RESULT_OK;
}
