/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

/*!\file
 * \brief Provides the high level interface to wrap decoder algorithms.
 *
 */

// Ported from upstream/aom/aom/src/aom_codec.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::platform::libm::vsnprintf;
use crate::types::*;

pub const VERSION_MAJOR: i32 = 3;
pub const VERSION_MINOR: i32 = 15;
pub const VERSION_PATCH: i32 = 2;
pub const VERSION_EXTRA: [core::ffi::c_char; 1] =
    unsafe { ::core::mem::transmute::<[u8; 1], [core::ffi::c_char; 1]>(*b"\0") };
pub const VERSION_PACKED: i32 = VERSION_MAJOR << 16 | VERSION_MINOR << 8 | 2;
pub const VERSION_STRING_NOSP: [core::ffi::c_char; 8] =
    unsafe { ::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"v3.15.2\0") };
#[inline]
unsafe extern "C-unwind" fn at_ctrl_map_end(e: *const aom_codec_ctrl_fn_map_t) -> i32 {
    return ((*e).ctrl_id == 0 && ((*e).fn_0).is_none()) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_version")]
pub extern "C-unwind" fn aom_codec_version() -> i32 {
    return VERSION_PACKED;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_version_str")]
pub extern "C-unwind" fn aom_codec_version_str() -> *const core::ffi::c_char {
    return VERSION_STRING_NOSP.as_ptr();
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_version_extra_str"
)]
pub extern "C-unwind" fn aom_codec_version_extra_str() -> *const core::ffi::c_char {
    return VERSION_EXTRA.as_ptr();
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_iface_name")]
pub unsafe extern "C-unwind" fn aom_codec_iface_name(
    iface: *const aom_codec_iface_t,
) -> *const core::ffi::c_char {
    return if !iface.is_null() {
        (*iface).name
    } else {
        b"<invalid interface>\0" as *const u8 as *const core::ffi::c_char
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_err_to_string"
)]
pub extern "C-unwind" fn aom_codec_err_to_string(err: aom_codec_err_t) -> *const core::ffi::c_char {
    match err as u32 {
        0 => return b"Success\0" as *const u8 as *const core::ffi::c_char,
        1 => {
            return b"Unspecified internal error\0" as *const u8 as *const core::ffi::c_char;
        }
        2 => return b"Memory allocation error\0" as *const u8 as *const core::ffi::c_char,
        3 => return b"ABI version mismatch\0" as *const u8 as *const core::ffi::c_char,
        4 => {
            return b"Codec does not implement requested capability\0" as *const u8
                as *const core::ffi::c_char;
        }
        5 => {
            return b"Bitstream not supported by this decoder\0" as *const u8
                as *const core::ffi::c_char;
        }
        6 => {
            return b"Bitstream required feature not supported by this decoder\0" as *const u8
                as *const core::ffi::c_char;
        }
        7 => return b"Corrupt frame detected\0" as *const u8 as *const core::ffi::c_char,
        8 => return b"Invalid parameter\0" as *const u8 as *const core::ffi::c_char,
        9 => return b"End of iterated list\0" as *const u8 as *const core::ffi::c_char,
        _ => {}
    }
    return b"Unrecognized error code\0" as *const u8 as *const core::ffi::c_char;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_error")]
pub unsafe extern "C-unwind" fn aom_codec_error(
    ctx: *const aom_codec_ctx_t,
) -> *const core::ffi::c_char {
    return if !ctx.is_null() {
        aom_codec_err_to_string((*ctx).err)
    } else {
        aom_codec_err_to_string(AOM_CODEC_INVALID_PARAM)
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_error_detail"
)]
pub unsafe extern "C-unwind" fn aom_codec_error_detail(
    ctx: *const aom_codec_ctx_t,
) -> *const core::ffi::c_char {
    if !ctx.is_null() && (*ctx).err as u32 != 0 {
        return if !((*ctx).priv_0).is_null() {
            (*(*ctx).priv_0).err_detail
        } else {
            (*ctx).err_detail
        };
    }
    return 0 as *const core::ffi::c_char;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_destroy")]
pub unsafe extern "C-unwind" fn aom_codec_destroy(ctx: *mut aom_codec_ctx_t) -> aom_codec_err_t {
    if ctx.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*ctx).iface).is_null() || ((*ctx).priv_0).is_null() {
        (*ctx).err = AOM_CODEC_ERROR;
        return AOM_CODEC_ERROR;
    }
    ((*(*ctx).iface).destroy).expect("non-null function pointer")(
        (*ctx).priv_0 as *mut aom_codec_alg_priv_t,
    );
    (*ctx).iface = 0 as *const aom_codec_iface_t;
    (*ctx).name = 0 as *const core::ffi::c_char;
    (*ctx).priv_0 = 0 as *mut aom_codec_priv_t;
    (*ctx).err = AOM_CODEC_OK;
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_get_caps")]
pub unsafe extern "C-unwind" fn aom_codec_get_caps(
    iface: *const aom_codec_iface_t,
) -> aom_codec_caps_t {
    return if !iface.is_null() {
        (*iface).caps
    } else {
        0 as aom_codec_caps_t
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_control")]
pub unsafe extern "C-unwind" fn aom_codec_control(
    ctx: *mut aom_codec_ctx_t,
    ctrl_id: i32,
    args: ...
) -> aom_codec_err_t {
    if ctx.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if ctrl_id == 0 {
        (*ctx).err = AOM_CODEC_INVALID_PARAM;
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*ctx).iface).is_null()
        || ((*ctx).priv_0).is_null()
        || ((*(*ctx).iface).ctrl_maps).is_null()
    {
        (*ctx).err = AOM_CODEC_ERROR;
        return AOM_CODEC_ERROR;
    }
    let mut entry: *const aom_codec_ctrl_fn_map_t = (*(*ctx).iface).ctrl_maps;
    while at_ctrl_map_end(entry) == 0 {
        if (*entry).ctrl_id == ctrl_id {
            let ap: core::ffi::VaList<'_> = args.clone();
            (*ctx).err = ((*entry).fn_0).expect("non-null function pointer")(
                (*ctx).priv_0 as *mut aom_codec_alg_priv_t,
                ap,
            );
            return (*ctx).err;
        }
        entry = entry.offset(1);
    }
    (*ctx).err = AOM_CODEC_ERROR;
    (*(*ctx).priv_0).err_detail = b"Invalid control ID\0" as *const u8 as *const core::ffi::c_char;
    return AOM_CODEC_ERROR;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_set_option")]
pub unsafe extern "C-unwind" fn aom_codec_set_option(
    ctx: *mut aom_codec_ctx_t,
    name: *const core::ffi::c_char,
    value: *const core::ffi::c_char,
) -> aom_codec_err_t {
    if ctx.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*ctx).iface).is_null()
        || ((*ctx).priv_0).is_null()
        || ((*(*ctx).iface).set_option).is_none()
    {
        (*ctx).err = AOM_CODEC_ERROR;
        return AOM_CODEC_ERROR;
    }
    (*ctx).err = ((*(*ctx).iface).set_option).expect("non-null function pointer")(
        (*ctx).priv_0 as *mut aom_codec_alg_priv_t,
        name,
        value,
    );
    return (*ctx).err;
}
unsafe extern "C-unwind" fn set_error(
    info: *mut aom_internal_error_info,
    error: aom_codec_err_t,
    fmt: *const core::ffi::c_char,
    ap: core::ffi::VaList<'_>,
) {
    (*info).error_code = error;
    (*info).has_detail = 0;
    if !fmt.is_null() {
        let sz: usize = ::core::mem::size_of::<[core::ffi::c_char; 200]>() as usize;
        (*info).has_detail = 1;
        vsnprintf(
            ((*info).detail).as_mut_ptr(),
            sz.wrapping_sub(1 as usize),
            fmt,
            ap,
        );
        (*info).detail[sz.wrapping_sub(1 as usize) as usize] = '\0' as i32 as core::ffi::c_char;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_set_error")]
pub unsafe extern "C-unwind" fn aom_set_error(
    info: *mut aom_internal_error_info,
    error: aom_codec_err_t,
    fmt: *const core::ffi::c_char,
    args: ...
) {
    let ap: core::ffi::VaList<'_> = args.clone();
    set_error(info, error, fmt, ap);
    if cfg!(debug_assertions) as i32 != 0 && (*info).setjmp != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!info->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom/src/aom_codec.c\0" as *const u8 as *const core::ffi::c_char,
            156 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_set_error\0"))
                .as_ptr(),
        );
    } else {
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_internal_error")]
pub unsafe extern "C-unwind" fn aom_internal_error(
    info: *mut aom_internal_error_info,
    error: aom_codec_err_t,
    fmt: *const core::ffi::c_char,
    args: ...
) {
    let ap: core::ffi::VaList<'_> = args.clone();
    set_error(info, error, fmt, ap);
    if (*info).setjmp != 0 {
        crate::jump::raise(((*info).jmp).as_mut_ptr(), (*info).error_code as i32);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_internal_error_copy"
)]
pub unsafe extern "C-unwind" fn aom_internal_error_copy(
    info: *mut aom_internal_error_info,
    src: *const aom_internal_error_info,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(info != src as *mut aom_internal_error_info) {
        crate::platform::ferrisma_assert_fail(
            b"info != src\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom/src/aom_codec.c\0" as *const u8 as *const core::ffi::c_char,
            172 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"aom_internal_error_copy\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && (*src).setjmp != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!src->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom/src/aom_codec.c\0" as *const u8 as *const core::ffi::c_char,
            173 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"aom_internal_error_copy\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*src).has_detail == 0 {
        aom_internal_error(info, (*src).error_code, 0 as *const core::ffi::c_char);
    } else {
        aom_internal_error(
            info,
            (*src).error_code,
            b"%s\0" as *const u8 as *const core::ffi::c_char,
            ((*src).detail).as_ptr(),
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_merge_corrupted_flag"
)]
pub unsafe extern "C-unwind" fn aom_merge_corrupted_flag(corrupted: *mut i32, value: i32) {
    *corrupted |= value;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_obu_type_to_string"
)]
pub extern "C-unwind" fn aom_obu_type_to_string(type_0: OBU_TYPE) -> *const core::ffi::c_char {
    match type_0 as i32 {
        1 => return b"OBU_SEQUENCE_HEADER\0" as *const u8 as *const core::ffi::c_char,
        2 => return b"OBU_TEMPORAL_DELIMITER\0" as *const u8 as *const core::ffi::c_char,
        3 => return b"OBU_FRAME_HEADER\0" as *const u8 as *const core::ffi::c_char,
        7 => {
            return b"OBU_REDUNDANT_FRAME_HEADER\0" as *const u8 as *const core::ffi::c_char;
        }
        6 => return b"OBU_FRAME\0" as *const u8 as *const core::ffi::c_char,
        4 => return b"OBU_TILE_GROUP\0" as *const u8 as *const core::ffi::c_char,
        5 => return b"OBU_METADATA\0" as *const u8 as *const core::ffi::c_char,
        8 => return b"OBU_TILE_LIST\0" as *const u8 as *const core::ffi::c_char,
        15 => return b"OBU_PADDING\0" as *const u8 as *const core::ffi::c_char,
        _ => {}
    }
    return b"<Invalid OBU Type>\0" as *const u8 as *const core::ffi::c_char;
}

pub(crate) unsafe extern "C-unwind" fn get_alg_priv(
    ctx: *mut aom_codec_ctx_t,
) -> *mut aom_codec_alg_priv_t {
    return (*ctx).priv_0 as *mut aom_codec_alg_priv_t;
}
