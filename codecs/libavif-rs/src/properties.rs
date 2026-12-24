// Copyright 2024 Brad Hards. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/properties.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    fn memcmp(
        __s1: *const core::ffi::c_void,
        __s2: *const core::ffi::c_void,
        __n: usize,
    ) -> i32;
}
pub type avifBool = i32;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifKnownProperty {
    pub fourcc: [u8; 4],
}
pub const AVIF_TRUE: i32 = 1 as i32;
pub const AVIF_FALSE: i32 = 0 as i32;
static mut knownProperties: [avifKnownProperty; 45] = [
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'f' as i32 as u8,
                't' as i32 as u8,
                'y' as i32 as u8,
                'p' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'u' as i32 as u8,
                'u' as i32 as u8,
                'i' as i32 as u8,
                'd' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'm' as i32 as u8,
                'e' as i32 as u8,
                't' as i32 as u8,
                'a' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'h' as i32 as u8,
                'd' as i32 as u8,
                'l' as i32 as u8,
                'r' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'p' as i32 as u8,
                'i' as i32 as u8,
                't' as i32 as u8,
                'm' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'd' as i32 as u8,
                'i' as i32 as u8,
                'n' as i32 as u8,
                'f' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'd' as i32 as u8,
                'r' as i32 as u8,
                'e' as i32 as u8,
                'f' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'i' as i32 as u8,
                'd' as i32 as u8,
                'a' as i32 as u8,
                't' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'i' as i32 as u8,
                'l' as i32 as u8,
                'o' as i32 as u8,
                'c' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'i' as i32 as u8,
                'i' as i32 as u8,
                'n' as i32 as u8,
                'f' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'i' as i32 as u8,
                'n' as i32 as u8,
                'f' as i32 as u8,
                'e' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'i' as i32 as u8,
                'p' as i32 as u8,
                'r' as i32 as u8,
                'p' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'i' as i32 as u8,
                'p' as i32 as u8,
                'c' as i32 as u8,
                'o' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'a' as i32 as u8,
                'v' as i32 as u8,
                '1' as i32 as u8,
                'C' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'a' as i32 as u8,
                'v' as i32 as u8,
                '2' as i32 as u8,
                'C' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'i' as i32 as u8,
                's' as i32 as u8,
                'p' as i32 as u8,
                'e' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'p' as i32 as u8,
                'i' as i32 as u8,
                'x' as i32 as u8,
                'i' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'p' as i32 as u8,
                'a' as i32 as u8,
                's' as i32 as u8,
                'p' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'c' as i32 as u8,
                'o' as i32 as u8,
                'l' as i32 as u8,
                'r' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'a' as i32 as u8,
                'u' as i32 as u8,
                'x' as i32 as u8,
                'C' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'c' as i32 as u8,
                'l' as i32 as u8,
                'a' as i32 as u8,
                'p' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'i' as i32 as u8,
                'r' as i32 as u8,
                'o' as i32 as u8,
                't' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'i' as i32 as u8,
                'm' as i32 as u8,
                'i' as i32 as u8,
                'r' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'c' as i32 as u8,
                'l' as i32 as u8,
                'l' as i32 as u8,
                'i' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'c' as i32 as u8,
                'c' as i32 as u8,
                'l' as i32 as u8,
                'v' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'm' as i32 as u8,
                'd' as i32 as u8,
                'c' as i32 as u8,
                'v' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'a' as i32 as u8,
                'm' as i32 as u8,
                'v' as i32 as u8,
                'e' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'r' as i32 as u8,
                'e' as i32 as u8,
                'v' as i32 as u8,
                'e' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'n' as i32 as u8,
                'd' as i32 as u8,
                'w' as i32 as u8,
                't' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'a' as i32 as u8,
                '1' as i32 as u8,
                'o' as i32 as u8,
                'p' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'l' as i32 as u8,
                's' as i32 as u8,
                'e' as i32 as u8,
                'l' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'a' as i32 as u8,
                '1' as i32 as u8,
                'l' as i32 as u8,
                'x' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'c' as i32 as u8,
                'm' as i32 as u8,
                'i' as i32 as u8,
                'n' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'c' as i32 as u8,
                'm' as i32 as u8,
                'e' as i32 as u8,
                'x' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'i' as i32 as u8,
                'p' as i32 as u8,
                'm' as i32 as u8,
                'a' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'i' as i32 as u8,
                'r' as i32 as u8,
                'e' as i32 as u8,
                'f' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'a' as i32 as u8,
                'u' as i32 as u8,
                'x' as i32 as u8,
                'l' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                't' as i32 as u8,
                'h' as i32 as u8,
                'm' as i32 as u8,
                'b' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'd' as i32 as u8,
                'i' as i32 as u8,
                'm' as i32 as u8,
                'g' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'p' as i32 as u8,
                'r' as i32 as u8,
                'e' as i32 as u8,
                'm' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'c' as i32 as u8,
                'd' as i32 as u8,
                's' as i32 as u8,
                'c' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'g' as i32 as u8,
                'r' as i32 as u8,
                'p' as i32 as u8,
                'l' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'a' as i32 as u8,
                'l' as i32 as u8,
                't' as i32 as u8,
                'r' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                's' as i32 as u8,
                't' as i32 as u8,
                'e' as i32 as u8,
                'r' as i32 as u8,
            ],
        };
        init
    },
    {
        let mut init = avifKnownProperty {
            fourcc: [
                'm' as i32 as u8,
                'd' as i32 as u8,
                'a' as i32 as u8,
                't' as i32 as u8,
            ],
        };
        init
    },
];
static mut numKnownProperties: usize = 0;
static mut FOURCC_BYTES: usize = 4 as usize;
static mut UUID_BYTES: usize = 16 as usize;
static mut ISO_UUID_SUFFIX: [u8; 12] = [
    0 as i32 as u8,
    0x1 as i32 as u8,
    0 as i32 as u8,
    0x10 as i32 as u8,
    0x80 as i32 as u8,
    0 as i32 as u8,
    0 as i32 as u8,
    0xaa as i32 as u8,
    0 as i32 as u8,
    0x38 as i32 as u8,
    0x9b as i32 as u8,
    0x71 as i32 as u8,
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifIsKnownPropertyType")]
pub unsafe extern "C" fn avifIsKnownPropertyType(
    mut boxtype: *const u8,
) -> avifBool {
    let mut i: usize = 0 as usize;
    while i < numKnownProperties {
        if memcmp(
            (knownProperties[i as usize].fourcc).as_ptr() as *const core::ffi::c_void,
            boxtype as *const core::ffi::c_void,
            FOURCC_BYTES,
        ) == 0 as i32
        {
            return AVIF_TRUE;
        }
        i = i.wrapping_add(1);
    }
    return AVIF_FALSE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifIsValidUUID")]
pub unsafe extern "C" fn avifIsValidUUID(mut uuid: *const u8) -> avifBool {
    let mut i: usize = 0 as usize;
    while i < numKnownProperties {
        if memcmp(
            (knownProperties[i as usize].fourcc).as_ptr() as *const core::ffi::c_void,
            uuid as *const core::ffi::c_void,
            FOURCC_BYTES,
        ) == 0 as i32
            && memcmp(
                core::ptr::addr_of!(ISO_UUID_SUFFIX).cast::<u8>() as *const core::ffi::c_void,
                uuid.offset(FOURCC_BYTES as isize) as *const core::ffi::c_void,
                UUID_BYTES.wrapping_sub(FOURCC_BYTES),
            ) == 0 as i32
        {
            return AVIF_FALSE;
        }
        i = i.wrapping_add(1);
    }
    let mut variant: u8 = (*uuid.offset(8 as i32 as isize)
        as i32 >> 4 as i32) as u8;
    if (variant as i32) < 0x8 as i32
        || variant as i32 > 0xb as i32
    {
        return AVIF_FALSE;
    }
    let mut version: u8 = (*uuid.offset(6 as i32 as isize)
        as i32 >> 4 as i32) as u8;
    if (version as i32) < 1 as i32
        || version as i32 > 8 as i32
    {
        return AVIF_FALSE;
    }
    return AVIF_TRUE;
}
unsafe extern "C" fn run_static_initializers() {
    numKnownProperties = (::core::mem::size_of::<[avifKnownProperty; 45]>() as usize)
        .wrapping_div(::core::mem::size_of::<avifKnownProperty>() as usize);
}
#[used]
#[cfg_attr(target_os = "linux", link_section = ".init_array")]
#[cfg_attr(target_os = "windows", link_section = ".CRT$XCU")]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(libavif_rs_asan, sanitize(address = "off"))]
static INIT_ARRAY: [unsafe extern "C" fn(); 1] = [run_static_initializers];
