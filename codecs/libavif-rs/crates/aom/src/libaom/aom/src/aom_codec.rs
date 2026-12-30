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
 * \brief Provides the high level interface to wrap codec algorithms.
 *
 */

// Ported from upstream/aom/aom/src/aom_codec.c.

use core::ffi::CStr;
use core::mem;

use crate::api::{Error, ErrorCode};
use crate::platform::c_assert;
use crate::platform::libm::vsnprintf;
use crate::types::*;

pub const VERSION_MAJOR: i32 = 3;
pub const VERSION_MINOR: i32 = 15;
pub const VERSION_PATCH: i32 = 2;
pub const VERSION_PACKED: i32 = VERSION_MAJOR << 16 | VERSION_MINOR << 8 | VERSION_PATCH;
pub const VERSION_STR: &str = "v3.15.2";

pub(crate) const fn err_code_to_str(err: u32) -> &'static str {
    match err {
        0 => "Success",
        1 => "Unspecified internal error",
        2 => "Memory allocation error",
        3 => "ABI version mismatch",
        4 => "Codec does not implement requested capability",
        5 => "Bitstream not supported by this decoder",
        6 => "Bitstream required feature not supported by this decoder",
        7 => "Corrupt frame detected",
        8 => "Invalid parameter",
        9 => "End of iterated list",
        _ => "Unrecognized error code",
    }
}

/// Owned, initialized libaom encoder or decoder context together with its
/// packet/picture iteration cursor.
pub(crate) struct CodecContext {
    pub(crate) ctx: aom_codec_ctx_t,
    pub(crate) iter: aom_codec_iter_t,
}

// SAFETY: an initialized libaom context has no thread-local affinity; between
// calls its worker threads are idle waiting on work.
unsafe impl Send for CodecContext {}

impl CodecContext {
    pub(crate) fn from_initialized(ctx: aom_codec_ctx_t) -> Self {
        Self {
            ctx,
            iter: core::ptr::null(),
        }
    }

    #[cfg(feature = "decode")]
    pub(crate) fn raw(&self) -> &aom_codec_ctx_t {
        &self.ctx
    }

    pub(crate) fn error(&self, code: aom_codec_err_t) -> Error {
        error_from_ctx(&self.ctx, code)
    }

    pub(crate) fn control_int(&mut self, ctrl_id: i32, value: i32) -> Result<(), Error> {
        // SAFETY: `self.ctx` is initialized and the caller selected a control
        // ID whose libaom variadic parameter is `c_int`.
        let err = unsafe { aom_codec_control(&raw mut self.ctx, ctrl_id, value) };
        if err == AOM_CODEC_OK {
            Ok(())
        } else {
            Err(self.error(err))
        }
    }

    pub(crate) fn control_uint(&mut self, ctrl_id: i32, value: u32) -> Result<(), Error> {
        // SAFETY: `self.ctx` is initialized and the caller selected a control
        // ID whose libaom variadic parameter is `c_uint`.
        let err = unsafe { aom_codec_control(&raw mut self.ctx, ctrl_id, value) };
        if err == AOM_CODEC_OK {
            Ok(())
        } else {
            Err(self.error(err))
        }
    }

    #[cfg(feature = "encode")]
    pub(crate) fn set_option(&mut self, name: &CStr, value: &CStr) -> Result<(), Error> {
        // SAFETY: `self.ctx` is initialized and `name`/`value` are valid
        // NUL-terminated strings for the duration of the call.
        let err = unsafe {
            let ctx = &raw mut self.ctx;
            if (*ctx).iface.is_null()
                || (*ctx).priv_0.is_null()
                || (*(*ctx).iface).set_option.is_none()
            {
                (*ctx).err = AOM_CODEC_ERROR;
                AOM_CODEC_ERROR
            } else {
                (*ctx).err = ((*(*ctx).iface).set_option).expect("non-null function pointer")(
                    (*ctx).priv_0 as *mut aom_codec_alg_priv_t,
                    name.as_ptr(),
                    value.as_ptr(),
                );
                (*ctx).err
            }
        };
        if err == AOM_CODEC_OK {
            Ok(())
        } else {
            Err(self.error(err))
        }
    }

