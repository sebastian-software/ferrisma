// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/avif.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::ffi::CStr;

use crate::codec_aom::{avifCodecCreateAOM, avifCodecVersionAOM};
use crate::codec_dav1d::{avifCodecCreateDav1d, avifCodecVersionDav1d};
use crate::mem::{avifAlloc, avifFree};
use crate::types::*;
use crate::utils::{avifArrayCreate, avifArrayDestroy, avifArrayPush};
use libc::{memcpy, memmove, strcmp, strlen};

pub const AVIF_VERSION_STRING: &core::ffi::CStr = c"1.4.2";
pub unsafe fn avifVersion() -> *const core::ffi::c_char {
    AVIF_VERSION_STRING.as_ptr()
}
#[cfg(feature = "codec-aom-encode")]
pub unsafe fn avifGetPixelFormatInfo(format: avifPixelFormat, info: *mut avifPixelFormatInfo) {
    *info = avifPixelFormatInfo {
        monochrome: AVIF_FALSE,
        chromaShiftX: 0,
        chromaShiftY: 0,
    };
    match format {
        1 => {
            (*info).chromaShiftX = 0;
            (*info).chromaShiftY = 0;
        }
        2 => {
            (*info).chromaShiftX = 1;
            (*info).chromaShiftY = 0;
        }
        3 => {
            (*info).chromaShiftX = 1;
            (*info).chromaShiftY = 1;
        }
        4 => {
            (*info).monochrome = AVIF_TRUE;
            (*info).chromaShiftX = 1;
            (*info).chromaShiftY = 1;
        }
        0 | 5 | _ => {}
    };
}
/// The description of a result.
pub(crate) fn result_text(result: avifResult) -> &'static CStr {
    match result {
        0 => c"OK",
        2 => c"Invalid ftyp",
        3 => c"No content",
        4 => c"No YUV format selected",
        5 => c"Reformat failed",
        6 => c"Unsupported depth",
        7 => c"Encoding of color planes failed",
        8 => c"Encoding of alpha plane failed",
        9 => c"BMFF parsing failed",
        10 => c"Missing or empty image item",
        11 => c"Decoding of color planes failed",
        12 => c"Decoding of alpha plane failed",
        13 => c"Color and alpha planes size mismatch",
        14 => c"Plane sizes don't match ispe values",
        15 => c"No codec available",
        16 => c"No images remaining",
        17 => c"Invalid Exif payload",
        18 => c"Invalid image grid",
        19 => c"Invalid codec-specific option",
        20 => c"Truncated data",
        21 => c"IO not set",
        22 => c"IO Error",
        23 => c"Waiting on IO",
        24 => c"Invalid argument",
        25 => c"Not implemented",
        26 => c"Out of memory",
        27 => c"Cannot change some setting during encoding",
        28 => c"The image is incompatible with already encoded images",
        29 => c"Internal error",
        32 => c"Invalid tone mapped image item",
        _ => c"Unknown Error",
    }
}
#[cfg(feature = "codec-aom-encode")]
pub unsafe fn avifImagePlaneWidth(image: *const avifImage, channel: i32) -> u32 {
    if channel == AVIF_CHAN_Y as i32 {
        return (*image).width;
    }
    if channel == AVIF_CHAN_U as i32 || channel == AVIF_CHAN_V as i32 {
        let mut formatInfo: avifPixelFormatInfo = avifPixelFormatInfo {
            monochrome: 0,
            chromaShiftX: 0,
            chromaShiftY: 0,
        };
        avifGetPixelFormatInfo((*image).yuvFormat, &mut formatInfo);
        if formatInfo.monochrome != 0 {
            return 0;
        }
        return (*image).width.wrapping_add(formatInfo.chromaShiftX as u32)
            >> formatInfo.chromaShiftX;
    }
    if channel == AVIF_CHAN_A as i32 && !(*image).alphaPlane.is_null() {
        return (*image).width;
    }
    0
}
#[cfg(feature = "codec-aom-encode")]
pub unsafe fn avifImagePlaneHeight(image: *const avifImage, channel: i32) -> u32 {
    if channel == AVIF_CHAN_Y as i32 {
        return (*image).height;
    }
    if channel == AVIF_CHAN_U as i32 || channel == AVIF_CHAN_V as i32 {
        let mut formatInfo: avifPixelFormatInfo = avifPixelFormatInfo {
            monochrome: 0,
            chromaShiftX: 0,
            chromaShiftY: 0,
        };
        avifGetPixelFormatInfo((*image).yuvFormat, &mut formatInfo);
        if formatInfo.monochrome != 0 {
            return 0;
        }
        return (*image).height.wrapping_add(formatInfo.chromaShiftY as u32)
            >> formatInfo.chromaShiftY;
    }
    if channel == AVIF_CHAN_A as i32 && !(*image).alphaPlane.is_null() {
        return (*image).height;
    }
    0
}
/// Whether an image exceeds one of the limits. A limit of zero is no limit. The height
/// must not be zero.
pub(crate) fn dimensions_too_large(
    width: u32,
    height: u32,
    size_limit: u32,
    dimension_limit: u32,
) -> bool {
    size_limit != 0 && width > size_limit / height
        || dimension_limit != 0 && width.max(height) > dimension_limit
}
pub unsafe fn avifCodecDestroy(codec: *mut avifCodec) {
    if !codec.is_null() && (*codec).destroyInternal.is_some() {
        (*codec).destroyInternal.expect("non-null function pointer")(codec as *mut avifCodec);
    }
    avifFree(codec as *mut core::ffi::c_void);
}
unsafe fn avifStrdup(str: *const core::ffi::c_char) -> *mut core::ffi::c_char {
    let len: usize = strlen(str);
    let dup: *mut core::ffi::c_char = avifAlloc(len.wrapping_add(1)) as *mut core::ffi::c_char;
    if dup.is_null() {
        return core::ptr::null_mut();
    }
    memcpy(
        dup as *mut core::ffi::c_void,
        str as *const core::ffi::c_void,
        len.wrapping_add(1),
    );
    dup
}
pub unsafe fn avifCodecSpecificOptionsCreate() -> *mut avifCodecSpecificOptions {
    let ava: *mut avifCodecSpecificOptions =
        avifAlloc(size_of::<avifCodecSpecificOptions>()) as *mut avifCodecSpecificOptions;
    if ava.is_null()
        || avifArrayCreate(
            ava as *mut core::ffi::c_void,
            size_of::<avifCodecSpecificOption>() as u32,
            4,
        ) == 0
    {
        avifFree(ava as *mut core::ffi::c_void);
        core::ptr::null_mut()
    } else {
        ava
    }
}
pub unsafe fn avifCodecSpecificOptionsClear(csOptions: *mut avifCodecSpecificOptions) {
    let mut i: u32 = 0;
    while i < (*csOptions).count {
        let entry: *mut avifCodecSpecificOption = (*csOptions).entries.offset(i as isize);
        avifFree((*entry).key as *mut core::ffi::c_void);
        avifFree((*entry).value as *mut core::ffi::c_void);
        i = i.wrapping_add(1);
    }
    (*csOptions).count = 0;
}
pub unsafe fn avifCodecSpecificOptionsDestroy(csOptions: *mut avifCodecSpecificOptions) {
    avifCodecSpecificOptionsClear(csOptions);
    avifArrayDestroy(csOptions as *mut core::ffi::c_void);
    avifFree(csOptions as *mut core::ffi::c_void);
}
pub unsafe fn avifCodecSpecificOptionsSet(
    csOptions: *mut avifCodecSpecificOptions,
    key: *const core::ffi::c_char,
    value: *const core::ffi::c_char,
) -> avifResult {
    let mut i: u32 = 0;
    while i < (*csOptions).count {
        let entry: *mut avifCodecSpecificOption = (*csOptions).entries.offset(i as isize);
        if strcmp((*entry).key, key) == 0 {
            if !value.is_null() {
                let newValue: *mut core::ffi::c_char = avifStrdup(value);
                if newValue.is_null() {
                    return AVIF_RESULT_OUT_OF_MEMORY;
                }
                avifFree((*entry).value as *mut core::ffi::c_void);
                (*entry).value = newValue;
            } else {
                avifFree((*entry).key as *mut core::ffi::c_void);
                avifFree((*entry).value as *mut core::ffi::c_void);
                (*csOptions).count = (*csOptions).count.wrapping_sub(1);
                if (*csOptions).count > 0 {
                    memmove(
                        (*csOptions).entries.offset(i as isize) as *mut core::ffi::c_void,
                        (*csOptions).entries.offset(i.wrapping_add(1) as isize)
                            as *const core::ffi::c_void,
                        ((*csOptions).count.wrapping_sub(i) as usize)
                            .wrapping_mul((*csOptions).elementSize as usize),
                    );
                }
            }
            return AVIF_RESULT_OK;
        }
        i = i.wrapping_add(1);
    }
    if !value.is_null() {
        let newKey: *mut core::ffi::c_char = avifStrdup(key);
        if newKey.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let newValue_0: *mut core::ffi::c_char = avifStrdup(value);
        if newValue_0.is_null() {
            avifFree(newKey as *mut core::ffi::c_void);
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let entry_0: *mut avifCodecSpecificOption =
            avifArrayPush(csOptions as *mut core::ffi::c_void) as *mut avifCodecSpecificOption;
        if entry_0.is_null() {
            avifFree(newKey as *mut core::ffi::c_void);
            avifFree(newValue_0 as *mut core::ffi::c_void);
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        (*entry_0).key = newKey;
        (*entry_0).value = newValue_0;
    }
    AVIF_RESULT_OK
}
/// A codec that this build has, in the order in which `AVIF_CODEC_CHOICE_AUTO` picks it.
struct AvailableCodec {
    choice: avifCodecChoice,
    type_0: avifCodecType,
    name: &'static core::ffi::CStr,
    version: unsafe fn() -> *const core::ffi::c_char,
    create: unsafe fn() -> *mut avifCodec,
    flags: avifCodecFlags,
}
static availableCodecs: [AvailableCodec; 2] = [
    AvailableCodec {
        choice: AVIF_CODEC_CHOICE_DAV1D,
        type_0: AVIF_CODEC_TYPE_AV1,
        name: c"dav1d",
        version: avifCodecVersionDav1d,
        create: avifCodecCreateDav1d,
        flags: AVIF_CODEC_FLAG_CAN_DECODE,
    },
    AvailableCodec {
        choice: AVIF_CODEC_CHOICE_AOM,
        type_0: AVIF_CODEC_TYPE_AV1,
        name: c"aom",
        version: avifCodecVersionAOM,
        create: avifCodecCreateAOM,
        flags: (if cfg!(feature = "codec-aom-decode") {
            AVIF_CODEC_FLAG_CAN_DECODE
        } else {
            0
        }) | (if cfg!(feature = "codec-aom-encode") {
            AVIF_CODEC_FLAG_CAN_ENCODE
        } else {
            0
        }),
    },
];
/// Find the first codec that matches `choice` and has all of `requiredFlags`.
fn findAvailableCodec(
    choice: avifCodecChoice,
    requiredFlags: avifCodecFlags,
) -> Option<&'static AvailableCodec> {
    availableCodecs.iter().find(|codec| {
        (choice == AVIF_CODEC_CHOICE_AUTO || codec.choice == choice)
            && codec.flags & requiredFlags == requiredFlags
    })
}
/// The codec that is used for `choice`, which can be the automatic one.
pub fn resolve_codec(choice: avifCodecChoice, flags: avifCodecFlags) -> Option<avifCodecChoice> {
    findAvailableCodec(choice, flags).map(|codec| codec.choice)
}
pub unsafe fn avifCodecName(
    choice: avifCodecChoice,
    requiredFlags: avifCodecFlags,
) -> *const core::ffi::c_char {
    match findAvailableCodec(choice, requiredFlags) {
        Some(codec) => codec.name.as_ptr(),
        None => core::ptr::null(),
    }
}
pub unsafe fn avifCodecTypeFromChoice(
    choice: avifCodecChoice,
    requiredFlags: avifCodecFlags,
) -> avifCodecType {
    findAvailableCodec(choice, requiredFlags).map_or(AVIF_CODEC_TYPE_UNKNOWN, |codec| codec.type_0)
}
pub unsafe fn avifCodecCreate(
    choice: avifCodecChoice,
    requiredFlags: avifCodecFlags,
    codec: *mut *mut avifCodec,
) -> avifResult {
    *codec = core::ptr::null_mut();
    let Some(availableCodec) = findAvailableCodec(choice, requiredFlags) else {
        return AVIF_RESULT_NO_CODEC_AVAILABLE;
    };
    *codec = (availableCodec.create)();
    if (*codec).is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    AVIF_RESULT_OK
}
unsafe fn append(
    writePos: *mut *mut core::ffi::c_char,
    remainingLen: *mut usize,
    appendStr: *const core::ffi::c_char,
) {
    let mut appendLen: usize = strlen(appendStr);
    if appendLen > *remainingLen {
        appendLen = *remainingLen;
    }
    memcpy(
        *writePos as *mut core::ffi::c_void,
        appendStr as *const core::ffi::c_void,
        appendLen,
    );
    *remainingLen = (*remainingLen).wrapping_sub(appendLen);
    *writePos = (*writePos).add(appendLen);
    **writePos = 0 as core::ffi::c_char;
}
pub unsafe fn avifCodecVersions(outBuffer: *mut core::ffi::c_char) {
    let mut remainingLen: usize = 255;
    let mut writePos: *mut core::ffi::c_char = outBuffer as *mut core::ffi::c_char;
    *writePos = 0 as core::ffi::c_char;
    for (i, codec) in availableCodecs.iter().enumerate() {
        if i > 0 {
            append(&mut writePos, &mut remainingLen, c", ".as_ptr());
        }
        append(&mut writePos, &mut remainingLen, codec.name.as_ptr());
        let suffix = match (
            codec.flags & AVIF_CODEC_FLAG_CAN_ENCODE != 0,
            codec.flags & AVIF_CODEC_FLAG_CAN_DECODE != 0,
        ) {
            (true, true) => c" [enc/dec]",
            (true, false) => c" [enc]",
            (false, true) => c" [dec]",
            (false, false) => c"",
        };
        append(&mut writePos, &mut remainingLen, suffix.as_ptr());
        append(&mut writePos, &mut remainingLen, c":".as_ptr());
        append(&mut writePos, &mut remainingLen, (codec.version)());
    }
}
