// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/stream.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::diag::avifDiagnosticsPrintf;
use crate::rawdata::{avifRWDataFree, avifRWDataRealloc};
use crate::types::*;
use crate::utils::{
    avifCTOHL, avifCTOHS, avifHTON64, avifHTONL, avifHTONS, avifNTOH64, avifNTOHL, avifNTOHS,
};
use libc::{memcmp, memcpy, memset, strlen};

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamCurrent")]
pub unsafe extern "C" fn avifROStreamCurrent(stream: *mut avifROStream) -> *const u8 {
    (*(*stream).raw).data.add((*stream).offset)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamStart")]
pub unsafe extern "C" fn avifROStreamStart(
    stream: *mut avifROStream,
    raw: *mut avifROData,
    diag: *mut avifDiagnostics,
    diagContext: *const core::ffi::c_char,
) {
    (*stream).raw = raw;
    (*stream).offset = 0;
    (*stream).numUsedBitsInPartialByte = 0;
    (*stream).diag = diag;
    (*stream).diagContext = diagContext;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamHasBytesLeft"
)]
pub unsafe extern "C" fn avifROStreamHasBytesLeft(
    stream: *const avifROStream,
    byteCount: usize,
) -> avifBool {
    (byteCount <= (*(*stream).raw).size.wrapping_sub((*stream).offset)) as i32
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamRemainingBytes"
)]
pub unsafe extern "C" fn avifROStreamRemainingBytes(stream: *const avifROStream) -> usize {
    (*(*stream).raw).size.wrapping_sub((*stream).offset)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamOffset")]
pub unsafe extern "C" fn avifROStreamOffset(stream: *const avifROStream) -> usize {
    (*stream).offset
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamSetOffset")]
pub unsafe extern "C" fn avifROStreamSetOffset(stream: *mut avifROStream, offset: usize) {
    (*stream).offset = offset;
    if (*stream).offset > (*(*stream).raw).size {
        (*stream).offset = (*(*stream).raw).size;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamSkip")]
pub unsafe extern "C" fn avifROStreamSkip(stream: *mut avifROStream, byteCount: usize) -> avifBool {
    if avifROStreamHasBytesLeft(stream, byteCount) == 0 {
        avifDiagnosticsPrintf(
            (*stream).diag,
            c"%s: Failed to skip %zu bytes, truncated data?".as_ptr(),
            (*stream).diagContext,
            byteCount,
        );
        return AVIF_FALSE;
    }
    (*stream).offset = (*stream).offset.wrapping_add(byteCount);
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamRead")]
pub unsafe extern "C" fn avifROStreamRead(
    stream: *mut avifROStream,
    data: *mut u8,
    size: usize,
) -> avifBool {
    if avifROStreamHasBytesLeft(stream, size) == 0 {
        avifDiagnosticsPrintf(
            (*stream).diag,
            c"%s: Failed to read %zu bytes, truncated data?".as_ptr(),
            (*stream).diagContext,
            size,
        );
        return AVIF_FALSE;
    }
    memcpy(
        data as *mut core::ffi::c_void,
        (*(*stream).raw).data.add((*stream).offset) as *const core::ffi::c_void,
        size,
    );
    (*stream).offset = (*stream).offset.wrapping_add(size);
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadUX8")]
pub unsafe extern "C" fn avifROStreamReadUX8(
    stream: *mut avifROStream,
    v: *mut u64,
    factor: u64,
) -> avifBool {
    if factor == 0 {
        *v = 0;
    } else if factor == 1 {
        let mut tmp: u8 = 0;
        if avifROStreamRead(stream, &mut tmp, 1) == 0 {
            return AVIF_FALSE;
        }
        *v = tmp as u64;
    } else if factor == 2 {
        let mut tmp_0: u16 = 0;
        if avifROStreamReadU16(stream, &mut tmp_0) == 0 {
            return AVIF_FALSE;
        }
        *v = tmp_0 as u64;
    } else if factor == 4 {
        let mut tmp_1: u32 = 0;
        if avifROStreamReadU32(stream, &mut tmp_1) == 0 {
            return AVIF_FALSE;
        }
        *v = tmp_1 as u64;
    } else if factor == 8 {
        let mut tmp_2: u64 = 0;
        if avifROStreamReadU64(stream, &mut tmp_2) == 0 {
            return AVIF_FALSE;
        }
        *v = tmp_2;
    } else {
        avifDiagnosticsPrintf(
            (*stream).diag,
            c"%s: Failed to read UX8 value; Unsupported UX8 factor [%llu]".as_ptr(),
            (*stream).diagContext,
            factor,
        );
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadU16")]
pub unsafe extern "C" fn avifROStreamReadU16(stream: *mut avifROStream, v: *mut u16) -> avifBool {
    if avifROStreamRead(stream, v as *mut u8, size_of::<u16>()) == 0 {
        return AVIF_FALSE;
    }
    *v = avifNTOHS(*v);
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadU16Endianness"
)]
pub unsafe extern "C" fn avifROStreamReadU16Endianness(
    stream: *mut avifROStream,
    v: *mut u16,
    littleEndian: avifBool,
) -> avifBool {
    if avifROStreamRead(stream, v as *mut u8, size_of::<u16>()) == 0 {
        return AVIF_FALSE;
    }
    *v = (if littleEndian != 0 {
        avifCTOHS(*v) as i32
    } else {
        avifNTOHS(*v) as i32
    }) as u16;
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadU32")]
pub unsafe extern "C" fn avifROStreamReadU32(stream: *mut avifROStream, v: *mut u32) -> avifBool {
    if avifROStreamRead(stream, v as *mut u8, size_of::<u32>()) == 0 {
        return AVIF_FALSE;
    }
    *v = avifNTOHL(*v);
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadU32Endianness"
)]
pub unsafe extern "C" fn avifROStreamReadU32Endianness(
    stream: *mut avifROStream,
    v: *mut u32,
    littleEndian: avifBool,
) -> avifBool {
    if avifROStreamRead(stream, v as *mut u8, size_of::<u32>()) == 0 {
        return AVIF_FALSE;
    }
    *v = if littleEndian != 0 {
        avifCTOHL(*v)
    } else {
        avifNTOHL(*v)
    };
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadU64")]
pub unsafe extern "C" fn avifROStreamReadU64(stream: *mut avifROStream, v: *mut u64) -> avifBool {
    if avifROStreamRead(stream, v as *mut u8, size_of::<u64>()) == 0 {
        return AVIF_FALSE;
    }
    *v = avifNTOH64(*v);
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamSkipBits")]
pub unsafe extern "C" fn avifROStreamSkipBits(
    stream: *mut avifROStream,
    mut bitCount: usize,
) -> avifBool {
    if (*stream).numUsedBitsInPartialByte != 0_usize {
        let padding: usize =
            if (8_usize).wrapping_sub((*stream).numUsedBitsInPartialByte) < bitCount {
                (8_usize).wrapping_sub((*stream).numUsedBitsInPartialByte)
            } else {
                bitCount
            };
        (*stream).numUsedBitsInPartialByte = (*stream)
            .numUsedBitsInPartialByte
            .wrapping_add(padding)
            .wrapping_rem(8_usize);
        bitCount = bitCount.wrapping_sub(padding);
        if bitCount == 0_usize {
            return AVIF_TRUE;
        }
    }
    let num_bytes: usize = bitCount.wrapping_add(7_usize).wrapping_div(8);
    if avifROStreamSkip(stream, num_bytes) == 0 {
        return AVIF_FALSE;
    }
    (*stream).numUsedBitsInPartialByte = bitCount.wrapping_rem(8);
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadBitsU8"
)]
pub unsafe extern "C" fn avifROStreamReadBitsU8(
    stream: *mut avifROStream,
    v: *mut u8,
    bitCount: usize,
) -> avifBool {
    if (bitCount > (size_of::<u8>()).wrapping_mul(8)) {
        return AVIF_FALSE;
    }
    let mut vU32: u32 = 0;
    if avifROStreamReadBitsU32(stream, &mut vU32, bitCount) == 0 {
        return AVIF_FALSE;
    }
    *v = vU32 as u8;
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadBitsU16"
)]
pub unsafe extern "C" fn avifROStreamReadBitsU16(
    stream: *mut avifROStream,
    v: *mut u16,
    bitCount: usize,
) -> avifBool {
    if (bitCount > (size_of::<u16>()).wrapping_mul(8)) {
        return AVIF_FALSE;
    }
    let mut vU32: u32 = 0;
    if avifROStreamReadBitsU32(stream, &mut vU32, bitCount) == 0 {
        return AVIF_FALSE;
    }
    *v = vU32 as u16;
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadBitsU32"
)]
pub unsafe extern "C" fn avifROStreamReadBitsU32(
    stream: *mut avifROStream,
    v: *mut u32,
    mut bitCount: usize,
) -> avifBool {
    if (bitCount > (size_of::<u32>()).wrapping_mul(8)) {
        return AVIF_FALSE;
    }
    *v = 0;
    while bitCount != 0 {
        if (*stream).numUsedBitsInPartialByte == 0_usize {
            if avifROStreamSkip(stream, size_of::<u8>()) == 0 {
                return AVIF_FALSE;
            }
        }
        let packedBits: *const u8 = (*(*stream).raw)
            .data
            .add((*stream).offset)
            .offset(-(1_isize));
        let numBits: usize =
            if bitCount < (8_usize).wrapping_sub((*stream).numUsedBitsInPartialByte) {
                bitCount
            } else {
                (8_usize).wrapping_sub((*stream).numUsedBitsInPartialByte)
            };
        (*stream).numUsedBitsInPartialByte =
            (*stream).numUsedBitsInPartialByte.wrapping_add(numBits);
        bitCount = bitCount.wrapping_sub(numBits);
        let bits: u32 = (*packedBits as i32
            >> (8_usize).wrapping_sub((*stream).numUsedBitsInPartialByte)
            & ((1_i32) << numBits) - 1_i32) as u32;
        *v |= bits << bitCount;
        if (*stream).numUsedBitsInPartialByte == 8_usize {
            (*stream).numUsedBitsInPartialByte = 0_usize;
        }
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadString"
)]
pub unsafe extern "C" fn avifROStreamReadString(
    stream: *mut avifROStream,
    output: *mut core::ffi::c_char,
    outputSize: usize,
) -> avifBool {
    let remainingBytes: usize = avifROStreamRemainingBytes(stream);
    let p: *const u8 = avifROStreamCurrent(stream);
    let mut foundNullTerminator: avifBool = AVIF_FALSE;
    let mut i: usize = 0;
    while i < remainingBytes {
        if *p.add(i) as i32 == 0 {
            foundNullTerminator = AVIF_TRUE;
            break;
        } else {
            i = i.wrapping_add(1);
        }
    }
    if foundNullTerminator == 0 {
        avifDiagnosticsPrintf(
            (*stream).diag,
            c"%s: Failed to find a NULL terminator when reading a string".as_ptr(),
            (*stream).diagContext,
        );
        return AVIF_FALSE;
    }
    let streamString: *const core::ffi::c_char = p as *const core::ffi::c_char;
    let mut stringLen: usize = strlen(streamString);
    (*stream).offset = (*stream).offset.wrapping_add(stringLen.wrapping_add(1));
    if !output.is_null() && outputSize != 0 {
        if stringLen >= outputSize {
            stringLen = outputSize.wrapping_sub(1);
        }
        memcpy(
            output as *mut core::ffi::c_void,
            streamString as *const core::ffi::c_void,
            stringLen,
        );
        *output.add(stringLen) = 0 as core::ffi::c_char;
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadBoxHeaderPartial"
)]
pub unsafe extern "C" fn avifROStreamReadBoxHeaderPartial(
    stream: *mut avifROStream,
    header: *mut avifBoxHeader,
    topLevel: avifBool,
) -> avifBool {
    let startOffset: usize = (*stream).offset;
    let mut smallSize: u32 = 0;
    if avifROStreamReadU32(stream, &mut smallSize) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamRead(stream, (*header).type_0.as_mut_ptr(), 4) == 0 {
        return AVIF_FALSE;
    }
    let mut size: u64 = smallSize as u64;
    if size == 1 {
        if avifROStreamReadU64(stream, &mut size) == 0 {
            return AVIF_FALSE;
        }
    }
    if memcmp(
        (*header).type_0.as_mut_ptr() as *const core::ffi::c_void,
        c"uuid".as_ptr() as *const core::ffi::c_void,
        4,
    ) == 0
    {
        if avifROStreamRead(stream, (*header).usertype.as_mut_ptr(), 16) == 0 {
            return AVIF_FALSE;
        }
    } else {
        memset(
            (*header).usertype.as_mut_ptr() as *mut core::ffi::c_void,
            0,
            size_of::<[u8; 16]>(),
        );
    }
    let bytesRead: usize = (*stream).offset.wrapping_sub(startOffset);
    if size == 0 {
        if topLevel == 0 {
            avifDiagnosticsPrintf(
                (*stream).diag,
                c"%s: Non-top-level box with size 0".as_ptr(),
                (*stream).diagContext,
            );
            return AVIF_FALSE;
        }
        (*header).isSizeZeroBox = AVIF_TRUE;
        (*header).size = 0;
        return AVIF_TRUE;
    }
    if size < bytesRead as u64 || size.wrapping_sub(bytesRead as u64) > usize::MAX as u64 {
        avifDiagnosticsPrintf(
            (*stream).diag,
            c"%s: Header size overflow check failure".as_ptr(),
            (*stream).diagContext,
        );
        return AVIF_FALSE;
    }
    (*header).isSizeZeroBox = AVIF_FALSE;
    (*header).size = size.wrapping_sub(bytesRead as u64) as usize;
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadBoxHeader"
)]
pub unsafe extern "C" fn avifROStreamReadBoxHeader(
    stream: *mut avifROStream,
    header: *mut avifBoxHeader,
) -> avifBool {
    if avifROStreamReadBoxHeaderPartial(stream, header, 0) == 0 {
        return AVIF_FALSE;
    }
    if avifROStreamHasBytesLeft(stream, (*header).size) == 0 {
        avifDiagnosticsPrintf(
            (*stream).diag,
            c"%s: Child box too large, possibly truncated data".as_ptr(),
            (*stream).diagContext,
        );
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadVersionAndFlags"
)]
pub unsafe extern "C" fn avifROStreamReadVersionAndFlags(
    stream: *mut avifROStream,
    version: *mut u8,
    flags: *mut u32,
) -> avifBool {
    let mut versionAndFlags: [u8; 4] = [0; 4];
    if avifROStreamRead(stream, versionAndFlags.as_mut_ptr(), 4) == 0 {
        return AVIF_FALSE;
    }
    if !version.is_null() {
        *version = versionAndFlags[0];
    }
    if !flags.is_null() {
        *flags = (((versionAndFlags[1] as i32) << 16)
            + ((versionAndFlags[2] as i32) << 8)
            + (versionAndFlags[3] as i32)) as u32;
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadAndEnforceVersion"
)]
pub unsafe extern "C" fn avifROStreamReadAndEnforceVersion(
    stream: *mut avifROStream,
    enforcedVersion: u8,
    flags: *mut u32,
) -> avifBool {
    let mut version: u8 = 0;
    if avifROStreamReadVersionAndFlags(stream, &mut version, flags) == 0 {
        return AVIF_FALSE;
    }
    if version as i32 != enforcedVersion as i32 {
        avifDiagnosticsPrintf(
            (*stream).diag,
            c"%s: Expecting box version %u, got version %u".as_ptr(),
            (*stream).diagContext,
            enforcedVersion as i32,
            version as i32,
        );
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
pub const AVIF_STREAM_BUFFER_INCREMENT: i32 = 1024 * 1024;
unsafe extern "C" fn makeRoom(stream: *mut avifRWStream, size: usize) -> avifResult {
    if (size > (18446744073709551615_usize).wrapping_sub((*stream).offset)) {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let mut newSize: usize = (*stream).offset.wrapping_add(size);
    if newSize <= (*(*stream).raw).size {
        return AVIF_RESULT_OK;
    }
    let rem: usize = newSize.wrapping_rem(AVIF_STREAM_BUFFER_INCREMENT as usize);
    let padding: usize = if rem == 0_usize {
        0_usize
    } else {
        (AVIF_STREAM_BUFFER_INCREMENT as usize).wrapping_sub(rem)
    };
    if (newSize > (18446744073709551615_usize).wrapping_sub(padding)) {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    newSize = newSize.wrapping_add(padding);
    avifRWDataRealloc((*stream).raw, newSize)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamStart")]
pub unsafe extern "C" fn avifRWStreamStart(stream: *mut avifRWStream, raw: *mut avifRWData) {
    (*stream).raw = raw;
    (*stream).offset = 0;
    (*stream).numUsedBitsInPartialByte = 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamOffset")]
pub unsafe extern "C" fn avifRWStreamOffset(stream: *const avifRWStream) -> usize {
    (*stream).offset
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamSetOffset")]
pub unsafe extern "C" fn avifRWStreamSetOffset(stream: *mut avifRWStream, offset: usize) {
    (*stream).offset = offset;
    if (*stream).offset > (*(*stream).raw).size {
        (*stream).offset = (*(*stream).raw).size;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRWStreamFinishWrite"
)]
pub unsafe extern "C" fn avifRWStreamFinishWrite(stream: *mut avifRWStream) {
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
    stream: *mut avifRWStream,
    data: *const core::ffi::c_void,
    size: usize,
) -> avifResult {
    if size != 0 {
        let result__: avifResult = makeRoom(stream, size);
        if result__ != AVIF_RESULT_OK {
            return result__;
        }
        memcpy(
            (*(*stream).raw).data.add((*stream).offset) as *mut core::ffi::c_void,
            data,
            size,
        );
        (*stream).offset = (*stream).offset.wrapping_add(size);
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRWStreamWriteChars"
)]
pub unsafe extern "C" fn avifRWStreamWriteChars(
    stream: *mut avifRWStream,
    chars: *const core::ffi::c_char,
    size: usize,
) -> avifResult {
    avifRWStreamWrite(stream, chars as *const core::ffi::c_void, size)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRWStreamWriteFullBox"
)]
pub unsafe extern "C" fn avifRWStreamWriteFullBox(
    stream: *mut avifRWStream,
    type_0: *const core::ffi::c_char,
    contentSize: usize,
    version: i32,
    flags: u32,
    marker: *mut avifBoxMarker,
) -> avifResult {
    if !marker.is_null() {
        *marker = (*stream).offset;
    }
    let mut headerSize: usize = (size_of::<u32>()).wrapping_add(4);
    if version != -(1) {
        headerSize = headerSize.wrapping_add(4);
    }
    let result__: avifResult = makeRoom(stream, headerSize);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    memset(
        (*(*stream).raw).data.add((*stream).offset) as *mut core::ffi::c_void,
        0,
        headerSize,
    );
    let mut noSize: u32 = avifHTONL(headerSize.wrapping_add(contentSize) as u32);
    memcpy(
        (*(*stream).raw).data.add((*stream).offset) as *mut core::ffi::c_void,
        &mut noSize as *mut u32 as *const core::ffi::c_void,
        size_of::<u32>(),
    );
    memcpy(
        (*(*stream).raw).data.add((*stream).offset).add(4) as *mut core::ffi::c_void,
        type_0 as *const core::ffi::c_void,
        4,
    );
    if version != -(1) {
        *(*(*stream).raw).data.add((*stream).offset.wrapping_add(8)) = version as u8;
        *(*(*stream).raw).data.add((*stream).offset.wrapping_add(9)) = (flags >> 16 & 0xff) as u8;
        *(*(*stream).raw).data.add((*stream).offset.wrapping_add(10)) = (flags >> 8 & 0xff) as u8;
        *(*(*stream).raw).data.add((*stream).offset.wrapping_add(11)) = (flags & 0xff) as u8;
    }
    (*stream).offset = (*stream).offset.wrapping_add(headerSize);
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteBox")]
pub unsafe extern "C" fn avifRWStreamWriteBox(
    stream: *mut avifRWStream,
    type_0: *const core::ffi::c_char,
    contentSize: usize,
    marker: *mut avifBoxMarker,
) -> avifResult {
    avifRWStreamWriteFullBox(stream, type_0, contentSize, -(1), 0, marker)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamFinishBox")]
pub unsafe extern "C" fn avifRWStreamFinishBox(
    stream: *mut avifRWStream,
    marker: avifBoxMarker,
) -> avifResult {
    let boxSize: usize = (*stream).offset.wrapping_sub(marker);
    if (boxSize < (size_of::<u32>()).wrapping_add(4)) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if (boxSize > 4294967295) {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let mut noSize: u32 = avifHTONL(boxSize as u32);
    memcpy(
        (*(*stream).raw).data.add(marker) as *mut core::ffi::c_void,
        &mut noSize as *mut u32 as *const core::ffi::c_void,
        size_of::<u32>(),
    );
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteU8")]
pub unsafe extern "C" fn avifRWStreamWriteU8(stream: *mut avifRWStream, v: u8) -> avifResult {
    let result__: avifResult = makeRoom(stream, 1);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    *(*(*stream).raw).data.add((*stream).offset) = v;
    (*stream).offset = (*stream).offset.wrapping_add(1);
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteU16")]
pub unsafe extern "C" fn avifRWStreamWriteU16(stream: *mut avifRWStream, mut v: u16) -> avifResult {
    let size: usize = size_of::<u16>();
    let result__: avifResult = makeRoom(stream, size);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    v = avifHTONS(v);
    memcpy(
        (*(*stream).raw).data.add((*stream).offset) as *mut core::ffi::c_void,
        &mut v as *mut u16 as *const core::ffi::c_void,
        size,
    );
    (*stream).offset = (*stream).offset.wrapping_add(size);
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteU32")]
pub unsafe extern "C" fn avifRWStreamWriteU32(stream: *mut avifRWStream, mut v: u32) -> avifResult {
    let size: usize = size_of::<u32>();
    let result__: avifResult = makeRoom(stream, size);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    v = avifHTONL(v);
    memcpy(
        (*(*stream).raw).data.add((*stream).offset) as *mut core::ffi::c_void,
        &mut v as *mut u32 as *const core::ffi::c_void,
        size,
    );
    (*stream).offset = (*stream).offset.wrapping_add(size);
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteU64")]
pub unsafe extern "C" fn avifRWStreamWriteU64(stream: *mut avifRWStream, mut v: u64) -> avifResult {
    let size: usize = size_of::<u64>();
    let result__: avifResult = makeRoom(stream, size);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    v = avifHTON64(v);
    memcpy(
        (*(*stream).raw).data.add((*stream).offset) as *mut core::ffi::c_void,
        &mut v as *mut u64 as *const core::ffi::c_void,
        size,
    );
    (*stream).offset = (*stream).offset.wrapping_add(size);
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRWStreamWriteZeros"
)]
pub unsafe extern "C" fn avifRWStreamWriteZeros(
    stream: *mut avifRWStream,
    byteCount: usize,
) -> avifResult {
    let result__: avifResult = makeRoom(stream, byteCount);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    memset(
        (*(*stream).raw).data.add((*stream).offset) as *mut core::ffi::c_void,
        0,
        byteCount,
    );
    (*stream).offset = (*stream).offset.wrapping_add(byteCount);
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteBits")]
pub unsafe extern "C" fn avifRWStreamWriteBits(
    stream: *mut avifRWStream,
    v: u32,
    mut bitCount: usize,
) -> avifResult {
    if !(bitCount >= 32 || v >> bitCount == 0) {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    while bitCount != 0 {
        if (*stream).numUsedBitsInPartialByte == 0 {
            let result__: avifResult = makeRoom(stream, 1);
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
            *(*(*stream).raw).data.add((*stream).offset) = 0;
            (*stream).offset = (*stream).offset.wrapping_add(1_usize);
        }
        let packedBits: *mut u8 = (*(*stream).raw)
            .data
            .add((*stream).offset)
            .offset(-(1_isize));
        let numBits: usize =
            if bitCount < (8_usize).wrapping_sub((*stream).numUsedBitsInPartialByte) {
                bitCount
            } else {
                (8_usize).wrapping_sub((*stream).numUsedBitsInPartialByte)
            };
        (*stream).numUsedBitsInPartialByte =
            (*stream).numUsedBitsInPartialByte.wrapping_add(numBits);
        bitCount = bitCount.wrapping_sub(numBits);
        let bits: u32 = v >> bitCount & (((1_i32) << numBits) - 1_i32) as u32;
        *packedBits = (*packedBits as u32
            | bits << (8_usize).wrapping_sub((*stream).numUsedBitsInPartialByte))
            as u8;
        if (*stream).numUsedBitsInPartialByte == 8_usize {
            (*stream).numUsedBitsInPartialByte = 0_usize;
        }
    }
    AVIF_RESULT_OK
}
