// Copyright 2024 Brad Hards. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/properties.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::memcmp;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifKnownProperty {
    pub fourcc: [u8; 4],
}
static mut knownProperties: [avifKnownProperty; 45] = [
    avifKnownProperty {
        fourcc: [
            'f' as i32 as u8,
            't' as i32 as u8,
            'y' as i32 as u8,
            'p' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'u' as i32 as u8,
            'u' as i32 as u8,
            'i' as i32 as u8,
            'd' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'm' as i32 as u8,
            'e' as i32 as u8,
            't' as i32 as u8,
            'a' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'h' as i32 as u8,
            'd' as i32 as u8,
            'l' as i32 as u8,
            'r' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'p' as i32 as u8,
            'i' as i32 as u8,
            't' as i32 as u8,
            'm' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'd' as i32 as u8,
            'i' as i32 as u8,
            'n' as i32 as u8,
            'f' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'd' as i32 as u8,
            'r' as i32 as u8,
            'e' as i32 as u8,
            'f' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'i' as i32 as u8,
            'd' as i32 as u8,
            'a' as i32 as u8,
            't' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'i' as i32 as u8,
            'l' as i32 as u8,
            'o' as i32 as u8,
            'c' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'i' as i32 as u8,
            'i' as i32 as u8,
            'n' as i32 as u8,
            'f' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'i' as i32 as u8,
            'n' as i32 as u8,
            'f' as i32 as u8,
            'e' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'i' as i32 as u8,
            'p' as i32 as u8,
            'r' as i32 as u8,
            'p' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'i' as i32 as u8,
            'p' as i32 as u8,
            'c' as i32 as u8,
            'o' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'a' as i32 as u8,
            'v' as i32 as u8,
            '1' as i32 as u8,
            'C' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'a' as i32 as u8,
            'v' as i32 as u8,
            '2' as i32 as u8,
            'C' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'i' as i32 as u8,
            's' as i32 as u8,
            'p' as i32 as u8,
            'e' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'p' as i32 as u8,
            'i' as i32 as u8,
            'x' as i32 as u8,
            'i' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'p' as i32 as u8,
            'a' as i32 as u8,
            's' as i32 as u8,
            'p' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'c' as i32 as u8,
            'o' as i32 as u8,
            'l' as i32 as u8,
            'r' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'a' as i32 as u8,
            'u' as i32 as u8,
            'x' as i32 as u8,
            'C' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'c' as i32 as u8,
            'l' as i32 as u8,
            'a' as i32 as u8,
            'p' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'i' as i32 as u8,
            'r' as i32 as u8,
            'o' as i32 as u8,
            't' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'i' as i32 as u8,
            'm' as i32 as u8,
            'i' as i32 as u8,
            'r' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'c' as i32 as u8,
            'l' as i32 as u8,
            'l' as i32 as u8,
            'i' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'c' as i32 as u8,
            'c' as i32 as u8,
            'l' as i32 as u8,
            'v' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'm' as i32 as u8,
            'd' as i32 as u8,
            'c' as i32 as u8,
            'v' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'a' as i32 as u8,
            'm' as i32 as u8,
            'v' as i32 as u8,
            'e' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'r' as i32 as u8,
            'e' as i32 as u8,
            'v' as i32 as u8,
            'e' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'n' as i32 as u8,
            'd' as i32 as u8,
            'w' as i32 as u8,
            't' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'a' as i32 as u8,
            '1' as i32 as u8,
            'o' as i32 as u8,
            'p' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'l' as i32 as u8,
            's' as i32 as u8,
            'e' as i32 as u8,
            'l' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'a' as i32 as u8,
            '1' as i32 as u8,
            'l' as i32 as u8,
            'x' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'c' as i32 as u8,
            'm' as i32 as u8,
            'i' as i32 as u8,
            'n' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'c' as i32 as u8,
            'm' as i32 as u8,
            'e' as i32 as u8,
            'x' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'i' as i32 as u8,
            'p' as i32 as u8,
            'm' as i32 as u8,
            'a' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'i' as i32 as u8,
            'r' as i32 as u8,
            'e' as i32 as u8,
            'f' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'a' as i32 as u8,
            'u' as i32 as u8,
            'x' as i32 as u8,
            'l' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            't' as i32 as u8,
            'h' as i32 as u8,
            'm' as i32 as u8,
            'b' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'd' as i32 as u8,
            'i' as i32 as u8,
            'm' as i32 as u8,
            'g' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'p' as i32 as u8,
            'r' as i32 as u8,
            'e' as i32 as u8,
            'm' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'c' as i32 as u8,
            'd' as i32 as u8,
            's' as i32 as u8,
            'c' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'g' as i32 as u8,
            'r' as i32 as u8,
            'p' as i32 as u8,
            'l' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'a' as i32 as u8,
            'l' as i32 as u8,
            't' as i32 as u8,
            'r' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            's' as i32 as u8,
            't' as i32 as u8,
            'e' as i32 as u8,
            'r' as i32 as u8,
        ],
    },
    avifKnownProperty {
        fourcc: [
            'm' as i32 as u8,
            'd' as i32 as u8,
            'a' as i32 as u8,
            't' as i32 as u8,
        ],
    },
];
static mut numKnownProperties: usize = 0;
static mut FOURCC_BYTES: usize = 4;
static mut UUID_BYTES: usize = 16;
static mut ISO_UUID_SUFFIX: [u8; 12] = [0, 0x1, 0, 0x10, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifIsKnownPropertyType"
)]
pub unsafe extern "C" fn avifIsKnownPropertyType(boxtype: *const u8) -> avifBool {
    let mut i: usize = 0;
    while i < numKnownProperties {
        if memcmp(
            knownProperties[i].fourcc.as_ptr() as *const core::ffi::c_void,
            boxtype as *const core::ffi::c_void,
            FOURCC_BYTES,
        ) == 0
        {
            return AVIF_TRUE;
        }
        i = i.wrapping_add(1);
    }
    AVIF_FALSE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifIsValidUUID")]
pub unsafe extern "C" fn avifIsValidUUID(uuid: *const u8) -> avifBool {
    let mut i: usize = 0;
    while i < numKnownProperties {
        if memcmp(
            knownProperties[i].fourcc.as_ptr() as *const core::ffi::c_void,
            uuid as *const core::ffi::c_void,
            FOURCC_BYTES,
        ) == 0
            && memcmp(
                core::ptr::addr_of!(ISO_UUID_SUFFIX).cast::<u8>() as *const core::ffi::c_void,
                uuid.add(FOURCC_BYTES) as *const core::ffi::c_void,
                UUID_BYTES.wrapping_sub(FOURCC_BYTES),
            ) == 0
        {
            return AVIF_FALSE;
        }
        i = i.wrapping_add(1);
    }
    let variant: u8 = (*uuid.add(8) as i32 >> 4) as u8;
    if (variant as i32) < 0x8 || variant as i32 > 0xb {
        return AVIF_FALSE;
    }
    let version: u8 = (*uuid.add(6) as i32 >> 4) as u8;
    if (version as i32) < 1 || version as i32 > 8 {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn run_static_initializers() {
    numKnownProperties =
        (size_of::<[avifKnownProperty; 45]>()).wrapping_div(size_of::<avifKnownProperty>());
}
#[used]
#[cfg_attr(target_os = "linux", link_section = ".init_array")]
#[cfg_attr(target_os = "windows", link_section = ".CRT$XCU")]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(libavif_rs_asan, sanitize(address = "off"))]
static INIT_ARRAY: [unsafe extern "C" fn(); 1] = [run_static_initializers];