    pub(crate) fn new_frame_image(&mut self) -> Result<aom_image_t, Error> {
        // SAFETY: `self.ctx` is initialized, `aom_image_t` is valid zeroed, and
        // `AV1_GET_NEW_FRAME_IMAGE` writes an image view into `img`.
        let (err, img) = unsafe {
            let mut img: aom_image_t = mem::zeroed();
            let err = aom_codec_control(
                &raw mut self.ctx,
                AV1_GET_NEW_FRAME_IMAGE as i32,
                &raw mut img,
            );
            (err, img)
        };
        if err == AOM_CODEC_OK {
            Ok(img)
        } else {
            Err(self.error(err))
        }
    }
}

impl Drop for CodecContext {
    fn drop(&mut self) {
        // SAFETY: `self.ctx` was initialized by libaom and is owned exclusively
        // by `self`.
        unsafe {
            aom_codec_destroy(&raw mut self.ctx);
        }
    }
}

/// Captures the error code and optional detail string from `ctx`.
pub(crate) fn error_from_ctx(ctx: &aom_codec_ctx_t, code: aom_codec_err_t) -> Error {
    // SAFETY: `ctx.err_detail` and `(*ctx.priv_0).err_detail`, when non-null,
    // point to NUL-terminated error strings owned by the context or static
    // storage.
    let detail = unsafe {
        let ptr = if code != AOM_CODEC_OK {
            if !ctx.priv_0.is_null() {
                (*ctx.priv_0).err_detail
            } else {
                ctx.err_detail
            }
        } else {
            core::ptr::null()
        };
        if ptr.is_null() {
            None
        } else {
            Some(CStr::from_ptr(ptr).to_string_lossy().into_owned())
        }
    };
    Error::new(
        ErrorCode::from_raw(code).unwrap_or(ErrorCode::Unspecified),
        detail,
    )
}

pub(crate) unsafe extern "C-unwind" fn aom_codec_destroy(
    ctx: *mut aom_codec_ctx_t,
) -> aom_codec_err_t {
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

pub(crate) unsafe extern "C-unwind" fn aom_codec_control(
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
    while !((*entry).ctrl_id == 0 && ((*entry).fn_0).is_none()) {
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

pub unsafe extern "C-unwind" fn aom_set_error(
    info: *mut aom_internal_error_info,
    error: aom_codec_err_t,
    fmt: *const core::ffi::c_char,
    args: ...
) {
    let ap: core::ffi::VaList<'_> = args.clone();
    set_error(info, error, fmt, ap);
    c_assert!(
        (*info).setjmp == 0,
        c"!info->setjmp",
        c"upstream/aom/aom/src/aom_codec.c",
        156,
        c"aom_set_error"
    );
}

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

pub unsafe extern "C-unwind" fn aom_internal_error_copy(
    info: *mut aom_internal_error_info,
    src: *const aom_internal_error_info,
) {
    c_assert!(
        info != src as *mut aom_internal_error_info,
        c"info != src",
        c"upstream/aom/aom/src/aom_codec.c",
        172,
        c"aom_internal_error_copy"
    );
    c_assert!(
        (*src).setjmp == 0,
        c"!src->setjmp",
        c"upstream/aom/aom/src/aom_codec.c",
        173,
        c"aom_internal_error_copy"
    );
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

pub unsafe extern "C-unwind" fn aom_merge_corrupted_flag(corrupted: *mut i32, value: i32) {
    *corrupted |= value;
}

pub(crate) unsafe extern "C-unwind" fn get_alg_priv(
    ctx: *mut aom_codec_ctx_t,
) -> *mut aom_codec_alg_priv_t {
    return (*ctx).priv_0 as *mut aom_codec_alg_priv_t;
}
