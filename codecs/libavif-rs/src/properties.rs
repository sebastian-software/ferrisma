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
static knownProperties: [avifKnownProperty; 45] = [
    avifKnownProperty {
        fourcc: [b'f', b't', b'y', b'p'],
    },
    avifKnownProperty {
        fourcc: [b'u', b'u', b'i', b'd'],
    },
    avifKnownProperty {
        fourcc: [b'm', b'e', b't', b'a'],
    },
    avifKnownProperty {
        fourcc: [b'h', b'd', b'l', b'r'],
    },
    avifKnownProperty {
        fourcc: [b'p', b'i', b't', b'm'],
    },
    avifKnownProperty {
        fourcc: [b'd', b'i', b'n', b'f'],
    },
    avifKnownProperty {
        fourcc: [b'd', b'r', b'e', b'f'],
    },
    avifKnownProperty {
        fourcc: [b'i', b'd', b'a', b't'],
    },
    avifKnownProperty {
        fourcc: [b'i', b'l', b'o', b'c'],
    },
    avifKnownProperty {
        fourcc: [b'i', b'i', b'n', b'f'],
    },
    avifKnownProperty {
        fourcc: [b'i', b'n', b'f', b'e'],
    },
    avifKnownProperty {
        fourcc: [b'i', b'p', b'r', b'p'],
    },
    avifKnownProperty {
        fourcc: [b'i', b'p', b'c', b'o'],
    },
    avifKnownProperty {
        fourcc: [b'a', b'v', b'1', b'C'],
    },
    avifKnownProperty {
        fourcc: [b'a', b'v', b'2', b'C'],
    },
    avifKnownProperty {
        fourcc: [b'i', b's', b'p', b'e'],
    },
    avifKnownProperty {
        fourcc: [b'p', b'i', b'x', b'i'],
    },
    avifKnownProperty {
        fourcc: [b'p', b'a', b's', b'p'],
    },
    avifKnownProperty {
        fourcc: [b'c', b'o', b'l', b'r'],
    },
    avifKnownProperty {
        fourcc: [b'a', b'u', b'x', b'C'],
    },
    avifKnownProperty {
        fourcc: [b'c', b'l', b'a', b'p'],
    },
    avifKnownProperty {
        fourcc: [b'i', b'r', b'o', b't'],
    },
    avifKnownProperty {
        fourcc: [b'i', b'm', b'i', b'r'],
    },
    avifKnownProperty {
        fourcc: [b'c', b'l', b'l', b'i'],
    },
    avifKnownProperty {
        fourcc: [b'c', b'c', b'l', b'v'],
    },
    avifKnownProperty {
        fourcc: [b'm', b'd', b'c', b'v'],
    },
    avifKnownProperty {
        fourcc: [b'a', b'm', b'v', b'e'],
    },
    avifKnownProperty {
        fourcc: [b'r', b'e', b'v', b'e'],
    },
    avifKnownProperty {
        fourcc: [b'n', b'd', b'w', b't'],
    },
    avifKnownProperty {
        fourcc: [b'a', b'1', b'o', b'p'],
    },
    avifKnownProperty {
        fourcc: [b'l', b's', b'e', b'l'],
    },
    avifKnownProperty {
        fourcc: [b'a', b'1', b'l', b'x'],
    },
    avifKnownProperty {
        fourcc: [b'c', b'm', b'i', b'n'],
    },
    avifKnownProperty {
        fourcc: [b'c', b'm', b'e', b'x'],
    },
    avifKnownProperty {
        fourcc: [b'i', b'p', b'm', b'a'],
    },
    avifKnownProperty {
        fourcc: [b'i', b'r', b'e', b'f'],
    },
    avifKnownProperty {
        fourcc: [b'a', b'u', b'x', b'l'],
    },
    avifKnownProperty {
        fourcc: [b't', b'h', b'm', b'b'],
    },
    avifKnownProperty {
        fourcc: [b'd', b'i', b'm', b'g'],
    },
    avifKnownProperty {
        fourcc: [b'p', b'r', b'e', b'm'],
    },
    avifKnownProperty {
        fourcc: [b'c', b'd', b's', b'c'],
    },
    avifKnownProperty {
        fourcc: [b'g', b'r', b'p', b'l'],
    },
    avifKnownProperty {
        fourcc: [b'a', b'l', b't', b'r'],
    },
    avifKnownProperty {
        fourcc: [b's', b't', b'e', b'r'],
    },
    avifKnownProperty {
        fourcc: [b'm', b'd', b'a', b't'],
    },
];
const FOURCC_BYTES: usize = 4;
const UUID_BYTES: usize = 16;
static ISO_UUID_SUFFIX: [u8; 12] = [0, 0x1, 0, 0x10, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifIsKnownPropertyType"
)]
pub unsafe extern "C" fn avifIsKnownPropertyType(boxtype: *const u8) -> avifBool {
    let mut i: usize = 0;
    while i < knownProperties.len() {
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
    while i < knownProperties.len() {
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
